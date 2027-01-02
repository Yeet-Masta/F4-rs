//! Magic that slows time down for everybody else.

use super::{Deed, Step};
use crate::magic::active::{Affected, Condition, PerkQuestion, World};

/// How slow time is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SlowTime {
    /// Whether the player aims in V.A.T.S. at the moment, which slows time down by itself.
    pub is_aiming: bool,
    /// Whether that changed since the last update, and to what.
    pub change: Option<bool>,
}

impl SlowTime {
    /// The number of the change in a save.
    pub(super) fn number(self) -> u32 {
        match self.change {
            None => 0,
            Some(true) => 1,
            Some(false) => 2,
        }
    }

    pub(super) fn from_number(number: u32) -> Self {
        let change = match number {
            1 => Some(true),
            2 => Some(false),
            _ => None,
        };
        Self { is_aiming: false, change }
    }
}

impl<W: World> Affected<'_, W> {
    /// The player begins to aim in V.A.T.S., or is done with it. Time is not slowed down by magic meanwhile.
    pub fn aim_in_vats(&mut self, is_aiming: bool) {
        for key in self.effects.keys() {
            if let Some(Deed::SlowTime(slow)) = self.deed(key) {
                *slow = SlowTime { is_aiming, change: Some(is_aiming) };
            }
        }
    }

    pub(super) fn start_slow_time(&mut self, step: &Step<'_>) {
        use f4_ai::perks::Place;
        const SLOW_TIME: Place = Place(70);

        let mut for_player = self.rules.tuning.effects.limits.slow_time_for_player;
        if let Some(target) = step.target {
            let magic = self.effects.get(step.key).map(|active| active.magic);
            let question = PerkQuestion { place: SLOW_TIME, magic, other: None, damage: None };
            for_player = self.world.ask_perks(target, question, for_player);
        }
        self.world.slow_time(self.strength_of(step.key), for_player);
        self.world.sound_of_slow_time(true);
    }

    /// The effect lasts as long as the clock on the wall says, and not the slow one.
    pub(super) fn go_on_with_slow_time(&mut self, step: &Step<'_>, seconds: f32) {
        let speed = self.world.time_speed();
        let has_expired = self.effects.get(step.key).is_none_or(|active| self.has_expired(active, step.effect));
        let Some(active) = self.effects.get_mut(step.key) else { return };
        if !has_expired && speed > 0.0 {
            active.elapsed = active.elapsed - seconds + seconds / speed;
        }
        let change = match self.deed(step.key) {
            Some(Deed::SlowTime(slow)) => slow.change.take(),
            _ => None,
        };
        match change {
            Some(true) => {
                if let Some(active) = self.effects.get_mut(step.key) {
                    active.condition = Condition::Fails;
                }
            }
            Some(false) => {
                self.ask_conditions(step.key, 0.0, true);
                self.turn_by_conditions(step.key);
            }
            None => {}
        }
    }

    pub(super) fn finish_slow_time(&mut self) {
        self.world.slow_time(0.0, 1.0);
        self.world.sound_of_slow_time(false);
    }

    /// Whether the conditions of an effect cannot hold now, whatever they are.
    pub(in crate::magic) fn is_kept_from_working(&self, key: crate::magic::active::EffectKey) -> bool {
        use crate::magic::active::Work;

        let work = self.effects.get(key).map(|active| &active.work);
        matches!(work, Some(Work::Deed(Deed::SlowTime(SlowTime { is_aiming: true, .. }))))
    }
}
