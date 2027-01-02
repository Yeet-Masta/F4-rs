//! Numbers that are kept with fewer bits than they have.
//!
//! The original saves memory with them. They are kept because each step starts from what the last one left: with all
//! bits, no step could be compared with the original's.

use glam::{Quat, Vec3, Vec4};

/// The nearest number with 8 bits after the first one.
pub fn rounded(number: f32) -> f32 {
    cut(number * (1.0 + 1.0 / 256.0))
}

/// The same for each part of a vector.
pub fn rounded_vector(vector: Vec3) -> Vec3 {
    vector.to_array().map(rounded).into()
}

/// The next number towards 0 with 8 bits after the first one.
pub fn cut(number: f32) -> f32 {
    const KEPT: u32 = 0xffff_0000;
    f32::from_bits(number.to_bits() & KEPT)
}

/// A rotation in 16 bits for each of its four numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackedRotation(pub [u16; 4]);

impl PackedRotation {
    /// How many steps there are from 0 to 1.
    const STEPS: f32 = 30_000.0;
    /// What stands for 0.
    const ZERO: i32 = 0x8000;

    /// Cuts a rotation down.
    pub fn new(rotation: Quat) -> Self {
        // The original first takes 32 bits, and then the upper half of them.
        let upper = |part: f32| (part * (Self::STEPS * 65_536.0)) as i32 >> 16;
        Self(rotation.to_array().map(|part| (upper(part) + Self::ZERO) as u16))
    }

    /// The rotation that is left.
    pub fn get(self) -> Quat {
        let parts = self.0.map(|part| (i32::from(part) - Self::ZERO) as f32 / Self::STEPS);
        Quat::from_vec4(Vec4::from_array(parts)).normalize()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_rounded_to_nine_bits() {
        assert_eq!([rounded(1.0), rounded(-3.0), rounded(0.0)], [1.0, -3.0, 0.0]);
        // The next one after 1 is 1 + 1/128.
        assert_eq!([rounded(1.003), rounded(1.005)], [1.0, 1.007_812_5]);
        assert_eq!([cut(1.007), cut(-1.007)], [1.0, -1.0]);
    }

    #[test]
    fn rotations_keep_four_digits() {
        assert_eq!(PackedRotation::new(Quat::IDENTITY).0, [0x8000, 0x8000, 0x8000, 0x8000 + 30_000]);
        assert_eq!(PackedRotation::new(Quat::from_xyzw(-1.0, 0.0, 0.0, 0.0)).0, [2768, 0x8000, 0x8000, 0x8000]);
        for turn in [Quat::from_rotation_x(1.0), Quat::from_rotation_z(-2.5), Quat::from_xyzw(0.5, -0.5, 0.5, -0.5)] {
            assert!(PackedRotation::new(turn).get().abs_diff_eq(turn, 1e-4));
        }
    }
}
