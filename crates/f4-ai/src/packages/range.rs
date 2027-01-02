//! How people range around a leader, as companions do: ahead of them, at their side, or from one good place to the next.
//!
//! This is the procedure `Range`. Near the player, people first look for [waypoints](waypoints) that the makers of a
//! place have set. Without one they find their own [course](course): ahead while the leader walks, and about while they
//! stand. [Formations](formations) say who keeps which place if several follow the same leader, and [speed](speed) how
//! fast they have to be. The ways themselves are up to the caller.

pub mod course;
pub mod formations;
pub mod speed;
pub mod waypoints;

use f4_core::settings::settings;

/// The inputs of the procedure that say where people go. All can be missing, and distances are in game units. The others
/// are for the curves of ways, and for who leads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inputs {
    /// How far ahead people are of a leader who stands.
    pub least_ahead: f32,
    /// How near to their goal is near enough.
    pub near_enough: f32,
    /// How far ahead they are of a leader who runs.
    pub most_ahead: f32,
    /// How far to the side they are.
    pub aside: f32,
    /// How far from a leader who stands they stroll, at least and at most.
    pub stroll: [f32; 2],
    /// Whether they come back now and then to a leader who stands.
    pub returns: bool,
    /// Their group in a formation. Below zero they are in none.
    pub group: i32,
    /// How far they are behind the ones before them in a formation. Without it, a setting says so.
    pub spacing: Option<f32>,
}

impl Default for Inputs {
    fn default() -> Self {
        Self {
            least_ahead: 256.0,
            near_enough: 512.0,
            most_ahead: 1280.0,
            aside: 200.0,
            stroll: [64.0, 384.0],
            returns: true,
            group: 0,
            spacing: None,
        }
    }
}

impl Inputs {
    /// The group in which somebody follows their leader, and how far it is behind the one before. Nothing if they are in
    /// no formation.
    pub fn formation(&self, habits: &Habits) -> Option<(i32, f32)> {
        (self.group >= 0).then(|| (self.group, self.spacing.unwrap_or(habits.spacing)))
    }
}

settings! {
    /// Times and distances for people who range around a leader.
    pub struct Habits {
        /// How many seconds they stay on one side before they change it.
        seconds_on_side: f32 = Game("fAIRangeSideSwitchCooldown", 5.0),
        /// How many seconds a leader has to stand before they stop to range ahead.
        seconds_until_idle: f32 = Game("fAIRangeStartIdlingCooldown", 15.0),
        /// How far they are behind the ones before them in a formation, if the package does not say it.
        spacing: f32 = Game("fAIRangeLineFormationSpacing", 50.0),
    }
}

/// A moment on the clock of the AI, in seconds.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Moment(f32);

impl Moment {
    /// Before all others.
    pub const LONG_AGO: Self = Self(f32::MIN);

    /// So many seconds after `now`.
    pub fn after(now: f32, seconds: f32) -> Self {
        Self(now + seconds)
    }

    /// How many seconds are left until then. Below zero if it has passed.
    pub fn seconds_left(self, now: f32) -> f32 {
        self.0 - now
    }
}

/// How long a leader has to go on standing before somebody stops to range ahead.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patience(Moment);

impl Default for Patience {
    fn default() -> Self {
        Self(Moment::LONG_AGO)
    }
}

impl Patience {
    /// Looks at the leader in a frame. `leader_speed` is in game units for each second.
    ///
    /// `is_busy` tells whether one of the two is in a fight, or the follower does what the player told them.
    pub fn look(&mut self, leader_speed: f32, is_busy: bool, habits: &Habits, now: f32) {
        const STANDS: f32 = 5.0;
        if leader_speed > STANDS || is_busy {
            self.0 = Moment::after(now, habits.seconds_until_idle);
        }
    }

    /// Whether the leader has stood for long enough.
    pub fn is_over(self, now: f32) -> bool {
        self.0.seconds_left(now) <= 0.0
    }
}

mod saves {
    use f4_formats::Result;
    use f4_save::{Reader, Writer};

    use super::Moment;

    impl Moment {
        /// Writes how far it is from now, as the clock begins anew with each start of the game.
        pub fn save(self, now: f32, writer: &mut Writer<'_>) {
            let seconds = if self.is_a_time() { self.0 - now } else { self.0 };
            writer.bytes(seconds.to_le_bytes());
        }

        /// Reads one.
        ///
        /// # Errors
        ///
        /// If the data ends too early.
        pub fn load(now: f32, reader: &mut Reader<'_>) -> Result<Self> {
            let read = Self(reader.read()?);
            Ok(if read.is_a_time() { Self(read.0 + now) } else { read })
        }

        fn is_a_time(self) -> bool {
            self.0 > f32::MIN && self.0 < f32::MAX
        }
    }
}
