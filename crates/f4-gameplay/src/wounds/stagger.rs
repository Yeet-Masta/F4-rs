//! Staggering, recoiling and blocking.

use f4_ai::life::{LifeState, Recoil};
use f4_forms::body::BodyParts;

use super::{Animation, Deed, Hurt, Others, Vats};

/// Why somebody staggers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stumble {
    /// From a blow.
    Blow,
    /// Over their own feet. The direction in which they walk counts, and it needs no strength.
    Feet,
}

/// What a hit says about where it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HitPart(
    /// The [kind](f4_forms::body::BodyPartNumbers::kind) of the part.
    pub u8,
);

impl HitPart {
    /// How far from the place of a hit its part may be, in game units.
    pub const REACH: f32 = 20.0;

    /// The part that reacts to a hit: the one that the hit names, or else that at the nearest bone within
    /// [`REACH`](Self::REACH). Nothing if the body does not have such a part.
    pub fn of(parts: &BodyParts, named: Option<u8>, nearest: impl FnOnce() -> Option<u8>) -> Option<Self> {
        let part = |kind| parts.part(kind).map(|part| Self(part.numbers.kind));
        named.and_then(part).or_else(|| nearest().and_then(part))
    }
}

impl<O: Others> Hurt<'_, O> {
    /// Lets them stagger with a strength from 0 to 4. `hit` is where they were hit, if the setting `bUseHitLocationAnim`
    /// lets it count.
    pub fn stagger(&mut self, strength: u8, why: Stumble, hit: Option<HitPart>) {
        let Self { body, .. } = *self;
        let is_held = self.posture.is_staggered || body.life == LifeState::Restrained || self.is_limp();
        if !body.has_model || !body.thinks || is_held {
            return;
        }
        let keeps_direction = why == Stumble::Feet && !body.is_moved_by_animation;
        if strength == 0 && !keeps_direction || body.is_player && body.vats == Vats::Choosing {
            return;
        }

        let strength = f32::from(strength);
        if let Some(close) = &mut self.wounds.close {
            close.stagger_strength = strength;
        }
        self.others.act(Deed::SetStaggerStrength(strength));
        // The graph gets to know more only if it can stagger at all. Then it begins anew.
        if !self.others.animate(Animation::Stagger(why)) {
            return;
        }
        if keeps_direction {
            self.others.act(Deed::KeepStumbleDirection);
        }
        self.show_hit_part(hit);
        if self.others.animate(Animation::Stagger(why)) {
            self.posture.is_staggered = true;
            if let Some(near) = &mut self.wounds.near {
                near.stagger_seconds = self.rules.timers.stagger_seconds;
            }
        }
    }

    /// Tells the behavior graph where somebody was hit.
    pub fn show_hit_part(&mut self, hit: Option<HitPart>) {
        if let Some(HitPart(kind)) = hit
            && self.body.has_model
            && self.body.is_in_physics
        {
            self.others.act(Deed::SetHitPart(kind));
        }
    }

    /// Lets them recoil, as the other one held off the blow.
    pub fn recoil(&mut self, is_large: bool) {
        if self.others.animate(Animation::Recoil { is_large }) {
            self.posture.recoil = if is_large { Recoil::Large } else { Recoil::Small };
        }
    }

    /// Shows that they hold off a blow.
    pub fn block(&mut self) {
        // Nothing depends on whether the animation begins.
        let _ = self.others.animate(Animation::Block);
    }
}
