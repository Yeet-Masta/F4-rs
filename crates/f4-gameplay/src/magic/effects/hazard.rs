//! Hazards that magic puts onto the ground, such as fire.

use f4_forms::explosion::Hazard;
use f4_world::ReferenceKey;

use super::{Deed, Spill, Step};
use crate::magic::{
    EffectFlags,
    active::{Affected, EffectKey, Marks, World},
};

impl<W: World> Affected<'_, W> {
    pub(super) fn start_hazard(&mut self, step: &Step<'_>) {
        let Some(hazard) = step.effect.base.data.associated else {
            self.end(step.key, true);
            return;
        };
        let Some(record) = self.rules.forms.hazards.get(hazard.id) else { return };
        let mut spill = Spill {
            hazard,
            at: step.whom,
            place: self.world.place(step.whom),
            direction: None,
            owner: step.caster,
            magnitude: self.strength_of(step.key),
            duration: 0.0,
            radius: 0.0,
            lasts: false,
        };
        if record.data.flags & Hazard::DURATION_OF_SPELL != 0 {
            spill.duration = step.item.longest_duration() as f32;
        }
        if record.data.flags & Hazard::RADIUS_OF_SPELL != 0 {
            spill.radius = step.item.largest_area() as f32;
        }
        if self.has(step.key, Marks::BOTH_HANDS) {
            let scale = step.effect.base.data.dual_cast_scale;
            if step.effect.flags().contains(EffectFlags::DUAL_CASTING_CHANGES_DURATION) {
                spill.duration *= scale;
            }
            if step.effect.flags().contains(EffectFlags::DUAL_CASTING_CHANGES_MAGNITUDE) {
                spill.magnitude *= scale;
            }
        }
        let placed = self.world.place_hazard(&spill);
        if let Some(Deed::Hazard(hazard)) = self.deed(step.key) {
            *hazard = placed;
        }
    }

    /// The hazard ends with its effect, unless the effect had its whole time.
    pub(super) fn finish_hazard(&mut self, key: EffectKey) {
        let is_early = self.effects.get(key).is_some_and(|active| active.elapsed < active.duration);
        let placed: Option<ReferenceKey> = match self.deed(key) {
            Some(&mut Deed::Hazard(hazard)) => hazard,
            _ => None,
        };
        if let Some(hazard) = placed.filter(|_| is_early) {
            self.world.end_hazard(hazard);
        }
    }
}
