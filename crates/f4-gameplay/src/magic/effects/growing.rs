//! Effects that get stronger while they last, up to a limit. Most are wards.

use f4_ai::values::{Known, Layer};
use f4_forms::{
    Link,
    actor_value::{ActorValue, ActorValueKind},
};
use f4_world::ActorKey;

use super::Step;
use crate::magic::active::{Affected, EffectKey, ValueKind, ValueWork, World};

/// How an effect that grows is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Growth {
    /// How much it has changed its value so far.
    pub gathered: f32,
    /// How high it can raise the value.
    pub most: f32,
    /// How long it does not grow from now on, in seconds.
    pub rest: f32,
}

/// Whether an effect is a ward, and not something else that grows.
fn is_ward(work: &ValueWork) -> bool {
    work.value == Some(Known::WardPower.link())
}

impl<W: World> Affected<'_, W> {
    /// How fast an effect grows that somebody casts. Skilled people have better wards.
    pub(in crate::magic) fn set_growth(&mut self, key: EffectKey) {
        let Some(step) = self.step_of(key) else { return };
        let Some(value) = self.value_of(key) else { return };
        let ValueKind::Grows(Growth { most, .. }) = value.kind else { return };
        let growth = &self.rules.tuning.effects.growth;
        let rate = if is_ward(&value) {
            let skill = step.effect.skill.filter(|skill| skill.data.kind == ActorValueKind::Skill);
            let skill =
                step.caster.zip(skill).map_or(0.0, |(caster, skill)| self.world.value(caster, Link::new(skill.id)));
            growth.ward_rate(most, skill)
        } else {
            growth.rate
        };
        if let Some(active) = self.effects.get_mut(key) {
            active.magnitude = rate;
        }
    }

    /// Something hit the ward of somebody, which does not grow for a moment now.
    pub fn hold_wards(&mut self) {
        let rest = self.rules.tuning.effects.limits.ward_rest;
        for key in self.effects.keys() {
            self.change_work(key, |work| {
                if let (true, ValueKind::Grows(growth)) = (is_ward(work), &mut work.kind) {
                    growth.rest = rest;
                }
            });
        }
    }

    /// The highest limit of all wards that somebody has, or -1. That of `without` does not count.
    fn highest_ward(&self, without: Option<EffectKey>) -> f32 {
        let wards = self.effects.iter().filter(|(key, _)| Some(*key) != without).filter_map(|(_, active)| {
            let work = active.work.values()?;
            let ValueKind::Grows(growth) = work.kind else { return None };
            is_ward(work).then_some(growth.most)
        });
        wards.fold(-1.0, |highest, most| if most > highest { most } else { highest })
    }

    pub(super) fn start_growing(&mut self, step: &Step<'_>) {
        let is_ward = self.value_of(step.key).is_some_and(|work| is_ward(&work));
        if let (true, Some(target)) = (is_ward, step.target) {
            let highest = self.highest_ward(None);
            self.world.set_ward_limit(target, highest);
        }
    }

    /// The value rises as far as it can.
    pub(in crate::magic) fn grow(&mut self, key: EffectKey, target: Option<ActorKey>, seconds: f32) -> Option<f32> {
        let work = self.value_of(key)?;
        let ValueKind::Grows(growth) = work.kind else { return None };
        let value = work.value?;
        if growth.rest > 0.0 {
            self.change_growth(key, |growth| growth.rest -= seconds);
            return None;
        }
        let target = target?;
        let amount = self.strength_of(key) * seconds;
        let limit = Some(self.world.ward_limit(target))
            .filter(|&limit| value == Known::WardPower.link() && limit > 0.0)
            .unwrap_or(growth.most);
        let now = self.world.value(target, value);
        let amount = if now + amount > limit { limit - now } else { amount };
        self.change_growth(key, |growth| growth.gathered = amount + growth.gathered);
        Some(amount)
    }

    fn change_growth(&mut self, key: EffectKey, change: impl FnOnce(&mut Growth)) {
        self.change_work(key, |work| {
            if let ValueKind::Grows(growth) = &mut work.kind {
                change(growth);
            }
        });
    }

    /// The last effect of its kind leaves a value without anything beyond its usual height.
    pub(super) fn finish_growing(&mut self, step: &Step<'_>) {
        let (Some(target), Some(value)) = (step.target, self.value_of(step.key).and_then(|work| work.value)) else {
            return;
        };
        if !self.grows_otherwise(step.key, value) {
            let above = self.world.damage(target, value);
            if above > 0.0 {
                self.world.change_value(target, Layer::Damage, value, -(above + 1.0), None);
            }
        }
        if value == Known::WardPower.link() {
            let highest = self.highest_ward(Some(step.key));
            self.world.set_ward_limit(target, highest);
        }
    }

    /// Whether another effect lets this value grow.
    fn grows_otherwise(&self, key: EffectKey, value: Link<ActorValue>) -> bool {
        self.effects.iter().filter(|(other, _)| *other != key).any(|(_, active)| {
            active
                .work
                .values()
                .is_some_and(|work| matches!(work.kind, ValueKind::Grows(_)) && work.value == Some(value))
        })
    }
}
