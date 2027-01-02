//! The charge of the fusion core, and what uses it.
//!
//! As long as somebody is inside, the charge is an actor value, and the core itself is not in their inventory. It is -1
//! without a core.

use f4_ai::values::Known;
use f4_core::settings::settings;
use f4_forms::{Link, actor_value::ActorValue};

settings! {
    /// The charge of a core, and what uses it.
    pub struct BatteryRules {
        /// The charge of a new core.
        capacity: f32 = Game("fNewBatteryCapacity", 100.0),
        /// What running takes in a second.
        running: f32 = Game("fPowerArmorPowerDrainPerSecondRunning", 0.5),
        /// What an action point takes.
        action_point: f32 = Game("fPowerArmorPowerDrainPerActionPoint", 0.5),
        /// Below this charge, the player hears a warning.
        low: f32 = Game("fPowerArmorLowBatterySoundThreshold", 25.0),
        /// The action points that somebody gets back who leaves armor without charge.
        points_after_leaving: f32 = Game("fAPRestoredOnPowerArmorExit", 30.0),
    }
}

/// The charge of somebody in armor without a core.
pub const NO_CORE: f32 = -1.0;

/// The charge.
pub fn charge() -> Link<ActorValue> {
    Known::PowerArmorBattery.link()
}

impl BatteryRules {
    /// The harm that using so much charge does to it, or nothing if there is no charge or nothing is used.
    ///
    /// `rate` is the value by which the player uses more or less of it, if there is one.
    pub fn drain(&self, amount: f32, charge: f32, rate: Option<f32>) -> Option<f32> {
        if charge > 0.0 {
            let amount = rate.map_or(amount, |rate| amount * rate);
            (amount > 0.0).then_some(amount)
        } else {
            None
        }
    }

    /// How much charge the player uses, as their action points were `before` and changed by this.
    pub fn for_action_points(&self, before: f32, by: f32) -> Option<f32> {
        (before > 0.0 && by < 0.0).then_some(-(self.action_point * by))
    }

    /// How the charge changes if a core is put in that has this part of its charge left. Without a part, it is full.
    pub(super) fn missing(&self, left: Option<f32>) -> Option<f32> {
        left.filter(|left| *left >= 0.0).map(|left| self.capacity * left - self.capacity)
    }
}

/// Whether somebody in power armor is as slow as with crippled legs: it has no core. Their own legs do not count.
pub fn is_slow(charge: f32) -> bool {
    /// A little above the charge without a core.
    const LEAST: f32 = -0.99;
    charge <= LEAST
}
