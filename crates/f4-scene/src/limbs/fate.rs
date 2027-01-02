//! Which limbs a deadly hit breaks.
//!
//! Before this is asked, it has to be known that the actor can lose limbs: gore is not turned off
//! (`bDisableAllGore`), the actor is neither essential nor protected, and the player is dead.

use f4_core::{
    formulas::hits::{Dismemberment, LimbFate},
    random::Random,
    settings,
};
use f4_forms::body::BodyPart;

use super::{Ability, Limb, limb_of};

settings! {
    /// The chances for limbs if somebody has the perk Bloody Mess, in percent.
    pub struct BloodyMess {
        /// For the trunk to burst, if it was hit and is crippled.
        torso_bursts: i32 = Game("iMessTorsoExplodeChance", 50),
        /// For a crippled limb to burst that was hit.
        hit_limb_bursts: i32 = Game("iMessTargetedLimbExplodeBonus", 50),
        /// For a crippled limb to burst that was not hit.
        crippled_limb_bursts: i32 = Game("iMessCrippledLimbExplodeBonus", 50),
        /// For any other limb to burst.
        sound_limb_bursts: i32 = Game("iMessIntactLimbExplodeBonus", 50),
        /// For a limb to come off that did not burst.
        comes_off: i32 = Game("iMessIntactLimbDismemberChance", 75),
    }
}

/// The settings for what deadly hits do to limbs.
#[derive(Clone, Copy, Debug, Default)]
pub struct Odds {
    /// For everybody.
    pub usual: Dismemberment,
    /// For those with the perk.
    pub bloody_mess: BloodyMess,
}

/// A deadly hit.
#[derive(Clone, Copy, Debug)]
pub struct Hit<'a> {
    /// The limb that was hit, if it was one.
    pub limb: Option<Limb>,
    /// What the weapon does to the limb that it hits, whatever the dice say.
    pub weapon_insists: Option<LimbFate>,
    /// Whether the aggressor has the perk Bloody Mess, or a script wants a mess.
    pub is_bloody_mess: bool,
    /// Whether the hit is that of an explosion.
    pub is_explosion: bool,
    /// The limbs that an explosion reaches, if the source of the hit is one.
    pub reached: Option<&'a [Limb]>,
    /// Whether a script wants the limb to come off.
    pub must_sever: bool,
    /// Whether a script wants the limb to burst.
    pub must_burst: bool,
}

/// An actor who is hit.
pub trait Victim {
    /// The parts of the body, sorted by their kind.
    fn parts(&self) -> &[BodyPart];

    /// Whether the condition of a part is used up. Parts without a condition are not crippled.
    fn is_crippled(&self, part: &BodyPart) -> bool;

    /// Whether the model shows a limb as lost already ([`LostLimbs::is_shown`](super::lost::LostLimbs::is_shown)).
    fn is_lost(&self, limb: Limb) -> bool;

    /// Whether a limb is about to come off.
    fn is_coming_off(&self, limb: Limb) -> bool;

    /// Whether armor breaks before the limbs do ([`has_breakable_armor`](super::has_breakable_armor)). Then only limbs
    /// that come off as they are in the mesh break.
    fn has_breakable_armor(&self) -> bool;
}

/// How a limb breaks. If both are true, it bursts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Breaking {
    /// Whether it comes off.
    pub severs: bool,
    /// Whether it bursts.
    pub bursts: bool,
}

/// A limb that breaks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Broken<'a> {
    /// The part of the body.
    pub part: &'a BodyPart,
    /// How it breaks.
    pub how: Breaking,
    /// Whether the trunk is gone, so that no end is left where the limb was.
    pub without_body: bool,
}

impl Odds {
    /// The limbs that a hit breaks, in the order in which they do.
    ///
    /// An explosion that bursts the trunk tears off all other limbs. If the trunk bursts that way, perks of the
    /// aggressor can cast a spell on the victim (entry point 136), which is left to who calls this.
    pub fn broken_limbs<'a>(&self, victim: &'a impl Victim, hit: &Hit<'_>, random: &mut Random) -> Vec<Broken<'a>> {
        let find = |limb| victim.parts().iter().find(|part| limb_of(part) == limb);

        if hit.is_explosion && hit.is_bloody_mess && hit.limb == Some(Limb::TORSO) && !victim.is_lost(Limb::TORSO) {
            return find(Limb::TORSO).map_or_else(Vec::new, |torso| self.burst_body(victim, torso, hit, random));
        }
        let mut roll = |part, wanted| self.breaking(victim, part, hit, wanted, random);
        let broken =
            |part, how: Breaking| (how != Breaking::default()).then_some(Broken { part, how, without_body: false });
        if let Some(reached) = hit.reached {
            let parts = reached.iter().filter_map(|&limb| find(limb));
            let parts = parts.filter(|part| limb_of(part) != Limb::TORSO && can_break(victim, part));
            return parts
                .filter(|part| !victim.is_coming_off(limb_of(part)))
                .filter_map(|part| {
                    broken(part, roll(part, Breaking { severs: hit.is_explosion, bursts: hit.must_burst }))
                })
                .collect();
        }
        let Some(part) = hit.limb.and_then(find) else { return Vec::new() };
        let how = roll(part, Breaking { severs: hit.must_sever, bursts: hit.must_burst });
        // The trunk is harder to break. For other limbs, the original does not ask whether armor is in the way.
        let breaks = limb_of(part) != Limb::TORSO
            || how.bursts && Ability::AlwaysBurst.is_of(part)
            || how.severs && can_break(victim, part);
        broken(part, how).filter(|_| breaks && !victim.is_coming_off(limb_of(part))).into_iter().collect()
    }

    /// What breaks if an explosion may burst the trunk.
    fn burst_body<'a>(
        &self,
        victim: &'a impl Victim,
        torso: &'a BodyPart,
        hit: &Hit<'_>,
        random: &mut Random,
    ) -> Vec<Broken<'a>> {
        let is_coming_off = victim.is_coming_off(Limb::TORSO);
        let mut how = Breaking { severs: false, bursts: hit.must_burst };
        if !is_coming_off {
            how = self.breaking(victim, torso, hit, how, random);
        }
        if !how.bursts {
            return Vec::new();
        }
        let others = victim.parts().iter().filter(|part| limb_of(part) != Limb::TORSO);
        let others = others.filter(|part| part.numbers.actor_value.is_some());
        let others = others.filter(|part| can_break(victim, part) && !victim.is_coming_off(limb_of(part)));
        let wanted = Breaking { severs: true, bursts: false };
        let others = others.map(|part| (part, self.breaking(victim, part, hit, wanted, random)));
        let mut broken: Vec<_> = others.filter(|&(_, how)| how != Breaking::default()).collect();
        if can_break(victim, torso) && !is_coming_off {
            broken.push((torso, how));
        }
        broken.into_iter().map(|(part, how)| Broken { part, how, without_body: true }).collect()
    }

    /// Rolls the dice for one part. What is `wanted` happens in any case, if it can.
    pub fn breaking(
        &self,
        victim: &impl Victim,
        part: &BodyPart,
        hit: &Hit<'_>,
        wanted: Breaking,
        random: &mut Random,
    ) -> Breaking {
        let limb = limb_of(part);
        let [can_sever, can_burst] = [Ability::Sever, Ability::Burst].map(|ability| ability.is_of(part));
        let [sever_chance, burst_chance] = [part.numbers.nonlethal_tear_chance, part.numbers.explosion_chance];
        let always_bursts = Ability::AlwaysBurst.is_of(part) && burst_chance >= 100;
        let is_hit = hit.limb == Some(limb);
        let is_crippled = victim.is_crippled(part);
        let mut how = Breaking::default();

        if is_crippled {
            how.severs = can_sever && rolls_below(sever_chance.into(), random);
            how.bursts = can_burst && !always_bursts && limb != Limb::TORSO && rolls_below(burst_chance.into(), random);
            if is_hit
                && how != Breaking::default()
                && let Some(fate) = hit.weapon_insists
            {
                how = Breaking { severs: fate == LimbFate::Severed, bursts: fate == LimbFate::Exploded };
            }
        }
        if !how.bursts && !always_bursts && can_burst {
            let chance = if hit.is_bloody_mess {
                self.bloody_mess.burst_chance(limb, is_hit, is_crippled)
            } else {
                (limb != Limb::TORSO && is_crippled).then_some(self.usual.explode_chance)
            };
            how.bursts = chance.is_some_and(|chance| rolls_below(chance, random));
        }
        if how == Breaking::default() && !always_bursts && can_sever {
            let chance = if hit.is_bloody_mess { self.bloody_mess.comes_off } else { self.usual.sever_chance };
            how.severs = rolls_below(chance, random);
        }

        let is_there = !victim.is_lost(limb);
        Breaking {
            severs: (wanted.severs || how.severs) && is_there && can_sever,
            bursts: (wanted.bursts || how.bursts || always_bursts) && is_there && can_burst,
        }
    }
}

impl BloodyMess {
    /// The chance for a limb to burst. The trunk has none if it is not hit or not crippled.
    fn burst_chance(&self, limb: Limb, is_hit: bool, is_crippled: bool) -> Option<i32> {
        if limb == Limb::TORSO {
            return (is_hit && is_crippled).then_some(self.torso_bursts);
        }
        Some(match (is_crippled, is_hit) {
            (true, true) => self.hit_limb_bursts,
            (true, false) => self.crippled_limb_bursts,
            (false, _) => self.sound_limb_bursts,
        })
    }
}

/// Whether no armor is in the way of a part. It only matters for parts that are cut.
fn can_break(victim: &impl Victim, part: &BodyPart) -> bool {
    !victim.has_breakable_armor() || Ability::ComeOffWhole.is_of(part)
}

/// Whether something with this chance in percent happens. A chance below 0 counts as a very large one.
fn rolls_below(chance: i32, random: &mut Random) -> bool {
    random.below(100) < chance.cast_unsigned()
}

#[cfg(test)]
mod tests {
    use f4_core::{
        formulas::hits::{Dismemberment, LimbFate},
        random::Random,
    };
    use f4_forms::body::BodyPart;

    use super::{BloodyMess, Breaking, Hit, Odds, Victim};
    use crate::limbs::{Ability, Limb, tests::part};

    struct Body(Vec<BodyPart>);

    impl Victim for Body {
        fn parts(&self) -> &[BodyPart] {
            &self.0
        }

        fn is_crippled(&self, _: &BodyPart) -> bool {
            false
        }

        fn is_lost(&self, limb: Limb) -> bool {
            limb == Limb(8)
        }

        fn is_coming_off(&self, limb: Limb) -> bool {
            limb == Limb(9)
        }

        fn has_breakable_armor(&self) -> bool {
            false
        }
    }

    const HIT: Hit<'_> = Hit {
        limb: Some(Limb(6)),
        weapon_insists: None,
        is_bloody_mess: false,
        is_explosion: false,
        reached: None,
        must_sever: false,
        must_burst: false,
    };

    fn broken(hit: Hit<'_>, chance: i32) -> Vec<(u8, LimbFate)> {
        let usual = Dismemberment { explode_chance: 0, sever_chance: chance };
        let bloody_mess = BloodyMess { sound_limb_bursts: chance, comes_off: 0, ..BloodyMess::default() };
        let parts = [0, 1, 6, 8, 9].map(|kind| part(kind, &[Ability::Sever, Ability::Burst])).to_vec();
        let fate = |Breaking { bursts, .. }| if bursts { LimbFate::Exploded } else { LimbFate::Severed };
        let body = Body(parts);
        let broken = Odds { usual, bloody_mess }.broken_limbs(&body, &hit, &mut Random::new(1));
        broken.iter().map(|broken| (broken.part.numbers.kind, fate(broken.how))).collect()
    }

    #[test]
    fn hits_break_what_they_hit() {
        assert_eq!(broken(HIT, 100), [(6, LimbFate::Severed)]);
        assert_eq!(broken(HIT, 0), []);
        assert_eq!(broken(Hit { is_bloody_mess: true, ..HIT }, 100), [(6, LimbFate::Exploded)]);
        assert_eq!(broken(Hit { must_burst: true, ..HIT }, 0), [(6, LimbFate::Exploded)]);
        // One is off, the other about to be, and the last is not there.
        for limb in [8, 9, 10] {
            assert_eq!(broken(Hit { limb: Some(Limb(limb)), ..HIT }, 100), []);
        }
        assert_eq!(broken(Hit { limb: None, ..HIT }, 100), []);
    }

    #[test]
    fn explosions_break_what_they_reach() {
        let reached = [0, 1, 8, 6].map(Limb);
        let hit = Hit { is_explosion: true, reached: Some(&reached), ..HIT };
        assert_eq!(broken(hit, 0), [(1, LimbFate::Severed), (6, LimbFate::Severed)]);
    }
}
