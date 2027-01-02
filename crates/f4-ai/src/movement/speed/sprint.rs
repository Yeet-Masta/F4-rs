//! What sprinting takes, and when it ends.

use f4_core::{formulas::movement::SprintCost, settings::settings};

settings! {
    /// Sprinting, beside [`SprintCost`].
    pub struct SprintSettings {
        /// How much of its charge a power armor loses per second.
        battery_drain: f32 = Game("fSprintBatteryDrainRate", 15.0),
        /// For how many seconds nothing comes back after all of it was used.
        pause: f32 = Game("fOutOfBreathActionPointsRegenDelay", 2.0),
    }
}

/// What somebody sprints with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fuel {
    /// Action points.
    ActionPoints,
    /// The charge of a power armor.
    Battery,
    /// Another value, which loses a point in each frame.
    Other,
}

/// Somebody who may sprint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sprinter {
    /// Whether this is the player.
    pub is_player: bool,
    /// Whether they sprint.
    pub sprints: bool,
    /// Whether they carry too much.
    pub is_overloaded: bool,
    /// Whether perks let them run with too much.
    pub runs_overloaded: bool,
    /// Their pace. See [`pace`](super::pace).
    pub pace: f32,
    /// Whether they ride.
    pub rides: bool,
    /// Whether nothing can harm them.
    pub is_invulnerable: bool,
    /// Whether the player rides on them.
    pub carries_player: bool,
    /// What they sprint with.
    pub fuel: Fuel,
    /// What they wear and hold weighs.
    pub weight: f32,
    /// Their endurance.
    pub endurance: f32,
}

impl Sprinter {
    /// What a frame takes from them, before perks change it. Who carries too much and runs all the same also pays.
    /// Nobody pays but the player, and whom they ride on.
    pub fn cost(&self, seconds: f32, settings: &SprintSettings, points: &SprintCost) -> Option<f32> {
        let runs_overloaded = self.is_overloaded && self.pace > 1.0 && self.runs_overloaded;
        let sprints = self.sprints && !self.rides && !self.is_invulnerable && (self.is_player || self.carries_player);
        (runs_overloaded || sprints).then(|| match self.fuel {
            Fuel::ActionPoints => {
                let weight = if self.rides { 0.0 } else { self.weight };
                points.action_points(weight, seconds, self.endurance)
            }
            Fuel::Battery => settings.battery_drain * seconds,
            Fuel::Other => 1.0,
        })
    }
}

/// What is heard and done after somebody paid for a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Breath {
    /// They breathe heavily and go on.
    Heavy,
    /// Nothing is left. The sprint ends, nothing comes back for a [pause](SprintSettings::pause), and their speeds have
    /// to be worked out again.
    Out {
        /// Whether one hears them gasp.
        gasps: bool,
    },
}

impl Breath {
    /// What follows when they had `before` and now have `left`. Nothing if they had nothing before either.
    pub fn after(fuel: Fuel, before: f32, left: f32) -> Option<Self> {
        let is_heard = fuel == Fuel::ActionPoints;
        if left > 0.0 {
            is_heard.then_some(Self::Heavy)
        } else {
            (before > 0.0).then_some(Self::Out { gasps: is_heard })
        }
    }
}
