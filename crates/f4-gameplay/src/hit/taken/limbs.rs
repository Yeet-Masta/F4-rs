//! What a hit does to limbs: what they lose of their condition, and whether they break.

use f4_ai::values::Known;
use f4_forms::{Link, actor_value::ActorValue, body::BodyPart};

use super::{Cause, Deed, Encounter, Involved, Source, SourceKind, Stagger, places};
use crate::hit::Marks;

/// The trunk and the head, as [kinds](f4_forms::body::BodyPartNumbers::kind) of parts.
const TRUNK: u8 = 0;
const HEAD: u8 = 1;

/// What can happen to a part, as bits of its [flags](f4_forms::body::BodyPartNumbers::flags).
mod ability {
    pub const SEVER: u8 = 1;
    pub const BURST: u8 = 1 << 3;
    pub const SHOW_CRIPPLED: u8 = 1 << 5;
    pub const BURST_CHANCE_IS_AS_IS: u8 = 1 << 6;
}

/// What became of the limb that was hit, or of the last one that an explosion reached.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Harm<'a> {
    part: Option<&'a BodyPart>,
    /// The value that says how well it does.
    condition: Option<Link<ActorValue>>,
    /// Whether perks cut the head off.
    beheads: bool,
    /// Whether they stagger because a limb was crippled.
    staggers: bool,
}

/// What being crippled does to somebody who lives on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Setback {
    /// They fall, as it was a leg.
    Falls,
    /// They stagger.
    Staggers,
    /// Nothing, as they cannot walk anyway.
    Nothing,
}

impl<'a, W: Involved> Encounter<'a, '_, W> {
    /// Takes their condition from the limbs that were hit. Power armor keeps them from it.
    pub(super) fn harm_limbs(&mut self, dies: bool, dies_now: bool) -> Harm<'a> {
        let mut harm = Harm::default();
        if self.target.is_in_power_armor {
            return harm;
        }
        if let Some(Source { kind: SourceKind::Explosion { limbs, .. }, .. }) = self.source {
            self.harm_by_explosion(&mut harm, limbs, dies);
            return harm;
        }
        if dies_now && self.hit.limb == Some(HEAD) {
            harm.beheads = self.ask_aggressor(places::BEHEADS, 0.0) != 0.0;
        }
        harm.part = self.hit.limb.and_then(|limb| self.target.body?.part(limb));
        harm.condition = harm.part.and_then(|part| part.numbers.actor_value);
        if let Some(part) = harm.part.filter(|part| part.can_be_crippled(self.forms))
            && let Some(condition) = harm.condition
        {
            let damage = self.ask_target(places::INCOMING_LIMB_DAMAGE, self.hit.limb_damage);
            let damage = self.ask_aggressor(places::LIMB_DAMAGE, damage);
            if let Some(setback) = self.harm_limb(condition, damage, dies) {
                if setback == Setback::Falls {
                    self.world.act(Deed::LetLegsGiveWay);
                }
                harm.staggers = setback == Setback::Staggers;
                self.show_crippled(part);
            }
        }
        harm
    }

    /// An explosion takes as much from each limb as if it had all the damage, compared to the part of the health that
    /// the limb stands for.
    fn harm_by_explosion(&mut self, harm: &mut Harm<'a>, limbs: &[Option<u8>], dies: bool) {
        let damage = self.by_difficulty(self.hit.health);
        let Some(body) = self.target.body.filter(|_| damage > 0.0) else { return };
        let mut falls = false;
        for limb in limbs {
            harm.part = limb.and_then(|limb| body.part(limb));
            let Some(part) = harm.part else { continue };
            harm.condition = part.numbers.actor_value;
            let Some(condition) = harm.condition.filter(|_| part.can_be_crippled(self.forms)) else { continue };
            let health = self.world.full_health() * (f32::from(part.numbers.health) * 0.01);
            let percent = self.ask_target(places::INCOMING_LIMB_DAMAGE, damage / health * 100.0);
            let percent = self.ask_aggressor(places::LIMB_DAMAGE, percent);
            let percent = self.ask_aggressor(places::EXPLOSION_LIMB_DAMAGE, percent);
            if let Some(setback) = self.harm_limb(condition, percent, dies) {
                falls |= setback == Setback::Falls;
                harm.staggers |= setback == Setback::Staggers;
                self.show_crippled(part);
            }
        }
        if falls {
            self.world.act(Deed::LetLegsGiveWay);
        }
    }

    /// Takes so much from the condition of a limb. Nothing comes back if that does not cripple it, if they die, or if
    /// they do not feel crippled limbs.
    fn harm_limb(&mut self, condition: Link<ActorValue>, damage: f32, dies: bool) -> Option<Setback> {
        let before = self.world.value(condition);
        let lay = self.world.lies_crippled();
        let by = self.aggressor.map(|aggressor| aggressor.key);
        self.world.act(Deed::ChangeValue { value: condition, amount: -damage, by });
        let is_crippled = before > 0.0 && self.has_nothing_left(condition);
        if !is_crippled || dies || self.world.value(Known::IgnoreCrippledLimbs.link()) != 0.0 {
            return None;
        }
        Some(if !lay && self.world.lies_crippled() {
            Setback::Falls
        } else if self.world.can_move() {
            Setback::Staggers
        } else {
            Setback::Nothing
        })
    }

    /// Whether a limb with this condition is crippled. An undefined condition counts as none: a part that stands for no
    /// health at all gets one from an explosion.
    fn has_nothing_left(&self, condition: Link<ActorValue>) -> bool {
        let is_some_left = self.world.value(condition) > 0.0;
        !is_some_left
    }

    fn show_crippled(&mut self, part: &BodyPart) {
        if part.numbers.flags & ability::SHOW_CRIPPLED != 0 {
            self.world.act(Deed::CrippleLimb(part.numbers.kind));
        }
    }

    /// Lets limbs break: those of the dead, and of the living if nothing is left of their condition.
    pub(super) fn break_limbs(&mut self, harm: &Harm<'a>, dies: bool) {
        /// What weapons say about limbs that they never break.
        const BREAKS_NOTHING: u32 = 3;

        let never_breaks = self.hit.weapon.is_some_and(|weapon| weapon.stats.hit_behavior == BREAKS_NOTHING);
        let Some(cause) = self.cause(harm.beheads).filter(|_| !never_breaks && !self.target.protection.holds(true))
        else {
            return;
        };
        let can_break_alive =
            harm.condition.is_some() && harm.part.is_some_and(|part| part.numbers.nonlethal_tear_chance > 0);
        if !self.world.is_dead() && !can_break_alive {
            return;
        }
        let Some(condition) = harm.condition else {
            self.world.act(Deed::BreakLimbs(cause));
            return;
        };
        if let Some(part) = harm.part.filter(|_| dies) {
            let flags = part.numbers.flags;
            if flags & ability::SEVER != 0 && harm.beheads {
                self.break_limb(condition, HEAD, Marks::SEVERS, cause);
                return;
            }
            let bursts_in_any_case = part.numbers.kind == TRUNK && flags & ability::BURST_CHANCE_IS_AS_IS != 0;
            if flags & (ability::SEVER | ability::BURST) == 0 || bursts_in_any_case {
                const BURSTS_ALWAYS: u8 = ability::BURST | ability::BURST_CHANCE_IS_AS_IS;
                let trunk = self.target.body.and_then(|body| body.part(TRUNK));
                if trunk.is_some_and(|trunk| trunk.numbers.flags & BURSTS_ALWAYS == BURSTS_ALWAYS) {
                    self.break_limb(condition, TRUNK, Marks::BURSTS, cause);
                }
                return;
            }
        }
        if self.has_nothing_left(condition) && (dies || self.target.can_lose_limbs_alive) {
            self.world.act(Deed::BreakLimbs(cause));
        }
    }

    /// Breaks the trunk or the head in place of the limb that was hit, whose condition changes once more by what is
    /// left of it.
    fn break_limb(&mut self, condition: Link<ActorValue>, limb: u8, marks: Marks, cause: Cause) {
        let amount = self.world.value(condition);
        self.world.act(Deed::ChangeValue { value: condition, amount, by: None });
        self.world.act(Deed::BreakLimb { limb, marks, cause });
    }

    /// How they die. Nothing if neither a source nor a weapon is known.
    fn cause(&self, beheads: bool) -> Option<Cause> {
        let Some(source) = self.source else {
            return self.hit.weapon.map(|_| if beheads { Cause::Beheading } else { Cause::Blow });
        };
        if matches!(source.kind, SourceKind::Explosion { .. }) {
            return source.form.map(|_| Cause::Explosion);
        }
        Some(match &source.form?.0 {
            b"WEAP" if beheads => Cause::Beheading,
            b"WEAP" => Cause::Blow,
            b"ALCH" => Cause::Fire,
            b"EXPL" => Cause::Explosion,
            b"DEBR" => Cause::Energy,
            b"PROJ" => Cause::Shot,
            _ => Cause::Other,
        })
    }

    /// Lets them stagger from a limb that was crippled, if it is still there.
    pub(super) fn stagger_from_limb(&mut self, harm: &Harm<'a>) {
        const STRONGEST: u32 = 4;
        if let Some(condition) = harm.condition.filter(|_| harm.staggers)
            && !self.world.has_lost_limb(condition)
        {
            self.world.act(Deed::Stagger { strength: STRONGEST, why: Stagger::CrippledLimb });
        }
    }
}
