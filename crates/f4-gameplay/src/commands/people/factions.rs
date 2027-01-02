//! Commands about factions, relationships, crimes and owners.

use f4_forms::{Link, faction::Faction};
use f4_world::ownership::Who;

use super::{Asked, DONE, Deed, FAILED, Known, Outcome, Society, deeds::Remembered, do_all, values::people};
use crate::factions::{Attitude, relationships::Level};

pub(super) fn carry_out(world: &mut impl Society, asked: Asked<'_>) -> Option<Outcome> {
    about_members(world, asked)
        .or_else(|| about_factions(world, asked))
        .or_else(|| about_crimes(world, asked))
        .or_else(|| about_owners(world, asked))
}

fn about_members(world: &mut impl Society, asked: Asked<'_>) -> Option<Outcome> {
    /// The rank of somebody who joins a faction, if nobody says another one.
    const NO_RANK: i32 = -1;

    let member = asked.somebody(world);
    // The original also keeps only 8 bits of a rank that was typed.
    let rank = |usual| asked.whole_or(1, usual) as i8;
    let deed = match (asked.name(), member.zip(asked.link::<Faction>(0))) {
        ("SetFactionRank", Some((who, faction))) => Deed::SetFactionRank { who, faction, rank: rank(0) },
        ("ModFactionRank", Some((who, faction))) => Deed::ChangeFactionRank { who, faction, by: rank(0) },
        ("AddToFaction", Some((who, faction))) => Deed::JoinFaction { who, faction, rank: rank(NO_RANK) },
        ("RemoveFromFaction", Some((who, faction))) => Deed::LeaveFaction { who, faction },
        ("SetCrimeFaction", Some((who, faction))) => Deed::SetCrimeFaction { who, faction },
        ("SetFactionRank" | "ModFactionRank" | "AddToFaction" | "RemoveFromFaction" | "SetCrimeFaction", None) => {
            return Some(DONE);
        }
        ("RemoveFromAllFactions", _) => match member {
            Some(who) => Deed::LeaveAllFactions(who),
            None => return Some(DONE),
        },
        ("SetRelationshipRank", _) => return Some(set_relationship(world, asked)),
        _ => return None,
    };
    Some(do_all(world, [deed]))
}

fn set_relationship(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(who) = asked.somebody(world) else { return DONE };
    let Some(other) = asked.actor(0, world) else { return FAILED };
    let people = people(world, [who, other])?;
    let now = Level::from_rank(asked.whole(1));
    let before = world.relationship(people)?;
    do_all(world, [Deed::SetRelationship { people, level: now }, Deed::ForgetAttitudeTo { who, other }])?;
    if now != before {
        world.do_deed(Deed::TellRelationship { people: [who, other], before, now })?;
    }
    DONE
}

fn about_factions(world: &mut impl Society, asked: Asked<'_>) -> Option<Outcome> {
    let faction = asked.link::<Faction>(0);
    let pair = faction.zip(asked.link::<Faction>(1));
    let remember =
        |crime| faction.map(|faction| Deed::SetRemembered { faction, crime, is_remembered: asked.is_not_0(1) });
    let deed = match asked.name() {
        "SetFactionReaction" => pair.map(|(of, other)| Deed::SetLiking { of, other, to: asked.whole(2) }),
        "ModFactionReaction" => pair.map(|(of, other)| Deed::ChangeLiking { of, other, by: asked.whole(2) }),
        "SetAlly" => return Some(set_attitudes(world, asked, [Attitude::Ally, Attitude::Friend])),
        "SetEnemy" => return Some(set_attitudes(world, asked, [Attitude::Enemy, Attitude::Neutral])),
        "SetPCFactionMurder" => remember(Remembered::Murder),
        "SetPCFactionAttack" => remember(Remembered::Attack),
        "SetPCEnemyofFaction" if asked.is_not_0(1) => faction.map(Deed::MakeEnemy),
        "SetPCEnemyofFaction" | "ClearFactionPlayerEnemyFlag" => faction.map(Deed::MakePeace),
        "ClearActorsFactionsPlayerEnemyFlag" => asked.somebody(world).map(Deed::MakePeaceForAllOf),
        _ => return None,
    };
    Some(do_all(world, deed))
}

/// Two factions treat each other like the first of these, or like the second one if a 1 is typed for it.
fn set_attitudes(world: &mut impl Society, asked: Asked<'_>, attitudes: [Attitude; 2]) -> Outcome {
    let Some((one, other)) = asked.link(0).zip(asked.link(1)) else { return DONE };
    let attitude = |place| attitudes[usize::from(asked.is_not_0(place))];
    do_all(
        world,
        [
            Deed::SetAttitude { of: one, other, to: attitude(2) },
            Deed::SetAttitude { of: other, other: one, to: attitude(3) },
            Deed::ForgetAttitudes,
        ],
    )
}

fn about_crimes(world: &mut impl Society, asked: Asked<'_>) -> Option<Outcome> {
    Some(match asked.name() {
        "SetCrimeGold" | "ModCrimeGold" => change_bounty(world, asked),
        "GoToJail" => go_to_jail(world, asked),
        "ClearArrestState" => end_arrest(world, asked),
        "SetPlayerResistingArrest" => resist_arrest(world, asked),
        "SendAssaultAlarm" => alarm_about_attack(world, asked),
        "SendTrespassAlarm" => match asked.somebody(world).zip(asked.actor(0, world)) {
            Some((trespasser, who)) => do_all(world, [Deed::AlarmAboutTrespasser { who, trespasser }]),
            None => DONE,
        },
        "SendStealAlarm" => alarm_about_theft(world, asked),
        _ => return None,
    })
}

fn change_bounty(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(who) = asked.somebody(world) else { return DONE };
    let sets = asked.name() == "SetCrimeGold";
    let typed = asked.link(if sets { 1 } else { 2 });
    let Some(faction) = (if typed.is_some() { typed } else { world.crime_faction(who)? }) else { return DONE };
    let caps = asked.whole(0);
    let (deed, change) = if sets {
        (Deed::SetBounty { faction, caps: caps.cast_unsigned() }, "set")
    } else {
        (Deed::ChangeBounty { faction, is_violent: asked.whole(1) > 0, caps }, "modified")
    };
    world.do_deed(deed)?;
    let (name, now) = (world.name(faction.id), world.bounty(faction)?);
    world.print(format!("Actor Crime Gold for faction {name} has been {change} to {now} "));
    DONE
}

fn go_to_jail(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(who) = asked.somebody(world) else { return DONE };
    let typed = asked.link(0);
    let faction = if typed.is_some() { typed } else { world.crime_faction(who)? };
    do_all(world, [Deed::GoToJail { faction, loses_stolen_things: !asked.is_not_0(1), is_shown: !asked.is_not_0(2) }])
}

fn end_arrest(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(who) = asked.somebody(world) else { return DONE };
    if !world.is_processed(who)? || !world.is_arrested(who)? {
        return DONE;
    }
    do_all(
        world,
        [
            Deed::EndArrest(who),
            Deed::EvaluatePackage(who),
            Deed::StopFightsAndAlarms { about: who, also_of_teammates: true },
        ],
    )
}

fn resist_arrest(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(about) = asked.somebody(world) else { return DONE };
    let faction = world.crime_faction(about)?;
    do_all(world, [Deed::ResistArrest { about, faction }])
}

/// Somebody is attacked by the player: whom one names, somebody of a faction, or whom the command is about.
fn alarm_about_attack(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(about) = asked.somebody(world) else { return DONE };
    let player = world.player()?;
    let (named, faction) = (asked.actor(0, world), asked.link(1));
    let victim = match (named.filter(|&named| named != player), faction) {
        (Some(named), _) => named,
        (None, Some(faction)) => match world.member_near(faction)? {
            Some(member) => member,
            None => return DONE,
        },
        (None, None) if named.is_none() => about,
        (None, None) => return DONE,
    };
    let is_guard = world.is_guard(victim)?;
    world.do_deed(Deed::AlarmAboutAttack { victim, attacker: player })?;
    if !is_guard {
        world.do_deed(Deed::Fight { who: victim, against: player })?;
    }
    DONE
}

fn alarm_about_theft(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some((thing, thief)) = asked.about.zip(asked.actor(0, world)) else { return DONE };
    world.do_deed(Deed::AlarmAboutTheft { thief, thing })?;
    world.print("steal alarm sent ".to_owned());
    DONE
}

fn about_owners(world: &mut impl Society, asked: Asked<'_>) -> Option<Outcome> {
    Some(match asked.name() {
        "SetOwnership" => give(world, asked),
        "SetActorRefOwner" => give_to_actor(world, asked),
        "ClearOwnership" => do_all(world, asked.about.map(|what| Deed::SetOwner { what, owner: None })),
        "SetCellOwnership" => give_cell(world, asked),
        _ => return None,
    })
}

/// The base that one names as an owner, or that of the player.
fn owner_or_player(world: &impl Society, asked: Asked<'_>, place: usize) -> Known<Who> {
    let base = match asked.link(place) {
        Some(base) => base,
        None => Link::new(world.person(world.player()?)?.id),
    };
    Ok(Who::Base(base))
}

fn give(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(what) = asked.about else { return DONE };
    let owner = owner_or_player(world, asked, 0)?;
    do_all(world, [Deed::SetOwner { what, owner: Some(owner) }])
}

fn give_to_actor(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(what) = asked.about else { return DONE };
    let owner = match asked.actor(0, world) {
        Some(owner) => owner,
        None => world.player()?,
    };
    let owner = Some(Who::Actor(world.id(world.reference_of(owner))));
    do_all(world, [Deed::SetOwner { what, owner }])
}

fn give_cell(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(cell) = asked.link(0) else { return DONE };
    let owner = owner_or_player(world, asked, 1)?;
    do_all(world, [Deed::SetOwnerOfCell { cell, owner }])
}
