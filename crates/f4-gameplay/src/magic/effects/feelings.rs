//! Magic that changes how brave or aggressive somebody is.
//!
//! It sets the value to what it has to be, however high it was.

use f4_forms::{Link, actor_value::ActorValue, magic::Archetype};
use f4_world::ActorKey;

use super::Step;
use crate::magic::active::{Affected, EffectKey, World};

/// How high a feeling has to be: how aggressive, or how brave.
fn goal(archetype: Archetype) -> f32 {
    match archetype {
        Archetype::Calm => -1.0,
        Archetype::Frenzy => 3.0,
        Archetype::Rally => 4.0,
        _ => 0.0,
    }
}

impl<W: World> Affected<'_, W> {
    pub(super) fn start_feeling(&mut self, step: &Step<'_>, value: Option<Link<ActorValue>>) {
        if let Some(target) = step.target {
            match step.archetype {
                Archetype::Calm => self.calm_down(target),
                Archetype::Frenzy if self.world.is_fighting(target) => self.world.stop_fighting(target),
                Archetype::Banish if self.world.send_back(target) => {
                    self.set_magnitude(step.key, 0.0);
                    return;
                }
                _ => {}
            }
        }
        let (Some(target), Some(value)) = (step.target, value) else { return };
        let change = goal(step.archetype) - self.world.value(target, value);
        if self.changes_at_once(step.key) {
            self.set_magnitude(step.key, change);
            self.start_values(step.key);
        } else if !self.is_whole_number(value) {
            let duration = self.effects.get(step.key).map_or(0.0, |active| active.duration);
            self.set_magnitude(step.key, change / duration);
        }
    }

    fn set_magnitude(&mut self, key: EffectKey, magnitude: f32) {
        if let Some(active) = self.effects.get_mut(key) {
            active.magnitude = magnitude;
        }
    }

    /// Whether a value has no steps between whole numbers.
    fn is_whole_number(&self, value: Link<ActorValue>) -> bool {
        const WHOLE: u32 = 1 << 2;
        self.rules.forms.get(value).is_some_and(|value| value.data.flags & WHOLE != 0)
    }

    fn calm_down(&mut self, who: ActorKey) {
        if self.world.is_fighting(who) {
            self.world.stop_fighting(who);
            self.world.make_peace_with(who);
        } else if self.world.thinks(who) && self.world.is_fleeing(who) {
            self.world.stop_fleeing(who);
        }
    }

    /// Nobody holds it against somebody what they did in their frenzy.
    pub(super) fn finish_frenzy(&mut self, step: &Step<'_>) {
        if let Some(target) = step.target.filter(|&target| self.world.is_fighting(target)) {
            self.world.stop_fighting(target);
            self.world.make_peace_with(target);
            self.world.forget_fear_of(target);
        }
    }
}
