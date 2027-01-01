//! How long fighters wait, how far they go, and how likely they block, throw something or change cover.
//!
//! Each group of settings has the formulas that use it. What else they need is a part of the
//! [`CombatStyle`](f4_forms::combat::CombatStyle), a [`Temper`], and a few numbers about the fight.
//! Chances are from 0 to 1, distances in game units and times in seconds.

pub mod casting;
pub mod close;
pub mod cover;
pub mod flight;
pub mod guns;
pub mod melee;
pub mod ranged;
pub mod ranges;
pub mod temper;
pub mod threats;

pub use temper::Temper;

/// A least and a greatest distance.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Range {
    /// The least.
    pub min: f32,
    /// The greatest.
    pub max: f32,
}

/// How badly the limbs are hurt that somebody attacks with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Injuries {
    /// None is crippled.
    None,
    /// One is crippled.
    One,
    /// Several are crippled.
    Several,
}

impl Injuries {
    /// The injuries of somebody with this many `crippled` limbs to attack with. Some races do not mind them.
    pub fn new(crippled: u32, race_minds: bool) -> Self {
        match crippled {
            _ if !race_minds => Self::None,
            0 => Self::None,
            1 => Self::One,
            _ => Self::Several,
        }
    }
}

/// What is the given `part` of the way from `start` to `end`. It goes on beyond both.
pub fn mix(start: f32, end: f32, part: f32) -> f32 {
    (end - start) * part + start
}

/// What `value` becomes if `from` is stretched onto `onto`. It stays between the two ends.
pub fn stretch(value: f32, from: [f32; 2], onto: [f32; 2]) -> f32 {
    let part = match (value - from[0]) / (from[1] - from[0]) {
        part if part > 1.0 => 1.0,
        part if part >= 0.0 => part,
        // Also if `value` and both ends of `from` are the same, where the part is undefined.
        _ => 0.0,
    };
    mix(onto[0], onto[1], part)
}

/// Like [`stretch`], with a bend at the second of three points.
pub fn stretch_bent(value: f32, from: [f32; 3], onto: [f32; 3]) -> f32 {
    let half = if value > from[1] { 1 } else { 0 };
    stretch(value, [from[half], from[half + 1]], [onto[half], onto[half + 1]])
}

/// What a `lean` from -1 to 1 chooses among three numbers, the second of which stands for 0.
pub fn lean(lean: f32, [low, middle, high]: [f32; 3]) -> f32 {
    if lean > 0.0 { mix(middle, high, lean) } else { mix(low, middle, lean + 1.0) }
}

#[cfg(test)]
mod tests {
    use super::{Injuries, lean, mix, stretch, stretch_bent};

    #[test]
    fn mixing_goes_on_beyond_the_ends_and_stretching_does_not() {
        assert_eq!([-1.0, 0.0, 0.5, 2.0].map(|part| mix(10.0, 20.0, part)), [0.0, 10.0, 15.0, 30.0]);
        let stretched = [0.0, 2.0, 3.0, 9.0].map(|value| stretch(value, [2.0, 4.0], [10.0, 20.0]));
        assert_eq!(stretched, [10.0, 10.0, 15.0, 20.0]);
        assert_eq!([1.0, 2.0, 3.0].map(|value| stretch(value, [2.0, 2.0], [10.0, 20.0])), [10.0, 10.0, 20.0]);
    }

    #[test]
    fn three_numbers_bend_in_the_middle() {
        assert_eq!([-1.0, -0.5, 0.0, 0.5, 1.0].map(|by| lean(by, [0.0, 2.0, 10.0])), [0.0, 1.0, 2.0, 6.0, 10.0]);
        let bent = [0.0, 1.0, 2.0, 4.0, 9.0].map(|value| stretch_bent(value, [0.0, 2.0, 6.0], [8.0, 4.0, 0.0]));
        assert_eq!(bent, [8.0, 6.0, 4.0, 2.0, 0.0]);
    }

    #[test]
    fn some_races_do_not_mind_injuries() {
        assert_eq!([0, 1, 2, 5].map(|count| Injuries::new(count, true)), {
            [Injuries::None, Injuries::One, Injuries::Several, Injuries::Several]
        });
        assert_eq!(Injuries::new(5, false), Injuries::None);
    }
}
