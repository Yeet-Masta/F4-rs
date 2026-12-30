//! The game's random numbers.

use std::{f32::consts::TAU, sync::LazyLock};

use rand_mt::Mt;

/// Random numbers from a Mersenne Twister, turned into ranges the way the game does it.
///
/// The same seed gives the same numbers as in the game.
#[derive(Clone, Debug)]
pub struct Random(Mt);

impl Random {
    /// Starts a new sequence. Seed 0 is the same as seed 1.
    pub fn new(seed: u32) -> Self {
        Self(Mt::new(seed.max(1)))
    }

    /// Any number but `u32::MAX`.
    pub fn number(&mut self) -> u32 {
        loop {
            let number = self.0.next_u32();
            if number != u32::MAX {
                return number;
            }
        }
    }

    /// A number from 0 to just below 1.
    pub fn unit(&mut self) -> f32 {
        self.uniform(0.0, 0.99999)
    }

    /// A number from -1 to just below 1.
    pub fn signed_unit(&mut self) -> f32 {
        self.uniform(-1.0, 0.99999)
    }

    /// An angle from 0 to just below a full turn, in radians.
    pub fn angle(&mut self) -> f32 {
        self.uniform(0.0, TAU - 1e-5)
    }

    /// An angle from half a turn back to just below half a turn forward, in radians.
    pub fn signed_angle(&mut self) -> f32 {
        self.angle() - std::f32::consts::PI
    }

    /// A number from `min` to just below `max`.
    pub fn between(&mut self, min: f32, max: f32) -> f32 {
        self.unit() * (max - min) + min
    }

    /// A number between two others, whichever is greater. Equal ones use up no random number.
    pub fn between_any_order(&mut self, a: f32, b: f32) -> f32 {
        if a == b { a } else { self.between(a.min(b), a.max(b)) }
    }

    /// A whole number from `min` up to but not including `max`.
    pub fn integer_between(&mut self, min: i32, max: i32) -> i32 {
        min.wrapping_add((self.unit() * max.wrapping_sub(min) as f32) as i32)
    }

    /// A whole number from 0 up to but not including `count`, or 0 when there is no choice.
    pub fn below(&mut self, count: u32) -> u32 {
        if count <= 1 { 0 } else { (self.unit() * count as f32) as u32 }
    }

    /// A whole number from `min` up to but not including `max`, or 0 when `max` is 0.
    pub fn index_between(&mut self, min: u32, max: u32) -> u32 {
        if max == 0 {
            return 0;
        }
        // Were `max` the smaller one, the distance would wrap around and so would the result.
        min.wrapping_add((self.unit() * max.wrapping_sub(min) as f32) as u32)
    }

    fn uniform(&mut self, min: f32, max: f32) -> f32 {
        const ONE_STEP: f32 = 1.0 / (1u64 << 32) as f32;
        self.0.next_u32() as f32 * ONE_STEP * (max - min) + min
    }
}

/// A number from 0 to just below 1 that is always the same for the same `index`.
///
/// There are 512 of them, and they repeat after that.
pub fn fixed_unit(index: usize) -> f32 {
    static NUMBERS: LazyLock<[f32; 512]> = LazyLock::new(|| {
        let mut random = Random::new(1);
        std::array::from_fn(|_| random.unit())
    });
    NUMBERS[index % NUMBERS.len()]
}
