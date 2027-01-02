//! Commands about fights, weapons, and being pushed around.

use f4_forms::{
    FormType,
    equipment::{Ammo, Weapon},
};
use f4_world::ActorKey;

use super::{Asked, DONE, Deed, FAILED, Known, Outcome, Society, deeds::WeaponUse, do_all};

pub(super) fn carry_out(world: &mut impl Society, asked: Asked<'_>) -> Option<Outcome> {
    Some(match asked.name() {
        "StartCombat" => start(world, asked),
        "StopCombat" => stop(world, asked),
        "StopCombatAlarmOnActor" => match asked.somebody(world) {
            Some(who) => do_all(
                world,
                [
                    Deed::StopFightsAndAlarms { about: who, also_of_teammates: false },
                    Deed::StopFight(who),
                    Deed::SetAngry { who, is_angry: false },
                ],
            ),
            None => DONE,
        },
        "SetAlert" => match asked.somebody(world) {
            Some(who) => do_all(world, [Deed::SetAlert { who, is_alert: asked.whole(0) > 0 }]),
            None => DONE,
        },
        "ForceFlee" => flee(world, asked),
        "SetCombatStyle" => set_style(world, asked),
        "UseWeapon" => use_weapon(world, asked),
        "FireWeapon" => fire(world, asked),
        "PushActorAway" => push(world, asked),
        "KnockAreaEffect" => push_all(world, asked),
        "SetVATSTarget" => set_target_in_vats(world, asked),
        _ => return None,
    })
}

fn start(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some((who, against)) = asked.somebody(world).zip(asked.actor(0, world)) else { return DONE };
    let player = world.player()?;
    if who == player || world.is_dead(who)? || world.is_dead(against)? {
        return DONE;
    }
    if !world.is_processed(who)? || !world.is_processed(against)? {
        return DONE;
    }
    if against != player && world.is_talking(who)? {
        return DONE;
    }
    if against == player && world.is_player_asleep()? {
        world.do_deed(Deed::WakePlayer)?;
        world.do_deed(Deed::ForgetBriefChange(who))?;
    }
    if !world.is_guard(who)? {
        world.do_deed(Deed::BeginsFight(who))?;
    } else if !world.is_combatant(who)? {
        let faction = world.crime_faction(who)?;
        world.do_deed(Deed::ResistArrest { about: who, faction })?;
    }
    if !world.fights(who, against)? {
        world.do_deed(Deed::Fight { who, against })?;
    }
    if !world.is_in_combat(who)? {
        return DONE;
    }
    if asked.is_not_0(1) {
        world.do_deed(Deed::PreferOpponent { who, opponent: against })?;
    }
    if world.has_spell_of_package(who)? {
        world.do_deed(Deed::CastSpellOfPackage(who))?;
    }
    DONE
}

fn stop(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(who) = asked.somebody(world) else { return DONE };
    if world.is_in_combat(who)? {
        world.do_deed(Deed::EndFightSoon(who))?;
    } else if who == world.player()? {
        world.do_deed(Deed::StopFight(who))?;
    }
    do_all(world, [Deed::ForgetCrimesOfPlayer(who), Deed::SetAngry { who, is_angry: false }])
}

fn flee(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(who) = asked.somebody(world) else { return DONE };
    if who == world.player()? || !world.is_processed(who)? || world.is_in_combat(who)? {
        return DONE;
    }
    do_all(world, [Deed::Flee { who, to_cell: asked.link(0), to: asked.reference(1, world) }])
}

fn set_style(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(who) = asked.somebody(world) else { return DONE };
    let is_teammate = world.is_teammate(who)?;
    world.do_deed(Deed::SetCombatStyle { who, style: asked.link(0) })?;
    if is_teammate {
        world.do_deed(Deed::DressAnew(who))?;
    }
    DONE
}

fn use_weapon(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(who) = asked.somebody(world) else { return DONE };
    let weapon_use = WeaponUse {
        who,
        weapon: asked.form(0),
        at: asked.reference(1, world),
        target: asked.reference(2, world),
        attacks: asked.whole(3),
        crouches_to_reload: asked.whole_or(4, 1) != 0,
        holds_fire: asked.whole_or(5, 1) != 0,
        always_hits: asked.is_not_0(6),
        does_no_damage: asked.is_not_0(7),
        target_at: asked.reference(8, world),
    };
    do_all(world, [Deed::StopFight(who), Deed::UseWeapon(weapon_use)])
}

/// The original can also be told the ammo, but the command has no parameter for it.
fn fire(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let weapon = asked.found(0).filter(|weapon| weapon.kind == Weapon::TAG);
    let ammo = asked.found(1);
    let Some((from, weapon)) = asked.about.zip(weapon) else { return DONE };
    if ammo.is_some_and(|ammo| ammo.kind != Ammo::TAG) {
        return DONE;
    }
    do_all(world, [Deed::FireWeapon { from, weapon: weapon.id, ammo: ammo.map(|ammo| ammo.id) }])
}

fn push(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some((from, who)) = asked.about.zip(asked.actor(0, world)) else { return DONE };
    if !is_processed_near_player(world, who)? {
        return DONE;
    }
    do_all(world, [Deed::Push { who, from, force: asked.whole(1) as f32 }])
}

fn is_processed_near_player(world: &impl Society, who: ActorKey) -> Known<bool> {
    Ok(world.is_processed(who)? && world.is_near(who)?)
}

fn push_all(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(what) = asked.about else {
        world.print("Unable to find the reference.".to_owned());
        return FAILED;
    };
    do_all(world, [Deed::PushAllAround { what, force: asked.number(0), radius: asked.number(1) }])
}

/// The game only notes that something is not as its record says.
fn set_target_in_vats(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(what) = asked.about else { return DONE };
    if !world.can_be_target(what)? {
        return DONE;
    }
    let is_against = world.is_target_in_vats(what)? != asked.is_not_0(0);
    do_all(world, [Deed::SetAgainstRecordInVats { what, is_against }])
}
