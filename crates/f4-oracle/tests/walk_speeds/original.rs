//! What the tests need to call the game: its types, and made-up values for them.

use std::f32::consts::{PI, TAU};

use f4_core::random::Random;
use f4_forms::movement::Speeds;
use f4_navigation::walk::{Motion, smoothing::Limits};
use glam::Vec3;
use proptest::prelude::*;

/// Calls a function of the game with these arguments.
macro_rules! call {
    ($game:expr, $address:literal, ($($type:ty),*) $(-> $result:ty)?, $($argument:expr),*) => {
        // SAFETY: the signature is that of the original, and what the arguments point to lives until it returns.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}
pub(crate) use call;

/// Fails a test if two vectors are not the same to the last bit. Only the sign of a 0 may differ.
macro_rules! assert_vectors {
    ($ours:expr, $theirs:expr) => {
        let (ours, theirs): (glam::Vec3, glam::Vec3) = ($ours, $theirs.into());
        for (ours, theirs) in (ours + 0.0).to_array().into_iter().zip((theirs + 0.0).to_array()) {
            f4_oracle::assert_same!(ours, theirs);
        }
    };
}
pub(crate) use assert_vectors;

/// A point that the game keeps in a vector register.
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Aligned(pub [f32; 3]);

impl From<Vec3> for Aligned {
    fn from(vector: Vec3) -> Self {
        Self(vector.to_array())
    }
}

impl From<Aligned> for Vec3 {
    fn from(Aligned(parts): Aligned) -> Self {
        parts.into()
    }
}

/// `MovementVector`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Movement {
    pub direction: Aligned,
    pub speed: f32,
}

impl From<Motion> for Movement {
    fn from(motion: Motion) -> Self {
        Self { direction: motion.direction.into(), speed: motion.speed }
    }
}

/// Values at random, which are often at the limits that formulas have.
pub struct Choices(pub Random);

impl Choices {
    pub fn one_in(&mut self, count: u32) -> bool {
        self.0.below(count) == 0
    }

    pub fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.0.below(1 << 20) as f32 / (1 << 20) as f32
    }

    /// An angle, also beyond half a turn.
    pub fn angle(&mut self) -> f32 {
        match self.0.below(10) {
            0 => 0.0,
            1 => PI / 4.0 * self.0.below(9) as f32 - PI,
            2 => self.between(-3.0 * TAU, 3.0 * TAU),
            3 | 4 => self.between(-0.02, 0.02),
            _ => self.between(-PI, PI),
        }
    }

    pub fn angles(&mut self) -> Vec3 {
        let heading = self.angle();
        if self.one_in(2) {
            return Vec3::new(0.0, 0.0, heading);
        }
        let roll = if self.one_in(3) { self.between(-1.0, 1.0) } else { 0.0 };
        Vec3::new(self.between(-1.5, 1.5), roll, heading)
    }

    pub fn speed(&mut self) -> f32 {
        match self.0.below(10) {
            0 | 1 => 0.0,
            2 => 5.0,
            3 => self.between(0.0, 10.0),
            _ => self.between(0.0, 700.0),
        }
    }

    pub fn motion(&mut self) -> Motion {
        Motion { direction: self.angles(), speed: self.speed() }
    }

    pub fn vector(&mut self, longest: f32) -> Vec3 {
        let [x, y, z] = [0; 3].map(|_| if self.one_in(6) { 0.0 } else { self.between(-longest, longest) });
        Vec3::new(x, y, z)
    }

    /// Speeds of a movement type. Some kinds cannot do everything, and some run more slowly than they walk.
    pub fn speeds(&mut self) -> Speeds {
        let mut speeds = Speeds::default();
        for (axis, speeds) in speeds.iter_mut().enumerate() {
            let most = if axis < 4 { 600.0 } else { 8.0 };
            speeds.fill_with(|| if self.one_in(16) { 0.0 } else { self.between(0.0, most) });
            if !self.one_in(8) {
                speeds.sort_by(f32::total_cmp);
            }
        }
        speeds
    }

    pub fn seconds(&mut self) -> f32 {
        match self.0.below(16) {
            0 => self.between(0.1, 1.0),
            1 => 1.0 / 30.0,
            _ => self.between(0.004, 0.05),
        }
    }

    pub fn limits(&mut self) -> Limits {
        let turn = [0; 3].map(|_| self.between(0.0, 8.0));
        let [acceleration, deceleration] = [0; 2].map(|_| if self.one_in(8) { 0.0 } else { self.between(0.0, 1500.0) });
        Limits { acceleration, deceleration, turn: turn.into(), turn_acceleration: self.between(0.0, 40.0) }
    }
}

/// Settings of a test that tries this many inputs.
pub fn many(cases: u32) -> ProptestConfig {
    ProptestConfig { failure_persistence: None, ..ProptestConfig::with_cases(cases) }
}
