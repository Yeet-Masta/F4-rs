//! What magic is worth in a fight, and how somebody would use it.

use f4_forms::{
    Any, Link,
    actor_value::ActorValue,
    magic::{Archetype, Delivery, MagicEffect},
};
use f4_world::ActorKey;

use super::{KnownEffect, KnownMagic, LeastTimes, Mage, Rules, Source, view::value_of};
use crate::{
    combat::weapons::{
        Appraisal, Object, Purse,
        magic::{Caster, Magic},
        rating::SpellReach,
    },
    values::Known,
};

/// What makes an effect strong, when it is compared with others.
#[derive(Clone, Copy)]
enum Strength {
    Magnitude,
    /// What it costs, as its magnitude says nothing.
    Cost,
}

/// How good an effect of a certain strength is.
#[derive(Clone, Copy)]
enum Worth {
    /// As good as it is strong, less what the target resists.
    Strong,
    /// The same, if the target has enough of what it takes away and needs that to strike.
    Draining,
    /// Its record says it.
    AsWritten,
}

/// How fights use one kind of effect.
struct Usage {
    is_for_oneself: bool,
    is_hostile: bool,
    archetype: Archetype,
    /// The actor value that it has to change. Nothing stands for effects that change none.
    value: Option<Known>,
    /// How good it is compared with others.
    factor: f32,
    /// For how long somebody has to be able to pay for it.
    least_time: fn(&LeastTimes) -> f32,
    /// How somebody uses it. Nothing if it only makes other effects better.
    caster: Option<Caster>,
    strength: Strength,
    worth: Worth,
}

/// The kinds of effects that fights know.
#[rustfmt::skip]
const USAGES: [Usage; 27] = {
    use Archetype as A;
    use Strength::{Cost, Magnitude};
    use Worth::{AsWritten, Draining, Strong};

    /// Works on others, who take it as an attack.
    const ATTACK: (bool, bool) = (false, true);
    /// Works on whoever casts it, and is an attack all the same.
    const AROUND: (bool, bool) = (true, true);
    /// Works on others, who do not mind.
    const PEACEFUL: (bool, bool) = (false, false);
    /// Helps whoever casts it.
    const HELP: (bool, bool) = (true, false);

    #[expect(clippy::too_many_arguments, reason = "these are the columns of a table")]
    const fn row(
        (is_for_oneself, is_hostile): (bool, bool),
        archetype: Archetype,
        value: Option<Known>,
        factor: f32,
        least_time: fn(&LeastTimes) -> f32,
        caster: Option<Caster>,
        strength: Strength,
        worth: Worth,
    ) -> Usage {
        Usage { is_for_oneself, is_hostile, archetype, value, factor, least_time, caster, strength, worth }
    }

    [
        row(ATTACK, A::ValueModifier, Some(Known::Health), 1.0, |it| it.offensive, Some(Caster::Offensive), Magnitude, Strong),
        row(ATTACK, A::ValueModifier, Some(Known::ActionPoints), 0.5, |it| it.offensive, None, Magnitude, Draining),
        row(ATTACK, A::ValueModifier, Some(Known::Stamina), 0.33, |it| it.offensive, None, Magnitude, Draining),
        row(ATTACK, A::Stagger, None, 10.0, |it| it.others, Some(Caster::Stagger), Magnitude, Strong),
        row(AROUND, A::Stagger, None, 10.0, |it| it.others, Some(Caster::Stagger), Magnitude, Strong),
        row(ATTACK, A::Disarm, None, 10.0, |it| it.others, Some(Caster::Disarm), Magnitude, Strong),
        row(ATTACK, A::CommandSummoned, None, 10.0, |it| it.target_effect, Some(Caster::TargetEffect), Magnitude, Strong),
        row(ATTACK, A::Banish, Some(Known::Confidence), 5.0, |it| it.target_effect, Some(Caster::TargetEffect), Magnitude, Strong),
        row(ATTACK, A::TurnUndead, Some(Known::Confidence), 3.0, |it| it.target_effect, Some(Caster::TargetEffect), Magnitude, Strong),
        row(ATTACK, A::Paralyze, Some(Known::Paralysis), 20.0, |it| it.paralyze, Some(Caster::Paralyze), Cost, Strong),
        row(ATTACK, A::Script, None, 1.0, |it| it.others, Some(Caster::Script), Cost, AsWritten),
        row(HELP, A::ValueModifier, Some(Known::Health), 1.0, |it| it.others, Some(Caster::Restore), Magnitude, Strong),
        row(HELP, A::ValueModifier, Some(Known::ActionPoints), 0.33, |it| it.others, Some(Caster::Restore), Magnitude, Strong),
        row(HELP, A::ValueModifier, Some(Known::Stamina), 0.1, |it| it.others, None, Magnitude, Strong),
        row(HELP, A::ValueModifier, Some(Known::WardPower), 1.0, |it| it.ward, Some(Caster::Ward), Magnitude, Strong),
        row(HELP, A::Stimpak, Some(Known::Health), 1.0, |it| it.others, Some(Caster::Restore), Magnitude, Strong),
        row(HELP, A::SummonCreature, None, 1.0, |it| it.summon, Some(Caster::Summon), Cost, Strong),
        row(PEACEFUL, A::SummonCreature, None, 1.0, |it| it.summon, Some(Caster::Summon), Cost, Strong),
        row(HELP, A::Cloak, None, 1.0, |it| it.cloak, Some(Caster::Cloak), Magnitude, Strong),
        row(HELP, A::Light, None, 1.0, |it| it.light, Some(Caster::Light), Magnitude, Strong),
        row(HELP, A::Invisibility, Some(Known::Invisibility), 1.0, |it| it.invisibility, Some(Caster::Invisibility), Cost, Strong),
        row(HELP, A::Chameleon, Some(Known::Invisibility), 1.0, |it| it.chameleon, Some(Caster::Chameleon), Magnitude, Strong),
        row(HELP, A::BoundWeapon, None, 1.0, |it| it.others, Some(Caster::BoundItem), Cost, Strong),
        row(HELP, A::ValueModifier, Some(Known::DamageResistance), 1.0, |it| it.armor, Some(Caster::Armor), Magnitude, Strong),
        row(PEACEFUL, A::Reanimate, None, 10.0, |it| it.reanimate, Some(Caster::Reanimate), Magnitude, Strong),
        row(HELP, A::PermanentReanimate, None, 10.0, |it| it.reanimate, Some(Caster::Reanimate), Magnitude, Strong),
        row(HELP, A::Script, None, 1.0, |it| it.others, Some(Caster::Script), Cost, AsWritten),
    ]
};

impl Usage {
    /// How an effect of some magic is used that changes `value`.
    fn of(magic: &KnownMagic<'_>, effect: &KnownEffect<'_>, value: Option<Link<ActorValue>>) -> Option<&'static Self> {
        // All of these change a value in some way, and how does not matter.
        let archetype = match effect.base.archetype? {
            Archetype::DualValueModifier
            | Archetype::AccumulatingMagnitude
            | Archetype::Absorb
            | Archetype::PeakValueModifier => Archetype::ValueModifier,
            archetype => archetype,
        };
        USAGES.iter().find(|usage| {
            usage.is_for_oneself == magic.is_for_oneself()
                && usage.is_hostile == effect.is_hostile()
                && usage.archetype == archetype
                && usage.value.map(Known::link) == value
        })
    }
}

/// An effect, and how good it is.
struct Rated {
    place: usize,
    score: f32,
    caster: Caster,
    least_time: f32,
}

/// What some magic would do for somebody in a fight against `target`. Nothing if it is of no use.
pub fn appraise(object: Object, target: Option<ActorKey>, mage: &impl Mage, rules: &Rules) -> Option<Appraisal> {
    let magic = mage.magic(object)?;
    let mut best: Option<Rated> = None;
    let mut worth = 0.0;
    for (place, effect) in magic.effects.iter().enumerate() {
        let first = if effect.changes_value { effect.value } else { None };
        let second = effect.second_value.filter(|_| effect.changes_value);
        let uses = [
            Usage::of(&magic, effect, first).map(|usage| (usage, 1.0)),
            second.and_then(|value| {
                Usage::of(&magic, effect, Some(value)).map(|usage| (usage, effect.base.second_value_weight))
            }),
        ];
        for (usage, weight) in uses.into_iter().flatten() {
            let strength = match usage.strength {
                Strength::Magnitude => effect.magnitude,
                Strength::Cost => effect.cost,
            };
            let strength = weigh_time(&magic, effect, rules) * (strength * weight);
            let score = match usage.worth {
                Worth::Strong => unresisted(object, place, effect, strength, target, mage),
                Worth::Draining => drained(object, place, effect, strength, target, usage.value, mage),
                Worth::AsWritten => effect.base.ai_score,
            };
            let score = score * usage.factor;
            worth += score;
            if let Some(caster) = usage.caster
                && score > best.as_ref().map_or(-1.0, |best| best.score)
            {
                best = Some(Rated { place, score, caster, least_time: (usage.least_time)(&rules.least_times) });
            }
        }
    }
    let Rated { place, caster, least_time, .. } = best?;
    let effect = magic.effects.get(place)?;
    let duration = if magic.is_held() { 0.0 } else { effect.duration as f32 };
    let cost = price(object, least_time, mage);
    Some(Appraisal {
        caster,
        effect: u32::try_from(place).ok()?,
        duration,
        magnitude: effect.magnitude * if duration > 1.0 { duration } else { 1.0 },
        cost,
        is_affordable: is_affordable(object, cost, mage),
        worth,
        reach: match magic.delivery {
            Some(Delivery::Aimed) => SpellReach::Flies(magic.projectile),
            Some(Delivery::TargetActor | Delivery::TargetLocation) => SpellReach::Aimed,
            Some(Delivery::Caster | Delivery::Touched) | None => SpellReach::Own,
        },
    })
}

/// For how many seconds an effect counts. While it fades out, it counts for a part of them.
fn weigh_time(magic: &KnownMagic<'_>, effect: &KnownEffect<'_>, rules: &Rules) -> f32 {
    let seconds = if magic.is_held() {
        rules.casting.held_worth
    } else {
        let duration = effect.duration as f32;
        if duration > 1.0 { duration } else { 1.0 }
    };
    let base = effect.base;
    let fades = base.flags & (MagicEffect::HAS_NO_DURATION | MagicEffect::HAS_NO_MAGNITUDE) == 0;
    if fades && base.taper_seconds > 0.0 { seconds + base.taper_weight * base.taper_seconds * 0.5 } else { seconds }
}

/// What is left of a strength after the target resisted.
fn unresisted(
    object: Object,
    place: usize,
    effect: &KnownEffect<'_>,
    strength: f32,
    target: Option<ActorKey>,
    mage: &impl Mage,
) -> f32 {
    match target.filter(|_| effect.is_hostile() && effect.resistance.is_some()) {
        Some(target) => mage.part_let_through(target, object, place as u32) * strength,
        None => strength,
    }
}

/// How good it is to take action points or stamina away. That helps only against somebody who still has some of them
/// and strikes.
fn drained(
    object: Object,
    place: usize,
    effect: &KnownEffect<'_>,
    strength: f32,
    target: Option<ActorKey>,
    value: Option<Known>,
    mage: &impl Mage,
) -> f32 {
    /// Less than this part is as good as nothing.
    const LEAST_PART: f32 = 0.2;

    let score = unresisted(object, place, effect, strength, target, mage);
    if score <= 0.0 {
        return score;
    }
    let is_worth_it = target.is_some_and(|target| {
        value.is_none_or(|value| mage.part(target, value.link()) > LEAST_PART) && mage.fights_hand_to_hand(target)
    });
    if is_worth_it { score } else { 0.0 }
}

/// What one use of magic costs, or the least time for which somebody holds it.
fn price(object: Object, least_time: f32, mage: &impl Mage) -> f32 {
    if mage.purse(object, Source::Left).is_none() {
        return 0.0;
    }
    let cost = mage.cost(object);
    if mage.is_paid_while_held(object) { cost * least_time } else { cost }
}

/// Whether somebody could ever pay so much. The charge of a weapon can be filled up.
fn is_affordable(object: Object, cost: f32, mage: &impl Mage) -> bool {
    match mage.purse(object, Source::Left) {
        Some(purse @ Purse::Value(_)) if cost > 0.0 => mage.permanent_value(value_of(purse)) >= cost,
        Some(Purse::Value(_) | Purse::Charge(_)) | None => true,
    }
}

/// Whether somebody has the skills for all effects of a spell.
pub fn knows_enough(spell: Link<Any>, fighter: ActorKey, mage: &impl Mage) -> bool {
    mage.magic(Object::plain(spell)).is_none_or(|magic| {
        magic.effects.iter().all(|effect| {
            // The original takes it for a number with a sign.
            let least = effect.base.least_skill as i32 as f32;
            effect.base.skill.is_none_or(|skill| mage.value(fighter, skill) >= least)
        })
    })
}

/// Whether the effect that counts has no end, as when somebody rises from the dead for good.
pub fn lasts_for_good(object: Object, magic: &Magic, mage: &impl Mage) -> bool {
    let known = mage.magic(object);
    let effect = known.and_then(|known| known.effects.get(magic.effect? as usize).copied());
    effect.is_some_and(|effect| effect.base.archetype == Some(Archetype::PermanentReanimate))
}
