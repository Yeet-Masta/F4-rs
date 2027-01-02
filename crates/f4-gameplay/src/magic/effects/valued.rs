//! Effects that change an actor value, and what some of them do beside that.

use f4_ai::values::Known;
use f4_forms::{Link, actor_value::ActorValue, magic::Archetype};
use f4_world::ActorKey;

use super::Step;
use crate::magic::active::{ActiveEffect, Affected, Death, EffectKey, ValueWork, Work, World, steers_a_feeling};

/// How much of a value in percent there is, from 0 to 1.
fn part(percent: f32) -> f32 {
    let part = percent * 0.01;
    if part >= 0.0 { part.min(1.0) } else { 0.0 }
}

impl<W: World> Affected<'_, W> {
    /// How an effect changes a value, if it does.
    pub(super) fn value_of(&self, key: EffectKey) -> Option<ValueWork> {
        self.effects.get(key)?.work.values().cloned()
    }

    pub(in crate::magic) fn start_valued(&mut self, key: EffectKey) {
        let (Some(step), Some(work)) = (self.step_of(key), self.value_of(key)) else { return };
        match step.archetype {
            archetype if steers_a_feeling(archetype) => self.start_feeling(&step, work.value),
            Archetype::EnhanceWeapon => {
                if self.start_enchanting(key) {
                    self.start_values(key);
                }
            }
            Archetype::NightEye => {
                if let Some(active) = self.effects.get_mut(key) {
                    active.magnitude = 1.0;
                }
                self.start_values(key);
            }
            Archetype::Paralyze => {
                if let Some(target) = step.target.filter(|&target| !self.world.is_dead(target, Death::Real)) {
                    self.start_values(key);
                    self.world.paralyze(target);
                    self.world.stop_talking(target);
                }
            }
            _ => {
                self.start_values(key);
                match step.archetype {
                    Archetype::AccumulatingMagnitude => self.start_growing(&step),
                    Archetype::Invisibility | Archetype::Chameleon => {
                        if let Some(target) = step.target {
                            self.world.set_opacity(target, 1.0);
                            self.hide(target);
                        }
                    }
                    Archetype::Darkness => self.darken_body(&step, work.value),
                    _ => {}
                }
            }
        }
    }

    pub(in crate::magic) fn go_on_valued(&mut self, key: EffectKey, seconds: f32) {
        let Some(step) = self.step_of(key) else { return };
        if step.archetype == Archetype::Jetpack {
            self.go_on_with_jetpack(&step, seconds);
            return;
        }
        self.go_on_with_values(key, seconds);
        self.teach(key, seconds);
        if step.archetype == Archetype::Paralyze
            && step.target.is_some_and(|target| self.world.is_dead(target, Death::Real))
        {
            self.end(key, true);
        }
    }

    pub(in crate::magic) fn finish_valued(&mut self, key: EffectKey) {
        let Some(step) = self.step_of(key) else { return };
        match step.archetype {
            Archetype::Frenzy => self.finish_frenzy(&step),
            Archetype::EnhanceWeapon => self.finish_enchanting(&step),
            Archetype::Paralyze => {
                if let Some(target) = step.target {
                    self.world.release_body(target);
                }
            }
            _ => {}
        }
        self.finish_values(key);
        match step.archetype {
            Archetype::AccumulatingMagnitude => self.finish_growing(&step),
            Archetype::Invisibility | Archetype::Chameleon => {
                if let Some(target) = step.target {
                    self.show_again(target);
                }
            }
            Archetype::Darkness => {
                let value = self.value_of(key).and_then(|work| work.value);
                self.darken_body(&step, value);
            }
            Archetype::Jetpack => self.finish_jetpack(&step),
            _ => {}
        }
    }

    pub(super) fn finish_loading_valued(&mut self, key: EffectKey) {
        let Some(step) = self.step_of(key) else { return };
        match step.archetype {
            Archetype::EnhanceWeapon => {
                if self.effects.get(key).is_some_and(ActiveEffect::is_active) {
                    self.start_enchanting(key);
                }
            }
            Archetype::Invisibility | Archetype::Chameleon => {
                if let Some(target) = step.target {
                    self.world.set_opacity(target, 1.0);
                    let hidden = self.hidden_part(target);
                    let refraction = if hidden > 0.0 { self.refraction(1.0 - hidden) } else { 0.0 };
                    self.world.set_refraction(target, refraction);
                }
            }
            _ => {}
        }
    }

    /// How much of somebody is not seen, from 0 to 1.
    fn hidden_part(&mut self, who: ActorKey) -> f32 {
        part(self.world.value(who, Known::Invisibility.link()))
    }

    /// How much the air bends around somebody of whom one sees this part.
    fn refraction(&self, seen: f32) -> f32 {
        let limits = &self.rules.tuning.effects.limits;
        (limits.most_refraction - limits.least_refraction) * seen + limits.least_refraction
    }

    fn hide(&mut self, who: ActorKey) {
        let seen = 1.0 - self.hidden_part(who);
        let refraction = self.refraction(seen);
        self.world.set_refraction(who, refraction);
    }

    /// Something may still hide somebody after one effect ended.
    ///
    /// The original divides by 100 twice here, so the air always bends nearly as much as it can then.
    fn show_again(&mut self, who: ActorKey) {
        let hidden = self.hidden_part(who);
        if hidden > 0.0 {
            let refraction = self.refraction(1.0 - hidden * 0.01);
            self.world.set_refraction(who, refraction);
        } else {
            self.world.set_refraction(who, 0.0);
            self.world.end_refraction(who);
        }
    }

    fn darken_body(&mut self, step: &Step<'_>, value: Option<Link<ActorValue>>) {
        let (Some(target), Some(value)) = (step.target, value) else { return };
        let light = 1.0 - self.world.value(target, value) * 0.01;
        self.world.set_darkness(target, if light >= 0.0 { light.min(1.0) } else { 0.0 });
    }
}
