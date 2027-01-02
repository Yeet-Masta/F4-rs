//! Commands about what people do by themselves, and who rides on whom.

use f4_ai::packages::rules::kind::Kind;
use f4_forms::package::Package;
use f4_world::ActorKey;

use super::{Asked, DONE, Deed, FAILED, Known, Outcome, Society, do_all};

pub(super) fn carry_out(world: &mut impl Society, asked: Asked<'_>) -> Option<Outcome> {
    Some(match asked.name() {
        "EvaluatePackage" => evaluate(world, asked),
        "Wait" | "StopWaiting" => set_waiting(world, asked),
        "SetPackDuration" => set_timer(world, asked),
        "ToggleActorsAI" | "SetActorsAI" => set_active(world, asked),
        "Look" => look(world, asked),
        "StopLook" => stop_looking(world, asked),
        "PickIdle" => match asked.somebody(world) {
            Some(who) => pick_idle(world, who),
            None => DONE,
        },
        "PlayIdle" => play_idle(world, asked),
        "SetRestrained" => match asked.somebody(world) {
            Some(who) => {
                let is_restrained = asked.is_not_0(0);
                let stops = is_restrained.then_some(Deed::ForgetWay(who));
                do_all(world, [Deed::SetRestrained { who, is_restrained }].into_iter().chain(stops))
            }
            None => DONE,
        },
        "SetPlayerTeammate" => {
            let is_teammate = asked.is_not_0(0);
            let who = asked.somebody(world);
            do_all(world, who.map(|who| Deed::SetTeammate { who, is_teammate }))
        }
        "MountActor" => mount(world, asked),
        "DismountActor" => dismount(world, asked),
        "SetHorseActor" => {
            let pair = asked.somebody(world).zip(asked.actor(0, world));
            do_all(world, pair.map(|(who, horse)| Deed::SetHorse { who, horse }))
        }
        _ => return None,
    })
}

fn evaluate(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(who) = asked.somebody(world) else { return DONE };
    let is_there = !world.is_disabled(world.reference_of(who)) && !world.is_deleted(world.reference_of(who));
    do_all(world, is_there.then_some(Deed::EvaluatePackage(who)))
}

fn set_waiting(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some((who, package)) = asked.somebody(world).zip(asked.link::<Package>(0)) else { return DONE };
    if !world.has_package(who, package)? {
        return DONE;
    }
    let waits = asked.name() == "Wait";
    match world.kind_of_package(package)? {
        Some(Kind::Escort) => {
            // The original crashes if the game does nothing with them.
            let patrols = world.is_processed(who)?.then_some(Deed::SetPatrolWaits { who, waits });
            do_all(world, [Deed::SetWaiting { package, waits }].into_iter().chain(patrols))
        }
        Some(Kind::Follow | Kind::Accompany) if waits || can_follow(world, who)? => {
            do_all(world, [Deed::SetWaiting { package, waits }])
        }
        // The others have nothing to wait for.
        _ => DONE,
    }
}

/// Whether somebody who waited can follow again. Of those who follow the player, there can only be so many.
fn can_follow(world: &impl Society, who: ActorKey) -> Known<bool> {
    let is_about_player = world.is_processed(who)? && world.is_about_player(who)?;
    Ok(!is_about_player || world.is_follower(who)? || world.followers()? <= world.most_followers()?)
}

fn set_timer(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(who) = asked.somebody(world) else { return DONE };
    let left = asked.number(0);
    if world.is_processed(who)? {
        world.do_deed(Deed::SetPackageTimer { who, left })?;
    }
    world.print(format!("Package duration is set to  {left:.2} "));
    DONE
}

fn set_active(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(who) = asked.somebody(world) else { return DONE };
    let is_active = if asked.name() == "SetActorsAI" { asked.is_not_0(0) } else { !world.is_active(who)? };
    world.do_deed(Deed::SetActive { who, is_active })?;
    let state = if world.is_active(who)? { "On" } else { "Off" };
    let name = world.name_of_base(world.reference_of(who));
    world.print(format!("{name} processing is  {state}"));
    DONE
}

fn look(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some((who, what)) = asked.somebody(world).zip(asked.reference(0, world)) else { return DONE };
    if !world.is_processed(who)? {
        return DONE;
    }
    do_all(world, [if asked.is_not_0(1) { Deed::Face { who, what } } else { Deed::LookAt { who, what } }])
}

fn stop_looking(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(who) = asked.somebody(world) else { return DONE };
    let turns = world.is_processed(who)?;
    do_all(world, [Deed::StopLooking(who)].into_iter().chain(turns.then_some(Deed::StopFacing(who))))
}

fn pick_idle(world: &mut impl Society, who: ActorKey) -> Outcome {
    let is_processed = world.is_processed(who)?;
    do_all(world, is_processed.then_some(Deed::PlayAnyIdle(who)))
}

fn play_idle(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(who) = asked.somebody(world) else { return DONE };
    if !world.is_processed(who)? {
        return DONE;
    }
    let Some(idle) = world.idle_named(asked.text(0))? else { return DONE };
    let with = asked.reference(1, world);
    if world.do_deed(Deed::PlayIdle { who, idle, with })? { DONE } else { FAILED }
}

fn mount(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let pair = asked.somebody(world).zip(asked.actor(0, world)).filter(|(who, mount)| who != mount);
    let Some((who, mount)) = pair else {
        world.print("Two actors are required.".to_owned());
        return DONE;
    };
    if !world.can_be_mounted(mount)? {
        world.print("The target does not support mounting.".to_owned());
        return DONE;
    }
    if world.do_deed(Deed::Mount { who, mount })? {
        return DONE;
    }
    world.print("The actor mount failed.".to_owned());
    FAILED
}

fn dismount(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(who) = asked.somebody(world) else {
        let missing =
            if asked.about.is_some() { "The reference must be an actor." } else { "A reference is required." };
        world.print(missing.to_owned());
        return DONE;
    };
    if !world.is_mounted(who)? {
        world.print("The actor is not mounted.".to_owned());
        return DONE;
    }
    if world.do_deed(Deed::Dismount(who))? {
        return DONE;
    }
    world.print("The actor dismount failed.".to_owned());
    FAILED
}
