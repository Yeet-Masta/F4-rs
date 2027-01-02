//! How a fight goes for one fighter: what they know of their target, how bold they are, and whom they cannot reach.
//!
//! A [`State`] only remembers and decides. Its [`Fighter`](super::controller::Fighter) tells it what is going on.

mod courage;
mod reach;
mod save;
mod target;

use f4_core::{random::Random, settings::settings};
use f4_world::time::{Clock, TimeStamp};

pub use self::{
    courage::{ConfidenceLevels, Courage, CourageSettings, FleeFacts, HideFacts, HideSettings, Strengths, Weighing},
    reach::{Place, Reach, ReachChange, UnreachablePlace, UnreachableTarget},
    target::{Engagement, Report, TargetSight, Trace, Traces, VisibilitySettings},
};

/// The number of a danger, such as a line of fire. Saves have it too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ThreatId(pub u32);

/// How a fight goes for one fighter.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// What they know of their target.
    pub target: TargetSight,
    /// How bold they are.
    pub courage: Courage,
    /// Whom and what they cannot reach.
    pub reach: Reach,
    /// What happened to them, and when.
    pub past: Past,
    /// The dangers that are near.
    pub dangers: Dangers,
    /// Whether they flee.
    pub is_fleeing: bool,
    /// Whether the fight is being prepared. The original never turns this on.
    pub is_initializing: bool,
}

impl State {
    /// How a fight begins. Chance makes some people a little bolder than others.
    pub fn new(settings: &CourageSettings, random: &mut Random, clock: Clock) -> Self {
        Self {
            target: TargetSight::UNKNOWN,
            courage: Courage::new(settings, random),
            reach: Reach::default(),
            past: Past::default(),
            dangers: Dangers::new(clock),
            is_fleeing: false,
            is_initializing: false,
        }
    }
}

/// What happened to a fighter, and when.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Past {
    /// When they attacked last.
    pub attacked_at: TimeStamp,
    /// When somebody attacked them last.
    pub was_attacked_at: TimeStamp,
    /// When that hurt them last.
    pub was_hurt_at: TimeStamp,
    /// When they were last unable to do anything.
    pub was_helpless_at: TimeStamp,
    /// When they set out on a way last.
    pub path_started_at: TimeStamp,
    /// The damage of attacks that followed each other quickly.
    damage: f32,
}

settings! {
    /// Which attacks count as one that goes on.
    pub struct DamageSettings {
        /// After so many seconds without an attack, damage is added up from the beginning.
        pause: f32 = Game("fCombatContinousDamageTime", 1.0),
    }
}

impl Past {
    /// Notes that somebody attacked the fighter, with the damage that it did, which may be none.
    pub fn be_attacked(&mut self, damage: f32, settings: &DamageSettings, clock: Clock) {
        let is_first = self.was_attacked_at.elapsed(clock) >= settings.pause;
        self.damage = if is_first { 0.0 } else { self.damage } + damage;
        self.was_attacked_at = TimeStamp::now(clock);
        if damage > 0.0 {
            self.was_hurt_at = self.was_attacked_at;
        }
    }

    /// The damage of attacks that followed each other quickly, if that still goes on.
    pub fn recent_damage(&self, settings: &DamageSettings, clock: Clock) -> f32 {
        if self.was_attacked_at.elapsed(clock) >= settings.pause { 0.0 } else { self.damage }
    }
}

/// A danger that will come near the fighter soon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Danger {
    /// Which one it is.
    pub id: ThreatId,
    /// Since when there has been this danger.
    pub began_at: TimeStamp,
}

/// The dangers that are near a fighter.
#[derive(Clone, Debug, PartialEq)]
pub struct Dangers {
    /// Those that were found last.
    pub near: Vec<ThreatId>,
    /// How bad all of them are together.
    pub score: f32,
    /// When they were looked for last.
    checked_at: TimeStamp,
    /// Seconds after that until they are looked for again.
    interval: f32,
}

settings! {
    /// How often somebody looks for dangers.
    pub struct DangerSettings {
        /// Seconds between two times, if there are new dangers anywhere.
        min_interval: f32 = Game("fCombatThreatUpdateTimeMin", 0.125),
        /// Seconds between two times, if there are none.
        max_interval: f32 = Game("fCombatThreatUpdateTimeMax", 0.25),
    }
}

impl Dangers {
    fn new(clock: Clock) -> Self {
        /// Seconds until the first time.
        const FIRST: f32 = 0.1;
        Self { near: Vec::new(), score: 0.0, checked_at: TimeStamp::now(clock), interval: FIRST }
    }

    /// Whether it is time to look for dangers again. `changed_at` is when something about them changed last, anywhere.
    pub fn are_due(&self, changed_at: TimeStamp, settings: &DangerSettings, clock: Clock) -> bool {
        let elapsed = self.checked_at.elapsed(clock);
        elapsed >= self.interval || elapsed >= settings.min_interval && is_later(changed_at, self.checked_at)
    }

    /// Takes in which dangers are near now, and how bad they are together. Says whether one of them is new.
    ///
    /// A danger that began after the last look is new, and so is one that was not near then.
    pub fn take_in(&mut self, found: &[Danger], score: f32) -> bool {
        let is_new = |danger: &Danger| is_later(danger.began_at, self.checked_at) || !self.near.contains(&danger.id);
        let has_new = found.iter().any(is_new);
        self.near = found.iter().map(|danger| danger.id).collect();
        self.score = score;
        has_new
    }

    /// Notes that the fighter has looked for dangers now.
    pub fn finish(&mut self, settings: &DangerSettings, clock: Clock) {
        self.checked_at = TimeStamp::now(clock);
        self.interval = settings.max_interval;
    }
}

fn is_later(time: TimeStamp, other: TimeStamp) -> bool {
    time != other && time.later(other) == time
}
