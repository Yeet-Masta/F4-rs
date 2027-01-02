//! Commands about who lives, who dies, and who is unconscious.

use f4_ai::values::Layer;
use f4_forms::{Link, person::Person};
use f4_world::ActorKey;

use super::{Asked, DONE, Deed, FAILED, Outcome, Society, do_all};

pub(super) fn carry_out(world: &mut impl Society, asked: Asked<'_>) -> Option<Outcome> {
    Some(match asked.name() {
        "KillActor" => kill(world, asked),
        "KillAllActors" => kill_all(world, asked, false),
        "KillAllHostile" => kill_all(world, asked, true),
        "ResurrectActor" => resurrect(world, asked),
        "SetEssential" => match asked.link(0) {
            Some(person) => set_essential(world, person, asked.whole(1) > 0),
            None => DONE,
        },
        "SetGhost" => set_ghost(world, asked),
        "SetNoBleedoutRecovery" => match asked.somebody(world) {
            Some(who) => do_all(world, [Deed::SetStaysDown { who, stays_down: asked.is_not_0(0) }]),
            None => FAILED,
        },
        "SetCriticalStage" => match asked.somebody(world) {
            Some(who) => do_all(world, [Deed::SetCriticalStage { who, stage: asked.whole(0).cast_unsigned() }]),
            None => DONE,
        },
        "SetUnconscious" => set_unconscious(world, asked),
        "DisableAllActors" => disable_all(world, asked),
        _ => return None,
    })
}

fn kill(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(who) = asked.somebody(world) else { return DONE };
    if world.is_invulnerable(who)? {
        return DONE;
    }
    let bursts = world.bursts(who)?;
    if world.is_bleeding_out(who)? {
        world.do_deed(Deed::EndBleedout(who))?;
    }
    world.do_deed(Deed::Kill { who, killer: asked.actor(0, world) })?;
    let Some(condition) = bursts else { return DONE };
    // The original adds to the condition what is left of it, rather than to take it away.
    let of = world.reference_of(who);
    let by = world.value(of, condition)?;
    do_all(world, [Deed::ChangeValue { of, layer: Layer::Damage, value: condition, by }, Deed::BlowUp(who)])
}

fn kill_all(world: &mut impl Society, asked: Asked<'_>, only_hostile: bool) -> Outcome {
    let killer = asked.actor(0, world);
    for who in world.near()? {
        if !only_hostile || world.is_hostile_to_player(who)? {
            world.do_deed(Deed::Kill { who, killer })?;
        }
    }
    DONE
}

fn resurrect(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(who) = asked.somebody(world) else { return DONE };
    let is_seen = world.has_model(world.reference_of(who))?;
    do_all(world, [Deed::Resurrect { who, is_seen }])
}

/// Somebody cannot be both essential and protected.
fn set_essential(world: &mut impl Society, person: Link<Person>, is_essential: bool) -> Outcome {
    if is_essential {
        world.do_deed(Deed::SetProtected { person, is_protected: false })?;
    }
    do_all(world, [Deed::SetEssential { person, is_essential }])
}

fn set_ghost(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let typed = asked.whole(0);
    if let Some(who) = asked.somebody(world) {
        world.do_deed(Deed::SetGhost { who, is_ghost: typed > 0 })?;
    }
    world.print(format!("SetGhost >> {typed}"));
    DONE
}

fn set_unconscious(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(who) = asked.somebody(world) else { return DONE };
    let is_unconscious = asked.is_not_0(0);
    let was_unconscious = world.is_unconscious(who)?;
    let is_processed = world.is_processed(who)?;
    if is_unconscious {
        world.do_deed(Deed::StopFight(who))?;
    }
    if is_processed && was_unconscious != is_unconscious {
        world.do_deed(Deed::EndIdle(who))?;
    }
    world.do_deed(Deed::SetUnconscious { who, is_unconscious })?;
    if is_unconscious {
        world.do_deed(Deed::ForgetWay(who))?;
        if is_processed {
            world.do_deed(Deed::ForgetIdleTime(who))?;
        }
    }
    DONE
}

/// Everybody vanishes but for whom the command is about.
fn disable_all(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let about = asked.somebody(world);
    let others = world.all_processed()?.into_iter().filter(|&who| Some(who) != about);
    let others: Vec<ActorKey> = others.filter(|&who| !world.is_disabled(world.reference_of(who))).collect();
    do_all(world, others.into_iter().map(Deed::Disable))
}
