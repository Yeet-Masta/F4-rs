//! Light that somebody carries.
//!
//! If there are several, only the strongest shines.

use f4_forms::magic::{Archetype, Delivery};

use super::{Deed, Step};
use crate::magic::active::{Affected, EffectKey, Hit, Marks, World};

impl<W: World> Affected<'_, W> {
    /// Whether light works on the owner of these effects. Who lights somebody else takes the light away from whom they
    /// lit before.
    pub(super) fn accepts_light(&mut self, is_on_caster: bool, hit: &Hit) -> bool {
        let Some(target) = self.world.actor(self.whose) else { return false };
        if !is_on_caster {
            let before = self.world.light_target();
            match before {
                Some(before) if before == target => self.dispel_archetype(Archetype::Light, hit.caster),
                Some(before) => self.world.end_effects_of(before, Archetype::Light, hit.caster),
                None => {}
            }
            if before != Some(target) {
                self.world.set_light_target(Some(target));
            }
        }
        true
    }

    pub(super) fn go_on_shining(&mut self, step: &Step<'_>) {
        if !matches!(self.deed(step.key), Some(Deed::Light(true))) && step.target.is_some() {
            self.choose_light();
        }
    }

    pub(super) fn finish_shining(&mut self, step: &Step<'_>) {
        self.darken(step.key);
        if step.target.is_some() {
            self.choose_light();
        }
        if step.item.delivery() != Some(Delivery::Caster) {
            self.world.set_light_target(None);
        }
    }

    /// Lets the strongest light shine and no other.
    fn choose_light(&mut self) {
        let mut strongest: Option<(EffectKey, f32)> = None;
        for key in self.effects.keys() {
            let is_meant = matches!(self.deed(key), Some(Deed::Light(_))) && !self.has(key, Marks::DISPELLED);
            if !is_meant {
                continue;
            }
            let strength = self.strength_of(key);
            match strongest {
                Some((_, highest)) if highest >= strength => self.darken(key),
                before => {
                    if let Some((before, _)) = before {
                        self.darken(before);
                    }
                    strongest = Some((key, strength));
                }
            }
        }
        if let Some((key, _)) = strongest {
            self.lighten(key);
        }
    }

    fn lighten(&mut self, key: EffectKey) {
        let Some(step) = self.step_of(key) else { return };
        let (Some(Deed::Light(false)), Some(target)) = (self.deed(key), step.target) else { return };
        let most = self.rules.tuning.effects.limits.lights;
        if self.world.is_lit_by_magic(target) || self.world.count_magic_lights() > most {
            return;
        }
        let light = step.effect.base.data.associated.filter(|light| self.rules.forms.lights.get(light.id).is_some());
        let shines = light.is_some_and(|light| self.world.light_up(target, light));
        if let Some(Deed::Light(is_lit)) = self.deed(key) {
            *is_lit = shines;
        }
    }

    fn darken(&mut self, key: EffectKey) {
        let target = self.effects.get(key).and_then(|active| self.world.actor(active.target));
        if let Some(Deed::Light(shines @ true)) = self.deed(key) {
            *shines = false;
            if let Some(target) = target {
                self.world.put_out(target);
            }
        }
    }
}
