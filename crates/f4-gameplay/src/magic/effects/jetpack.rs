//! Jetpacks, which use up a value for as long as they push.

use f4_ai::values::{Known, Layer};

use super::{MotionState, Step};
use crate::magic::active::{Affected, EffectKey, ValueKind, World};

/// How a jetpack is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Jetpack {
    /// How fast it moves somebody up, in game units per second.
    pub climb: f32,
    /// How long it has pushed since somebody was on the ground, in seconds.
    pub pushed: f32,
    /// Whether it pushes now.
    pub is_on: bool,
}

/// How strongly a jetpack has to push to hold somebody where they are.
const HOVERING: f32 = 100.0;
/// What each point above [`HOVERING`] adds to the speed in a second: a hundredth of gravity, which is 686.93 game units
/// per second squared.
const SPEED_FOR_THRUST: f32 = 6.869_333_3;
/// How long somebody falls until they are this much faster: 1 by gravity.
const SECONDS_FOR_SPEED: f32 = 0.001_455_745_3;

impl<W: World> Affected<'_, W> {
    fn jetpack(&mut self, key: EffectKey) -> Option<Jetpack> {
        if let ValueKind::Jetpack(jetpack) = self.value_of(key)?.kind { Some(jetpack) } else { None }
    }

    fn change_jetpack(&mut self, key: EffectKey, change: impl FnOnce(&mut Jetpack)) {
        self.change_work(key, |work| {
            if let ValueKind::Jetpack(jetpack) = &mut work.kind {
                change(jetpack);
            }
        });
    }

    fn jetpacks(&mut self) -> Vec<EffectKey> {
        let mut keys = self.effects.keys();
        keys.retain(|&key| self.jetpack(key).is_some());
        keys
    }

    /// The player pressed the button to jump while they were in the air and free to move. A jetpack with enough fuel
    /// begins to push.
    pub fn turn_on_jetpack(&mut self) {
        for key in self.jetpacks() {
            let Some(step) = self.step_of(key) else { continue };
            let (Some(target), Some(value)) = (step.target, self.value_of(key).and_then(|work| work.value)) else {
                continue;
            };
            let least = self.world.permanent_value(target, value) * 0.01 * self.rules.tuning.effects.flight.least_fuel;
            if self.world.value(target, value) > least {
                self.start_thrust(&step);
            }
        }
    }

    /// The player let go of the button, or opened a menu. All jetpacks stop to push.
    pub fn turn_off_jetpack(&mut self) {
        for key in self.jetpacks() {
            if let (Some(step), Some(Jetpack { is_on: true, .. })) = (self.step_of(key), self.jetpack(key)) {
                self.stop_thrust(&step);
            }
        }
    }

    fn start_thrust(&mut self, step: &Step<'_>) {
        let Some(target) = step.target else { return };
        let Some(motion) = self.world.motion(target) else { return };
        let pushes_once = self.rules.tuning.effects.flight.pushes_once;
        self.world.start_thrust(target);
        self.change_jetpack(step.key, |jetpack| {
            if motion.is_falling {
                jetpack.climb = motion.climb;
            } else if jetpack.pushed == 0.0 {
                jetpack.climb = 0.0;
            }
            if !pushes_once {
                jetpack.pushed = 0.0;
            }
            jetpack.is_on = true;
        });
    }

    fn stop_thrust(&mut self, step: &Step<'_>) {
        let (Some(target), Some(jetpack)) = (step.target, self.jetpack(step.key)) else { return };
        let Some(motion) = self.world.motion(target) else { return };
        let flies = motion.state == MotionState::OnJetpack;
        self.world.stop_thrust(target, flies.then_some(-(jetpack.climb * SECONDS_FOR_SPEED)));
        self.change_jetpack(step.key, |jetpack| jetpack.is_on = false);
    }

    /// Nothing is used up on the ground, or in the air without the jetpack.
    pub(super) fn go_on_with_jetpack(&mut self, step: &Step<'_>, seconds: f32) {
        let Some(motion) = step.target.and_then(|target| self.world.motion(target)) else { return };
        match motion.state {
            MotionState::OnJetpack => self.fly(step, seconds),
            MotionState::OnGround => {
                let Some(jetpack) = self.jetpack(step.key).filter(|jetpack| jetpack.pushed > 0.0) else { return };
                if jetpack.is_on {
                    self.stop_thrust(step);
                }
                self.change_jetpack(step.key, |jetpack| jetpack.pushed = 0.0);
            }
            MotionState::Other => {}
        }
    }

    fn fly(&mut self, step: &Step<'_>, seconds: f32) {
        let flight = self.rules.tuning.effects.flight;
        let (Some(target), Some(jetpack)) = (step.target, self.jetpack(step.key)) else { return };
        let Some(value) = self.value_of(step.key).and_then(|work| work.value) else { return };
        let whole = self.world.permanent_value(target, value);
        let left = self.world.value(target, value);
        let percent_left = if left >= 0.0 { left / whole * 100.0 } else { 0.0 };

        // How much of the first strong push is left.
        let mut first = 1.0;
        let mut thrust = 0.0;
        let mut pushed = jetpack.pushed;
        let blend = |first: f32, at_first: f32, later: f32| (1.0 - first) * later + at_first * first;
        if jetpack.is_on {
            thrust = flight.later_thrust;
            if pushed < flight.change {
                first = (flight.change - pushed) / flight.change;
                thrust = blend(first, flight.first_thrust, flight.later_thrust);
            }
            pushed += seconds;
            self.change_jetpack(step.key, |jetpack| jetpack.pushed = pushed);
        }
        let percent_used = if flight.change > pushed {
            blend(first, flight.first_drain, flight.later_drain)
        } else {
            flight.later_drain
        };
        let used = percent_used * (whole * 0.01);
        if self.world.wears_power_armor(target) && value == Known::ActionPoints.link() {
            self.drain_armor((used - percent_used) * flight.power * seconds);
        }

        if let Some(active) = self.effects.get_mut(step.key) {
            active.magnitude = -used;
        }
        self.go_on_with_values(step.key, seconds);
        self.teach(step.key, seconds);
        // What is undefined counts as empty.
        let is_empty = |world: &mut W| !matches!(world.value(target, value), left if left > 0.0);
        if percent_left > 0.0 && is_empty(self.world) {
            // The last bit does not last for the whole time.
            thrust *= (percent_left / (self.strength_of(step.key) * seconds)).abs();
        }

        if self.world.motion(target).is_some() {
            let climb = jetpack.climb + (thrust - HOVERING) * SPEED_FOR_THRUST * seconds;
            self.change_jetpack(step.key, |jetpack| jetpack.climb = climb);
            self.world.push_up(target, climb, seconds);
            if climb < 0.0 && self.world.motion(target).is_some_and(|motion| motion.fallen <= 0.0) {
                self.world.fall_from_here(target);
            }
        }
        if is_empty(self.world) {
            self.stop_thrust(step);
        }
    }

    /// Takes power from the armor of the player.
    fn drain_armor(&mut self, amount: f32) {
        let Some(player) = self.world.player() else { return };
        let rate = self.world.power_drain_rate().map_or(1.0, |rate| self.world.value(player, rate));
        let battery = Known::PowerArmorBattery.link();
        self.world.change_value(player, Layer::Damage, battery, amount * rate, None);
    }

    pub(super) fn finish_jetpack(&mut self, step: &Step<'_>) {
        if self.jetpack(step.key).is_some_and(|jetpack| jetpack.is_on) {
            self.stop_thrust(step);
        }
    }
}
