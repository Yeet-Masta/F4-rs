//! How much somebody notices, as two whole numbers.

use f4_core::formulas::perception;
use f4_formats::Result;
use f4_save::{Reader, Writer};

/// How much of a target an observer notices.
///
/// Above 0 they know where the target is, at 0 they only noticed something, and below they notice nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Levels {
    /// From what they see.
    pub sight: i16,
    /// From what they hear.
    pub sound: i16,
}

impl Levels {
    /// The level of a sense that has nothing to go by.
    pub const NONE: i16 = -1000;

    /// Nothing seen and nothing heard.
    pub const NOTHING: Self = Self { sight: Self::NONE, sound: Self::NONE };

    /// Both levels of the formula as whole numbers.
    ///
    /// They are rounded up, and what would be 0 becomes -1: only a [`Cause`](super::Cause) other than the target itself
    /// gives a 0.
    pub fn of(detection: perception::Detection) -> Self {
        Self { sight: whole(detection.sight), sound: whole(detection.sound) }
    }

    /// For something that is not the target itself: 0 for each sense that noticed it, or nothing if none did.
    pub(super) fn hint([sight, sound]: [f32; 2]) -> Option<Self> {
        // What is not a number does not count by itself, but it does beside the other sense, as in the original.
        let level = |value: f32| if value <= 0.0 { Self::NONE } else { 0 };
        (sight > 0.0 || sound > 0.0).then(|| Self { sight: level(sight), sound: level(sound) })
    }

    /// The level of the sense that notices more.
    pub fn highest(self) -> i16 {
        self.sight.max(self.sound)
    }

    /// Takes the higher level of each sense. Says whether `other` noticed at least as much as is known now, by sight or
    /// by the better sense.
    pub fn merge(&mut self, other: Self) -> bool {
        *self = Self { sight: self.sight.max(other.sight), sound: self.sound.max(other.sound) };
        (other.sight > 0 && other.sight >= self.sight) || other.highest() >= self.highest()
    }

    /// Writes both.
    pub fn save(self, writer: &mut Writer<'_>) {
        writer.bytes(self.sight.to_le_bytes());
        writer.bytes(self.sound.to_le_bytes());
    }

    /// Reads what [`save`](Self::save) wrote.
    ///
    /// # Errors
    ///
    /// If there is not enough data left.
    pub fn load(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { sight: reader.read()?, sound: reader.read()? })
    }
}

impl Default for Levels {
    fn default() -> Self {
        Self::NOTHING
    }
}

/// A level of the formula as a whole number.
fn whole(level: f32) -> i16 {
    let level = level.ceil();
    // What does not fit into 32 bits is the lowest number there, as on the original's processor.
    let level = if level.abs() < 2_147_483_648.0 { level as i32 } else { i32::MIN };
    if level == 0 { -1 } else { level as i16 }
}

#[cfg(test)]
mod tests {
    use f4_core::formulas::perception::Detection;

    use super::Levels;

    #[test]
    fn ordinary_levels_are_never_zero() {
        let of = |sight, sound| Levels::of(Detection { sight, sound, base_stealth: 0.0, stealth: None });
        assert_eq!(of(0.2, 0.0), Levels { sight: 1, sound: -1 });
        assert_eq!(of(-0.7, -1.5), Levels { sight: -1, sound: -1 });
        assert_eq!(of(f32::NAN, 40_000.0), Levels { sight: 0, sound: -25536 });
    }

    #[test]
    fn merging_keeps_the_higher_of_each() {
        let mut levels = Levels { sight: 10, sound: -20 };
        assert!(!levels.merge(Levels { sight: 5, sound: 3 }));
        assert_eq!(levels, Levels { sight: 10, sound: 3 });
        assert!(levels.merge(Levels { sight: 10, sound: -1000 }));
        assert!(levels.merge(Levels { sight: -5, sound: 30 }));
    }
}
