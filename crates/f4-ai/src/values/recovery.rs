//! How values come back after damage: health, action points, radiation and the conditions of limbs.

use f4_core::settings::settings;
use f4_forms::{
    Link,
    actor_value::{ActorValue, ActorValueKind},
};

use super::{ActorValues, Consequence, Fall, Known, Owner, State, Traits};
use crate::perks::Place;

settings! {
    /// How fast values come back, and when they begin to.
    pub struct Recovery {
        /// Seconds after damage until a condition begins to recover.
        condition_delay: f32 = Game("fDamagedConditionRegenDelay", 5.0),
        /// The same for health, if it does not recover in fights.
        health_delay: f32 = Game("fDamagedHealthRegenDelay", 1.0),
        /// The same for action points.
        action_points_delay: f32 = Game("fDamagedAPRegenDelay", 1.0),
        /// The same for stamina.
        stamina_delay: f32 = Game("fDamagedStaminaRegenDelay", 1.0),
        /// The same for radiation.
        rads_delay: f32 = Game("fDamagedRadsRegenDelay", 1.0),
        /// The longest delay for conditions.
        longest_condition_delay: f32 = Game("fConditionRegenDelayMax", 15.0),
        /// The longest delay for health.
        longest_health_delay: f32 = Game("fHealthRegenDelayMax", 5.0),
        /// The longest delay for action points.
        longest_action_points_delay: f32 = Game("fActionPointsRegenDelayMax", 5.0),
        /// The longest delay for stamina.
        longest_stamina_delay: f32 = Game("fStaminaRegenDelayMax", 5.0),
        /// The longest delay for radiation.
        longest_rads_delay: f32 = Game("fRadsRegenDelayMax", 5.0),
        /// Health that people who cannot die get back in each second while they do not fight, beside the rest.
        essential_health: f32 = Game("fEssentialNonCombatHealRateBonus", 5.0),
        /// Fatigue that they lose in each second then, in place of the rest.
        essential_fatigue: f32 = Game("fEssentialNonCombatFatigueRate", 10.0),
        /// Radiation that they lose in each second then, in place of the rest.
        essential_rads: f32 = Game("fEssentialNonCombatRadsRate", 10.0),
        /// Factor in fights for the health of somebody who has fallen down, if theirs would not recover.
        fallen_in_combat: f32 = Game("fEssentialDownCombatHealthRegenMult", 0.75),
        /// Factor in fights for action points.
        action_points_in_combat: f32 = Game("fCombatActionPointsRegenRateMult", 0.75),
        /// Factor in fights for conditions.
        condition_in_combat: f32 = Game("fCombatConditionRegenRateMult", 0.2),
        /// Seconds that it takes to get back the health at which somebody falls down.
        bleedout_seconds: f32 = Game("fBleedoutRate", 15.0),
    }
}

/// Seconds until values begin to recover.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Delays {
    /// Health.
    pub health: f32,
    /// The conditions of all limbs.
    pub conditions: f32,
    /// Stamina.
    pub stamina: f32,
    /// Action points.
    pub action_points: f32,
    /// Radiation.
    pub rads: f32,
}

/// The values of which each has a delay of its own.
#[derive(Clone, Copy, Debug)]
enum Delayed {
    Health,
    Conditions,
    Stamina,
    ActionPoints,
    Rads,
}

impl Delays {
    fn get_mut(&mut self, delayed: Delayed) -> &mut f32 {
        match delayed {
            Delayed::Health => &mut self.health,
            Delayed::Conditions => &mut self.conditions,
            Delayed::Stamina => &mut self.stamina,
            Delayed::ActionPoints => &mut self.action_points,
            Delayed::Rads => &mut self.rads,
        }
    }
}

impl Recovery {
    fn longest(&self, delayed: Delayed) -> f32 {
        match delayed {
            Delayed::Health => self.longest_health_delay,
            Delayed::Conditions => self.longest_condition_delay,
            Delayed::Stamina => self.longest_stamina_delay,
            Delayed::ActionPoints => self.longest_action_points_delay,
            Delayed::Rads => self.longest_rads_delay,
        }
    }
}

/// What the speed of a recovery is made of.
#[derive(Clone, Copy, Debug)]
struct Speed {
    /// What comes back in each second, if `percent` gives nothing.
    fixed: f32,
    /// A value that says how many percent of `of` come back in each second.
    percent: Option<(Known, Link<ActorValue>)>,
    /// Factor in fights.
    in_combat: f32,
    /// Where perks change it.
    perks: Option<Place>,
    /// A value with a factor for it, in percent.
    factor: Option<Known>,
    /// Added to the result.
    bonus: f32,
}

impl Speed {
    /// What comes back is always the same, whatever else there is.
    fn fixed(fixed: f32) -> Self {
        Self { fixed, percent: None, in_combat: 1.0, perks: None, factor: None, bonus: 0.0 }
    }
}

impl<O: Owner> ActorValues<'_, O> {
    /// Keeps a delay until something recovers, if it is longer than what is left of the one before. A delay of 0 ends
    /// it at once. None is longer than the settings allow.
    pub fn delay(&mut self, value: Link<ActorValue>, seconds: f32) {
        let Some((delayed, delays)) = self.delayed(value).zip(self.values.delays.as_mut()) else { return };
        let delay = delays.get_mut(delayed);
        if seconds == 0.0 || seconds > *delay {
            *delay = seconds.min(self.rules.tuning.recovery.longest(delayed));
        }
    }

    /// Lets health, conditions, radiation, stamina and action points recover for some seconds.
    pub fn recover(&mut self, seconds: f32) {
        let is_straining = self.owner.state().is_straining;
        self.recover_health(seconds);
        self.recover_kept(Known::Stamina, seconds, !is_straining);
        self.recover_conditions(seconds);
        self.recover_kept(Known::Rads, seconds, true);
        if !is_straining {
            self.recover_kept(Known::ActionPoints, seconds, true);
        }
    }

    /// Lets health recover. A companion who lies on the ground gets up a while later.
    pub fn recover_health(&mut self, seconds: f32) {
        self.recover_kept(Known::Health, seconds, true);
        let State { fall, needs_help, is_companion, is_down_for_now, .. } = self.owner.state();
        if fall == Fall::Essential && is_companion && !needs_help && !is_down_for_now {
            self.consequences.push(Consequence::StaysDown(self.rules.tuning.limits.companion_down));
        }
    }

    /// Lets the conditions of limbs recover.
    pub fn recover_conditions(&mut self, seconds: f32) {
        if self.is_delayed(Known::PerceptionCondition.link(), seconds) {
            return;
        }
        for &condition in &self.rules.conditions {
            if !self.rules.traits(condition).contains(Traits::DOES_NOT_RECOVER) {
                self.recover_now(condition, seconds);
            }
        }
    }

    /// Lets one of [`Values::KEPT_APART`] recover if it is damaged. The delay gets shorter also if it `can` not.
    fn recover_kept(&mut self, known: Known, seconds: f32, can: bool) {
        let value = known.link();
        let is_delayed = self.is_delayed(value, seconds);
        if can && !is_delayed && self.values.is_damaged(value) == Some(true) {
            self.recover_now(value, seconds);
        }
    }

    fn recover_now(&mut self, value: Link<ActorValue>, seconds: f32) {
        let rate = self.recovery_rate(value);
        if rate > 0.0 {
            self.restore(value, rate * seconds);
        }
    }

    /// How much of a value comes back in each second.
    pub fn recovery_rate(&mut self, value: Link<ActorValue>) -> f32 {
        const PERCENT: f32 = 0.01;

        let speed = self.speed(value);
        let mut rate = speed.fixed;
        if let Some((percent, of)) = speed.percent {
            let part = self.now(percent.link()) * PERCENT;
            if part > 0.0 {
                rate = self.permanent(of) * part;
            }
        }
        if rate > 0.0 {
            let state = self.owner.state();
            let is_exempt = value == Known::Health.link() && state.recovers_in_combat;
            if state.is_in_combat && !is_exempt {
                rate *= speed.in_combat;
            }
            if let Some(place) = speed.perks {
                rate = self.owner.ask_perks(place, rate);
            }
            if let Some(factor) = speed.factor {
                rate *= self.now(factor.link()) * PERCENT;
            }
        }
        speed.bonus + rate
    }

    fn speed(&mut self, value: Link<ActorValue>) -> Speed {
        let settings = self.rules.tuning.recovery;
        let state = self.owner.state();
        let is_essential_in_peace = state.is_essential && !state.is_in_combat && !state.is_player;
        match Known::of(value) {
            Some(Known::Health) => self.health_speed(&state, is_essential_in_peace),
            Some(Known::ActionPoints) => Speed {
                percent: Some((Known::ActionPointsRate, value)),
                in_combat: settings.action_points_in_combat,
                factor: Some(Known::ActionPointsRateFactor),
                ..Speed::fixed(0.0)
            },
            Some(Known::Fatigue) if is_essential_in_peace => Speed::fixed(settings.essential_fatigue),
            Some(Known::Fatigue) => Speed {
                percent: Some((Known::FatigueRate, Known::FatigueActionPointsMax.link())),
                factor: Some(Known::FatigueRateFactor),
                ..Speed::fixed(0.0)
            },
            Some(Known::Rads) if is_essential_in_peace => Speed::fixed(settings.essential_rads),
            Some(Known::Rads) => Speed {
                percent: Some((Known::RadsRate, Known::RadHealthMax.link())),
                factor: Some(Known::RadsRateFactor),
                ..Speed::fixed(0.0)
            },
            _ if self.rules.kind(value) == ActorValueKind::Condition => Speed {
                percent: Some((Known::ConditionRate, value)),
                in_combat: settings.condition_in_combat,
                factor: Some(Known::ConditionRateFactor),
                ..Speed::fixed(self.owner.of_race(Known::ConditionRate.link()))
            },
            _ => Speed::fixed(0.0),
        }
    }

    fn health_speed(&mut self, state: &State, is_essential_in_peace: bool) -> Speed {
        let settings = self.rules.tuning.recovery;
        let in_combat = self.now(Known::CombatHealthRecovery.link());
        let has_bonus = is_essential_in_peace && !state.has_no_essential_bonus;
        let speed = Speed {
            percent: Some((Known::HealRate, Known::Health.link())),
            in_combat,
            perks: Some(Place::RECOVERED_HEALTH),
            factor: Some(Known::HealRateFactor),
            bonus: if has_bonus { settings.essential_health } else { 0.0 },
            ..Speed::fixed(0.0)
        };
        if state.fall == Fall::Stands {
            return speed;
        }
        let in_combat = if in_combat == 0.0 { settings.fallen_in_combat } else { in_combat };
        let fallen = Speed { percent: None, in_combat, ..speed };
        let waits = state.needs_help || state.is_companion && state.is_in_combat && !state.fights_player;
        if waits { Speed { bonus: 0.0, ..fallen } } else { Speed { fixed: self.bleedout_rate(state), ..fallen } }
    }

    fn bleedout_rate(&mut self, state: &State) -> f32 {
        if state.bleedout_rate != 0.0 {
            return state.bleedout_rate;
        }
        let whole = self.permanent(Known::Health.link());
        let health = self.rules.tuning.bleedout.health(whole, state.bleedout_health, state.bleedout_part);
        let rate = health / self.rules.tuning.recovery.bleedout_seconds;
        self.consequences.push(Consequence::BleedoutRate(rate));
        rate
    }

    /// Lets a value wait after it was harmed.
    pub(super) fn delay_recovery(&mut self, value: Link<ActorValue>, change: f32) {
        let settings = self.rules.tuning.recovery;
        let grows = self.rules.traits(value).contains(Traits::GROWS_WITH_HARM);
        let is_harm = if grows { change > 0.0 } else { change < 0.0 };
        let Some(delayed) = self.delayed(value) else { return };
        let delay = match delayed {
            Delayed::Health if self.now(Known::CombatHealthRecovery.link()) != 0.0 => 0.0,
            Delayed::Health => settings.health_delay,
            Delayed::Conditions => settings.condition_delay,
            Delayed::Stamina => settings.stamina_delay,
            Delayed::ActionPoints => settings.action_points_delay,
            Delayed::Rads => settings.rads_delay,
        };
        if is_harm && self.values.delays.as_mut().is_some_and(|delays| *delays.get_mut(delayed) < delay) {
            self.delay(value, delay);
        }
    }

    /// Lets the delay of a value pass, and says whether some of it is left.
    fn is_delayed(&mut self, value: Link<ActorValue>, seconds: f32) -> bool {
        let Some((delayed, delays)) = self.delayed(value).zip(self.values.delays.as_mut()) else { return false };
        let delay = delays.get_mut(delayed);
        *delay = if *delay > 0.0 { (*delay - seconds).max(0.0) } else { *delay };
        *delay > 0.0
    }

    fn delayed(&self, value: Link<ActorValue>) -> Option<Delayed> {
        if self.rules.kind(value) == ActorValueKind::Condition {
            return Some(Delayed::Conditions);
        }
        match Known::of(value)? {
            Known::Health => Some(Delayed::Health),
            Known::Stamina => Some(Delayed::Stamina),
            Known::ActionPoints => Some(Delayed::ActionPoints),
            Known::Rads => Some(Delayed::Rads),
            _ => None,
        }
    }
}
