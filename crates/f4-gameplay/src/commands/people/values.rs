//! Commands for actor values, levels and classes.

use f4_ai::values::Layer;
use f4_forms::{Link, actor_value::ActorValue, person::Person};
use f4_world::{ActorKey, ReferenceKey};

use super::{
    Asked, DONE, Deed, Known, Outcome, Society,
    deeds::{ValueKind, ValueRule},
    do_all,
};

pub(super) fn carry_out(world: &mut impl Society, asked: Asked<'_>) -> Option<Outcome> {
    Some(match asked.name() {
        "SetValue" | "ModValue" | "ForceValue" | "DamageValue" | "RestoreValue" => change_value(world, asked),
        "AdvancePCSkill" => match asked.link(0).zip(Some(asked.number(1)).filter(|&by| by > 0.0)) {
            Some((skill, by)) => do_all(world, [Deed::UseSkill { skill, by }]),
            None => DONE,
        },
        "IncrementPCSkill" => do_all(world, [Deed::RaiseSkill(asked.link(0))]),
        "AdvancePCLevel" => advance_level(world),
        "UpdateLevel" => update_level(world),
        "SetLevel" => set_level(world, asked),
        "SetClass" => set_class(world, asked),
        "DuplicateNPCStats" => copy_class_and_level(world, asked),
        _ => return None,
    })
}

fn change_value(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some((of, value)) = asked.about.zip(asked.link::<ActorValue>(0)) else { return DONE };
    let amount = asked.number(1);
    let rule = world.rule(value)?;
    if asked.name() == "SetValue" {
        if !rule.allows(amount) {
            let name = world.name(value.id);
            world.print(format!("{name} - attempt made to set illegal value ({amount:.2})."));
            return DONE;
        }
        return do_all(world, [Deed::SetValue { of, value, to: amount }]);
    }
    if rule.is_locked {
        let name = world.name(value.id);
        world.print(format!("Actor Value '{name}' cannot be modified in scripts or the console."));
        return DONE;
    }
    match asked.name() {
        "ModValue" => do_all(world, [Deed::ChangeValue { of, layer: Layer::Permanent, value, by: amount }]),
        "ForceValue" => {
            let by = amount - world.value(of, value)?;
            do_all(world, [Deed::ChangeValue { of, layer: Layer::Permanent, value, by }])
        }
        "DamageValue" => damage(world, of, value, rule, amount),
        _ => do_all(world, [Deed::RestoreValue { of, value, by: amount }]),
    }
}

impl ValueRule {
    /// Whether a value can be this number.
    fn allows(self, number: f32) -> bool {
        self.choices.is_none_or(|choices| number.trunc() == number && number < choices as f32)
    }
}

fn damage(
    world: &mut impl Society,
    of: ReferenceKey,
    value: Link<ActorValue>,
    rule: ValueRule,
    amount: f32,
) -> Outcome {
    let actor = world.actor(of);
    if let Some(actor) = actor
        && rule.kind == ValueKind::Health
        && world.is_child(actor)?
    {
        // The original does not take anything from them.
        return do_all(world, [Deed::DieWithoutHealth(actor)]);
    }
    let by = if rule.can_damage_raise { amount } else { -amount.abs() };
    let before = world.value(of, value)?;
    world.do_deed(Deed::ChangeValue { of, layer: Layer::Damage, value, by })?;
    if rule.kind == ValueKind::Condition
        && before > 0.0
        && world.value(of, value)? <= 0.0
        && let Some(actor) = actor
        && !world.ignores_crippled_limbs(actor)?
    {
        return cripple(world, actor, value);
    }
    DONE
}

/// Somebody cannot use a limb any more, and shows it.
fn cripple(world: &mut impl Society, who: ActorKey, condition: Link<ActorValue>) -> Outcome {
    if world.is_knocked_down(who)? {
        world.do_deed(Deed::ShowHurtLegs(who))?;
    } else if world.can_move(who)? {
        world.do_deed(Deed::Stagger(who))?;
    }
    do_all(world, [Deed::CrippleLimbs { of: who, condition }])
}

fn advance_level(world: &mut impl Society) -> Outcome {
    // A level has 16 bits.
    let next = world.level(world.player()?)?.wrapping_add(1);
    do_all(world, [Deed::SetPlayersLevel(next)])
}

fn update_level(world: &mut impl Society) -> Outcome {
    let player = world.player()?;
    let before = world.level(player)?;
    world.do_deed(Deed::UpdatePlayersLevel)?;
    let now = world.level(player)?;
    if now > before {
        world.print(format!("Player Level advanced from {before} to {now}"));
    }
    DONE
}

fn set_level(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    /// What is left out does not change.
    const AS_BEFORE: i32 = -1;

    let Some(who) = asked.somebody(world) else { return DONE };
    let level = asked.whole(0);
    if who == world.player()? {
        return do_all(world, [Deed::RaisePlayerTo(level.cast_unsigned())]);
    }
    let person = world.person(who)?;
    // The original also keeps only 16 bits of what was typed.
    world.do_deed(Deed::SetLevel { person, level: level as u16 })?;
    if asked.is_not_0(1) {
        world.do_deed(Deed::FollowPlayersLevel(person))?;
    }
    let [least, highest] = [2, 3].map(|place| asked.whole_or(place, AS_BEFORE));
    if least != AS_BEFORE {
        world.do_deed(Deed::SetLeastLevel { person, level: least as u16 })?;
        world.do_deed(Deed::FollowPlayersLevel(person))?;
    }
    if highest != AS_BEFORE {
        world.do_deed(Deed::SetHighestLevel { person, level: highest as u16 })?;
        world.do_deed(Deed::FollowPlayersLevel(person))?;
    }
    do_all(
        world,
        [Deed::TakeAllOff(who), Deed::TakeFromListsAnew(who), Deed::WearDefaults(who), Deed::ForgetValues(who)],
    )
}

fn set_class(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some((who, class)) = asked.somebody(world).zip(asked.link(0)) else { return DONE };
    let person = world.person(who)?;
    do_all(world, [Deed::SetClass { person, class: Some(class) }, Deed::ForgetValues(who)])
}

/// Gives the base of somebody the class and the level of the base of somebody else.
fn copy_class_and_level(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some((who, other)) = asked.somebody(world).zip(asked.actor(0, world)) else { return DONE };
    let [person, model] = people(world, [who, other])?;
    let (class, level) = (world.class(model)?, world.level_of_base(model)?);
    do_all(world, [Deed::SetClass { person, class }, Deed::SetLevel { person, level }, Deed::ForgetValues(who)])
}

/// The bases of two actors.
pub(super) fn people(world: &impl Society, [one, other]: [ActorKey; 2]) -> Known<[Link<Person>; 2]> {
    Ok([world.person(one)?, world.person(other)?])
}
