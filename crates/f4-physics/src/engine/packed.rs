//! Numbers that are kept with fewer bits than they have.
//!
//! The original saves memory with them. They are kept because each step starts from what the last one left: with all
//! bits, no step could be compared with the original's.

use glam::{Quat, Vec3};

use super::rotation;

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

/// A number between -1 and 1 in 16 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Part(u16);

impl Part {
    /// How many steps there are from 0 to 1.
    const STEPS: f32 = 30_000.0;
    /// What stands for 0.
    const ZERO: i32 = 0x8000;

    fn new(part: f32) -> Self {
        // The original first takes 32 bits, and then the upper half of them.
        let upper = (part * (Self::STEPS * 65_536.0)) as i32 >> 16;
        Self((upper + Self::ZERO) as u16)
    }

    fn get(self) -> f32 {
        (i32::from(self.0) - Self::ZERO) as f32 * (1.0 / Self::STEPS)
    }
}

/// A rotation in 16 bits for each of its four numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackedRotation([Part; 4]);

impl PackedRotation {
    /// Cuts a rotation down.
    pub fn new(rotation: Quat) -> Self {
        Self(rotation.to_array().map(Part::new))
    }

    /// The rotation that is left.
    pub fn get(self) -> Quat {
        rotation::unit(self.parts())
    }

    /// The same where the original takes [less care](rotation::about_unit).
    pub fn get_about(self) -> Quat {
        rotation::about_unit(self.parts())
    }

    fn parts(self) -> Quat {
        Quat::from_array(self.0.map(Part::get))
    }
}

/// A direction in 16 bits for each of its three numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackedDirection([Part; 3]);

impl PackedDirection {
    /// Cuts a direction down.
    pub fn new(direction: Vec3) -> Self {
        Self(direction.to_array().map(Part::new))
    }

    /// The direction that is left, or none if it was none.
    pub fn get(self) -> Vec3 {
        Vec3::from_array(self.0.map(Part::get)).normalize_or_zero()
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
        let parts = |rotation: Quat| PackedRotation::new(rotation).0.map(|part| part.0);
        assert_eq!(parts(Quat::IDENTITY), [0x8000, 0x8000, 0x8000, 0x8000 + 30_000]);
        assert_eq!(parts(Quat::from_xyzw(-1.0, 0.0, 0.0, 0.0)), [2768, 0x8000, 0x8000, 0x8000]);
        for turn in [Quat::from_rotation_x(1.0), Quat::from_rotation_z(-2.5), Quat::from_xyzw(0.5, -0.5, 0.5, -0.5)] {
            assert!(PackedRotation::new(turn).get().abs_diff_eq(turn, 1e-4));
        }
    }

    #[test]
    fn packing_cuts_off() {
        // A little less than nothing is a whole step less.
        let parts = PackedRotation::new(Quat::from_xyzw(-1e-9, 1e-9, 0.0, 0.999_999_9)).0.map(|part| part.0);
        assert_eq!(parts, [0x7fff, 0x8000, 0x8000, 0x8000 + 29_999]);
    }

    #[test]
    fn directions_keep_four_digits() {
        let direction = Vec3::new(0.6, -0.48, 0.64);
        let found = PackedDirection::new(direction).get();
        assert!(found.abs_diff_eq(direction, 1e-4) && found != direction, "{found}");
        assert_eq!(PackedDirection::new(Vec3::ZERO).get(), Vec3::ZERO);
    }
}
