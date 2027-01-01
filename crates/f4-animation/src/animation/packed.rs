//! Rotations that are stored in few bytes.

use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2};

use glam::Quat;

/// How a rotation is stored.
///
/// The game's own animations use only [`Three12`](Self::Three12) and [`Three15`](Self::Three15). The others can be chosen
/// in the tool that makes animations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Packing {
    /// The direction of the axis as two angles, and the real part. 4 bytes.
    Angles,
    /// The three smallest parts with 12 bits each. 5 bytes.
    Three12,
    /// The three smallest parts with 15 bits each. 6 bytes.
    Three15,
    /// The three smallest parts with 7 bits each. 3 bytes.
    Three7,
    /// All four parts with 4 bits each. 2 bytes.
    Four4,
    /// Not packed at all. 16 bytes.
    Whole,
}

impl Packing {
    /// The packing with this number in a file.
    pub fn new(number: u8) -> Option<Self> {
        [Self::Angles, Self::Three12, Self::Three15, Self::Three7, Self::Four4, Self::Whole]
            .get(usize::from(number))
            .copied()
    }

    /// How many bytes a rotation has.
    pub fn size(self) -> usize {
        match self {
            Self::Angles => 4,
            Self::Three12 => 5,
            Self::Three15 => 6,
            Self::Three7 => 3,
            Self::Four4 => 2,
            Self::Whole => 16,
        }
    }

    /// What the distance from the start of all data has to be a multiple of.
    pub fn alignment(self) -> usize {
        match self {
            Self::Angles | Self::Whole => 4,
            Self::Three15 | Self::Four4 => 2,
            Self::Three12 | Self::Three7 => 1,
        }
    }

    /// The rotation in the first [`size`](Self::size) bytes.
    ///
    /// # Panics
    ///
    /// If there are fewer.
    pub fn unpack(self, bytes: &[u8]) -> Quat {
        let mut all = [0; 16];
        all[..self.size()].copy_from_slice(&bytes[..self.size()]);
        let bits = u128::from_le_bytes(all);
        match self {
            Self::Angles => from_angles(bits as u32),
            Self::Three12 => from_three([bits, bits >> 12, bits >> 24], 12, bits >> 36, bits >> 38),
            Self::Three15 => {
                let missing = bits >> 15 & 1 | bits >> 30 & 2;
                from_three([bits, bits >> 16, bits >> 32], 15, missing, bits >> 47)
            }
            Self::Three7 => {
                let missing = bits >> 7 & 1 | bits >> 14 & 2;
                from_three([bits, bits >> 8, bits >> 16], 7, missing, bits >> 23)
            }
            Self::Four4 => {
                /// The number that stands for 0.
                const MIDDLE: f32 = 7.0;
                let part = |index: u32| (bits >> (4 * index) & 0xf) as f32 - MIDDLE;
                let rotation = Quat::from_xyzw(part(0), part(1), part(2), part(3));
                // Nothing makes a rotation of four zeros.
                if rotation.length_squared() == 0.0 { Quat::IDENTITY } else { rotation.normalize() }
            }
            Self::Whole => {
                let part = |index: u32| f32::from_bits((bits >> (32 * index)) as u32);
                Quat::from_xyzw(part(0), part(1), part(2), part(3))
            }
        }
    }
}

/// A rotation of which three parts are stored in the lowest bits of some numbers, from the lowest number for
/// -sqrt(1/2) to the highest but one for sqrt(1/2). The fourth part, which is the largest, follows from them.
///
/// The lowest two bits of `missing` say which part that is, and the lowest of `sign` whether it is negative.
fn from_three(stored: [u128; 3], bits: u32, missing: u128, sign: u128) -> Quat {
    let highest = (1 << bits) - 1;
    let middle = (highest / 2) as f32;
    let [a, b, c] = stored.map(|part| ((part & highest) as f32 - middle) * (FRAC_1_SQRT_2 / middle));
    let size = (1.0 - (a * a + b * b + c * c)).max(0.0).sqrt();
    let largest = if sign & 1 == 1 { -size } else { size };
    match missing & 3 {
        0 => Quat::from_xyzw(largest, a, b, c),
        1 => Quat::from_xyzw(a, largest, b, c),
        2 => Quat::from_xyzw(a, b, largest, c),
        _ => Quat::from_xyzw(a, b, c, largest),
    }
}

/// A rotation whose axis is stored as a point on a grid over an eighth of a ball.
///
/// The grid has a point at the z axis and 511 rings around it. Each ring has two points more than the one before it, and
/// the points are counted from the inside. The highest four bits are the signs of the four parts.
fn from_angles(bits: u32) -> Quat {
    const RINGS: f32 = 511.0;
    const HIGHEST_REAL: f32 = 1023.0;

    let point = bits & 0x3_ffff;
    let ring = point.isqrt();
    let along = if ring == 0 { 0.0 } else { (point - ring * ring) as f32 / (2 * ring) as f32 };
    let (ring_size, z) = (ring as f32 / RINGS * FRAC_PI_2).sin_cos();
    let (y, x) = (along * FRAC_PI_2).sin_cos();

    // Most rotations are small, so numbers near 1 are stored more exactly.
    let below_one = (bits >> 18 & 0x3ff) as f32 / HIGHEST_REAL;
    let real = 1.0 - below_one * below_one;
    let axis_size = (1.0 - real * real).max(0.0).sqrt();

    let signed = |part: f32, sign: u32| if bits >> (28 + sign) & 1 == 1 { -part } else { part };
    Quat::from_xyzw(
        signed(x * ring_size * axis_size, 0),
        signed(y * ring_size * axis_size, 1),
        signed(z * axis_size, 2),
        signed(real, 3),
    )
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_1_SQRT_2;

    use glam::Quat;

    use super::Packing;

    fn assert_near(packing: Packing, bytes: &[u8], parts: [f32; 4]) {
        /// What rounding leaves of a root that should be 0.
        const TOLERANCE: f32 = 3e-4;
        let rotation = packing.unpack(bytes);
        assert!(rotation.abs_diff_eq(Quat::from_array(parts), TOLERANCE), "{packing:?}: {rotation:?}, not {parts:?}");
    }

    #[test]
    fn three_parts_give_the_fourth() {
        const HALF: f32 = FRAC_1_SQRT_2;
        // The middle number stands for 0. Without anything else, the missing part is 1.
        assert_near(Packing::Three12, &[0xff, 0xf7, 0x7f, 0xff, 0x37], [0.0, 0.0, 0.0, 1.0]);
        assert_near(Packing::Three12, &[0xff, 0xf7, 0x7f, 0xff, 0x77], [0.0, 0.0, 0.0, -1.0]);
        // The first stored part is at its highest and the second at its lowest: nothing is left for the missing x.
        assert_near(Packing::Three12, &[0xfe, 0x0f, 0x00, 0xff, 0x07], [0.0, HALF, -HALF, 0.0]);
        // The third is at its highest, and y is missing.
        assert_near(Packing::Three15, &[0xff, 0xbf, 0xff, 0x3f, 0xfe, 0x7f], [0.0, HALF, 0.0, HALF]);
        assert_near(Packing::Three15, &[0xff, 0x3f, 0xff, 0xbf, 0xfe, 0xff], [0.0, 0.0, -HALF, HALF]);
        assert_near(Packing::Three7, &[0x3f, 0xbf, 0x3f], [0.0, 0.0, 1.0, 0.0]);
        assert_near(Packing::Three7, &[0xbf, 0x3f, 0xbf], [0.0, -1.0, 0.0, 0.0]);
    }

    #[test]
    fn angles_are_counted_from_the_z_axis() {
        // The real part is 0 at 1023.
        const NO_REAL: u32 = 1023 << 18;
        let at = |point: u32| (NO_REAL | point).to_le_bytes();
        assert_near(Packing::Angles, &at(0), [0.0, 0.0, 1.0, 0.0]);
        assert_near(Packing::Angles, &at(511 * 511), [1.0, 0.0, 0.0, 0.0]);
        assert_near(Packing::Angles, &at(511 * 511 + 511), [FRAC_1_SQRT_2, FRAC_1_SQRT_2, 0.0, 0.0]);
        assert_near(Packing::Angles, &at(511 * 511 + 2 * 511), [0.0, 1.0, 0.0, 0.0]);
        assert_near(Packing::Angles, &(1_u32 << 31).to_le_bytes(), [0.0, 0.0, 0.0, -1.0]);
    }

    #[test]
    fn four_parts_are_made_as_long_as_1() {
        assert_near(Packing::Four4, &[0x77, 0xe7], [0.0, 0.0, 0.0, 1.0]);
        assert_near(Packing::Four4, &[0x70, 0x0e], [-0.577_350_3, 0.0, 0.577_350_3, -0.577_350_3]);
        assert_eq!(Packing::Four4.unpack(&[0x77, 0x77]), Quat::IDENTITY);
    }
}
