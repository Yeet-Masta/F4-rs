//! People who follow others, or pursue them, without the player looking at them closely.

use std::{ffi::c_void, sync::Mutex};

use f4_ai::packages::{
    made::{Alarm, CrimeMark, Eviction},
    old::{
        deeds::Deed,
        follow::{Followed, Follower, Pursuit},
        pursue::{Persistence, Pursued, Pursuer, Reason, Suspect, pursue_far, pursue_near},
    },
    rules::kind::Kind,
};
use f4_core::random::Random;
use glam::Vec3;

use super::{
    beginnings::{more_stubs, with_worlds},
    doings::{CHOOSE_PACKAGE, IS_ON_WAY, IS_WAY_DONE, Me, RUNNING_PACKAGE, SET_OUT, SET_PACE, deed, own, vector},
    stage::{ME, Object, PEOPLE, PLAYER, World, call, chance, key, lock, one_of, read, room, things, write},
    stubs::{Call, answer, calls, fake, stub, stubs},
};

const FIND: usize = 0xbc;
const IS_AT_PLACE: usize = 0x1_5000_0002;
const STOP_WAITING: usize = 0x1_4071_7950;
const CLEAR_OWN: usize = 0x1_40e7_7520;
const CLEAR_CURRENT: usize = 0x1_40e2_a670;
const CLEAR_FIRST: usize = 0x1_40e2_17d0;
const WALK_TO: usize = 0x1_40da_e3f0;
const IS_MADE: usize = 0x1_4071_7cf0;
const IS_WITH_PLAYER: usize = 0x1_40eb_18d0;
const FOLLOWERS_OF_PLAYER: usize = 0x1_40eb_1840;
const PLACE_KIND: usize = 0x1_4072_6610;
const STOP_ALARM: usize = 0x1_40d7_3f20;
const IS_ALARMED: usize = 0x1_40d8_28a0;
const REASSURE: usize = 0x1_40d9_a020;
const PROCESS_TYPE: usize = 0x1_40d7_3dd0;
const IS_SENDING_AWAY: usize = 0x1_40d9_6030;
const FOLLOW_BY_LEVEL: usize = 0x1_40e2_a9e0;
const FOLLOW_FAR: usize = 0x1_40e2_ee10;
const IS_FORBIDDEN: usize = 0x1_403b_5660;
const CRIME_AT: usize = 0x1_40f0_b080;
const REPORT_TRESPASS: usize = 0x1_40d8_4a60;
const FIGHTS: usize = 0x1_40e3_b430;
const REPORT: usize = 0x1_407e_7cc0;
const FACTION: usize = 0x1_40d7_ed10;
const MAKE_ENEMY: usize = 0x1_405a_55c0;
const SLEEPS: usize = 0x1_40e9_9520;
const WAKE: usize = 0x1_40e9_96d0;
const RESISTS: usize = 0x1_40d8_4fe0;
const SEES: usize = 0x1_40da_a4c0;
const TALKS_WITH: usize = 0x1_40ca_3110;
const END_CONVERSATION: usize = 0x1_40ca_3f50;
const SETTLE: usize = 0x1_40e2_cc70;
const STOP_FIGHTS: usize = 0x1_4108_4dc0;
const TURN_TO: usize = 0x1_40da_e940;
const DEBT: usize = 0x1_5000_0003;
const STOP_TALKING: usize = 0x1_5000_0004;
const TALK: usize = 0x1_5000_0005;

static RADIUS: Mutex<f32> = Mutex::new(0.0);
static GOAL: Mutex<([f32; 3], f32)> = Mutex::new(([0.0; 3], 0.0));
static TURN: Mutex<[f32; 3]> = Mutex::new([0.0; 3]);

mod instead {
    use super::*;

    pub extern "win64" fn radius(_: Object, _: Object, _: bool) -> f32 {
        *lock(&RADIUS)
    }
    pub extern "win64" fn walk_to(_: Object, position: &[f32; 3], _: Object, _: Object, radius: f32) {
        *lock(&GOAL) = (*position, radius);
        stub::<WALK_TO>(0, 0, 0, 0, 0, 0, 0, 0);
    }
    pub extern "win64" fn set_out(_: Object, _: Object, position: &[f32; 3]) -> bool {
        *lock(&GOAL) = (*position, 0.0);
        stub::<SET_OUT>(0, 0, 0, 0, 0, 0, 0, 0) != 0
    }
    pub extern "win64" fn turn(_: Object, position: &[f32; 3]) {
        *lock(&TURN) = *position;
        stub::<TURN_TO>(0, 0, 0, 0, 0, 0, 0, 0);
    }
}

fn pursuit_stubs(tested: &[usize]) -> Vec<(usize, *const c_void)> {
    let more = stubs! {
        0x1_4071_7950 0x1_40e7_7520 0x1_40e2_a670 0x1_40e2_17d0 0x1_4071_7cf0 0x1_40eb_18d0 0x1_40eb_1840 0x1_4072_6610
        0x1_40d7_3f20 0x1_40d8_28a0 0x1_40d9_a020 0x1_40d7_3dd0 0x1_40d9_6030 0x1_40e2_ee10 0x1_403b_5660
        0x1_40f0_b080 0x1_40d8_4a60 0x1_40e3_b430 0x1_407e_7cc0 0x1_40d7_ed10 0x1_405a_55c0 0x1_40e9_9520 0x1_40e9_96d0
        0x1_40d8_4fe0 0x1_40da_a4c0 0x1_40ca_3110 0x1_40ca_3f50 0x1_40e2_cc70 0x1_4108_4dc0 0x1_40e2_8f80 0x1_40e3_bf50
        0x1_40e3_bfe0 0x1_40e3_9fd0 0x1_4040_eff0 0x1_4038_ad70 0x1_407e_d840 0x1_40da_a730
    };
    let special = [
        (0x1_4071_e7e0, instead::radius as *const c_void),
        (WALK_TO, instead::walk_to as *const c_void),
        (SET_OUT, instead::set_out as *const c_void),
        (TURN_TO, instead::turn as *const c_void),
    ];
    let all = more_stubs().into_iter().chain(more.iter().copied()).chain(special);
    all.filter(|(at, _)| !tested.contains(at)).collect()
}

/// Who is pursued or followed: anybody but the person, and the place they have.
fn target(random: &mut Random, world: &World) -> Option<usize> {
    let place = if chance(random, 2) { PLAYER } else { 1 + random.below(PEOPLE as u32 - 1) as usize };
    (!world.things[place].is_gone && !chance(random, 8)).then_some(place)
}

/// The world for these tests: everybody is there, and in the same room.
fn arranged(world: &World, random: &mut Random) -> World {
    let mut world = world.clone();
    let reach = one_of(random, &[0.1, 0.4, 1.0]);
    for thing in &mut world.things {
        (thing.is_disabled, thing.is_deleted, thing.room) = (false, false, 0);
        thing.position *= reach;
    }
    super::stage::apply(&world);
    world
}

fn followed(place: usize, world: &World) -> Followed {
    let position = world.things[place].position;
    let distance_squared = position.distance_squared(world.things[ME].position);
    Followed { reference: key(place), position, distance_squared, is_in_same_world: true }
}

/// Gives the game somebody who follows others, and says the same for ours. The last one is whether they do it first.
fn set_follower(me: &Me, random: &mut Random, world: &World) -> (Follower, Object, Option<usize>) {
    let place = target(random, world);
    let package = fake(0x20, &[(0x250, stub::<IS_AT_PLACE> as *const c_void)]);
    let (has_place, is_at_place) = (chance(random, 2), chance(random, 2));
    let kind = one_of(random, &[Kind::Follow, Kind::Follow, Kind::Alarm]);
    let follower = Follower {
        is_waiting: chance(random, 3),
        is_with_player: chance(random, 2),
        followers_of_player: random.integer_between(4, 8),
        had_target: place.is_some(),
        target: place.map(|place| followed(place, world)),
        radius: one_of(random, &[50.0, 200.0, 900.0]),
        is_at_goal: kind == Kind::Follow && has_place && is_at_place,
        is_made: chance(random, 2),
        is_on_way: chance(random, 2),
        has_arrived: chance(random, 2),
    };
    write(package, 0x20, if follower.is_waiting { 1_u32 << 16 } else { 0 });
    write(package, 0x24, kind.number());
    write(package, 0x38, if has_place { room(4) } else { 0 });
    write(me.process, 0x20, package);
    write(me.process, FIND, place.map_or(0, |place| things().handles[place]));
    *lock(&RADIUS) = follower.radius;
    answer(RUNNING_PACKAGE, package);
    answer(IS_AT_PLACE, is_at_place.into());
    answer(IS_MADE, follower.is_made.into());
    answer(IS_WITH_PLAYER, follower.is_with_player.into());
    answer(FOLLOWERS_OF_PLAYER, follower.followers_of_player as usize);
    answer(PLACE_KIND, one_of(random, &[0, 1]));
    answer(IS_ON_WAY, follower.is_on_way.into());
    answer(IS_WAY_DONE, follower.has_arrived.into());
    (follower, package, place)
}

/// What the game did, in our words.
fn what_they_did(calls: &[Call], world: &World, target: Option<usize>) -> Vec<Deed> {
    let position = |place: usize| world.things[place].position;
    let person = |object: Object| key(things().place_of(object));
    let mut did = Vec::new();
    let mut settles = false;
    for call in calls {
        let [first, second, third, fourth, fifth, ..] = call.arguments;
        did.push(match call.function {
            STOP_WAITING => Deed::StopWaiting,
            CLEAR_OWN | CLEAR_CURRENT => Deed::Drop,
            CLEAR_FIRST if did.last() != Some(&Deed::Drop) => Deed::Drop,
            WALK_TO => {
                let (goal, radius) = *lock(&GOAL);
                let target = target.unwrap();
                assert_eq!(vector(goal), position(target));
                Deed::Approach(key(target), radius)
            }
            SET_PACE => {
                if second as u16 == 0x80 {
                    Deed::Run
                } else {
                    Deed::WalkOn
                }
            }
            STOP_ALARM => Deed::StopAlarm,
            REASSURE => Deed::Reassure(person(first)),
            FOLLOW_BY_LEVEL | FOLLOW_FAR => {
                assert!(call.function == FOLLOW_FAR || (third as u8, fourth as u32, fifth as u8) == (0, 0x80, 1));
                Deed::Pursue
            }
            TURN_TO => Deed::TurnTo(vector(*lock(&TURN))),
            REPORT_TRESPASS => Deed::ReportTrespass(person(first)),
            FIGHTS => Deed::Fight(person(third)),
            REPORT => Deed::ReportArrest(person(third), fifth as i8),
            MAKE_ENEMY => {
                assert_eq!(second as u8, third as u8);
                Deed::MakeEnemy(second as u8 != 0)
            }
            WAKE => Deed::WakePlayer,
            END_CONVERSATION => Deed::EndConversation(person(second)),
            STOP_TALKING => Deed::StopTalking,
            SETTLE => {
                settles = true;
                continue;
            }
            STOP_FIGHTS => {
                assert!(settles);
                Deed::SettleAlarm(person(second))
            }
            CHOOSE_PACKAGE => continue,
            _ => match deed(call) {
                Some(deed) => deed,
                None => continue,
            },
        });
    }
    did
}

#[test]
#[ignore = "needs the game's executable"]
fn people_follow_the_same_far_away() {
    let pursuit = Pursuit::default();
    let mut ways = 0;
    with_worlds(&pursuit_stubs(&[FOLLOW_FAR]), 8000, |game, me, random, world| {
        let world = arranged(world, random);
        write(me.object, 0x300, me.process);
        let (follower, _, place) = set_follower(me, random, &world);
        call!(game, FOLLOW_FAR, fn(Object, Object), me.process, me.object);
        let theirs = what_they_did(&calls(), &world, place);
        assert_eq!(follower.follow_far(&pursuit), theirs, "{follower:?}");
        ways += usize::from(theirs.iter().any(|deed| matches!(deed, Deed::Approach(..))));
    });
    assert!(ways > 500, "{ways}");
}

#[test]
#[ignore = "needs the game's executable"]
fn people_follow_the_same_nearby() {
    const FOLLOW_NEAR: usize = 0x1_40e7_e530;
    const LAST_SEEN: usize = 0xe8;
    let pursuit = Pursuit::default();
    let mut ways = 0;
    with_worlds(&pursuit_stubs(&[FOLLOW_NEAR]), 8000, |game, me, random, world| {
        let world = arranged(world, random);
        write(me.object, 0x300, me.process);
        let (follower, package, place) = set_follower(me, random, &world);
        let near = room(0x40);
        write(me.process, 8, near);
        write(near, 0x68, if chance(random, 2) { package } else { 0 });
        let near_to = place.map_or(Vec3::ZERO, |place| world.things[place].position);
        let mut last_seen = near_to + Vec3::X * one_of(random, &[0.0, 299.0, 301.0]);
        write(near, LAST_SEEN, last_seen.to_array());
        let (ends, runs, finds_way) = (chance(random, 2), chance(random, 2), chance(random, 2));
        answer(SET_OUT, finds_way.into());
        let pace = if runs { 0x80 } else { 0x40 };
        call!(game, FOLLOW_NEAR, fn(Object, Object, bool, i32), me.process, me.object, ends, pace);
        let calls = calls();
        let mut theirs = what_they_did(&calls, &world, place);
        // That they set out is an answer for ours.
        let their_goal = calls.iter().any(|call| call.function == SET_OUT);
        theirs.retain(|deed| *deed != Deed::SetOut);
        let mut goal = None;
        let ours = follower.follow_near(&mut last_seen, ends, runs, &pursuit, |to| {
            goal = Some(to);
            finds_way
        });
        assert_eq!(ours, theirs, "{follower:?}");
        assert_eq!(goal.is_some(), their_goal, "{follower:?}");
        assert_eq!(goal, goal.and(place.map(key)));
        assert_eq!(last_seen, Vec3::from_array(read(near, LAST_SEEN)), "{follower:?}");
        ways += usize::from(goal.is_some());
    });
    assert!(ways > 500, "{ways}");
}

/// Gives the game somebody who is pursued.
fn set_pursued(me: &Me, random: &mut Random, world: &World) -> Option<(usize, Pursued)> {
    const IS_SETTLED: usize = 0xe2;
    const FLAGS: usize = 0x43c;
    const TRESPASSES: u32 = 1 << 12;
    let place = target(random, world);
    write(me.process, FIND, place.map_or(0, |place| things().handles[place]));
    let place = place?;
    let object = things().objects[place];
    let (is_settled, is_trespassing) = (chance(random, 8), chance(random, 2));
    let process = room(0x40);
    write(process, IS_SETTLED, is_settled);
    write(object, 0x300, process);
    let flags: u32 = read(object, FLAGS);
    write(object, FLAGS, flags & !TRESPASSES | if is_trespassing { TRESPASSES } else { 0 });
    let Followed { reference, position, distance_squared, .. } = followed(place, world);
    Some((place, Pursued { reference, is_person: true, position, distance_squared, is_settled, is_trespassing }))
}

/// Takes the processes away that the pursued had.
fn take_back(place: Option<usize>) {
    if let Some(place) = place {
        write(things().objects[place], 0x300, 0_usize);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_pursue_the_same_far_away() {
    const PURSUE: usize = 0x1_40e2_f020;
    let mut followed = 0;
    with_worlds(&pursuit_stubs(&[]), 8000, |game, me, random, world| {
        let world = arranged(world, random);
        let process = room(0x40);
        write(me.object, 0x300, process);
        let me = &Me { object: me.object, process, high: 0 };
        let pursued = set_pursued(me, random, &world);
        let (is_alarmed, process_type) = (chance(random, 2), one_of(random, &[0_usize, 1, 3]));
        answer(IS_ALARMED, is_alarmed.into());
        answer(PROCESS_TYPE, process_type);
        call!(game, PURSUE, fn(Object, Object, i32), process, me.object, 0x80);
        let place = pursued.map(|(place, _)| place);
        let theirs = what_they_did(&calls(), &world, place);
        take_back(place);
        let pursued = pursued.map(|(_, pursued)| pursued);
        let ours = pursue_far(pursued.as_ref(), pursued.is_some(), is_alarmed, process_type == 0);
        assert_eq!(ours, theirs, "{pursued:?}");
        followed += usize::from(theirs.contains(&Deed::Pursue));
    });
    assert!(followed > 500, "{followed}");
}

/// Our pursuer, who writes down what they do.
struct Ours {
    did: Vec<Deed>,
    talks: bool,
}

impl Pursuer for Ours {
    fn act(&mut self, deed: Deed) {
        self.did.push(deed);
    }
    fn begins_to_talk(&mut self) -> bool {
        self.talks
    }
}

/// Gives the game an alarm and a suspect.
fn set_suspect(random: &mut Random, me: &Me, package: Object, place: Option<usize>) -> (Alarm, Suspect, bool) {
    const CRIMES: usize = 0xc8;
    const TALKS_FIRST: usize = 0xd8;
    const IS_TALKED_TO: usize = 0x574;
    const MENU: usize = 0x1_458c_eb30;
    const IS_TRAVELING: usize = 0xdfc;
    const PLAYER_PROCESS: usize = 0x300;
    let crime = (!chance(random, 4)).then(|| random.below(6));
    let other = chance(random, 3).then(|| 2 + random.below(PEOPLE as u32 - 2) as usize);
    let (sleeps, travels, can_end) = (chance(random, 4), chance(random, 3), chance(random, 2));
    let suspect = Suspect {
        is_player: place == Some(PLAYER),
        is_free_of_debt: chance(random, 5),
        is_asleep: sleeps && !travels,
        resists: chance(random, 5),
        is_seen: !chance(random, 5),
        is_talked_to: chance(random, 5),
        is_menu_open: chance(random, 3),
        conversation: other.map(|other| (key(other), can_end)),
        is_arrested_at_once: chance(random, 2),
    };
    let alarm = Alarm {
        crimes: crime.into_iter().map(|kind| CrimeMark { kind: kind as i8, number: 1 }).collect(),
        talks_first: chance(random, 4),
    };
    let marked = room(4);
    write(marked, 4, crime.unwrap_or_default());
    write(package, CRIMES, if crime.is_some() { marked } else { 0 });
    write(package, TALKS_FIRST, alarm.talks_first);
    write(me.high, IS_TALKED_TO, suspect.is_talked_to);
    let menu = room(0x10);
    write(menu, 0x4c, suspect.is_menu_open);
    write(MENU, 0, menu);
    let player = things().objects[PLAYER];
    write(player, IS_TRAVELING, if travels { 8_u8 } else { 0 });
    if read::<Object>(player, PLAYER_PROCESS) == 0 {
        write(player, PLAYER_PROCESS, room(0x40));
    }
    if let Some(other) = other {
        let flags: u32 = read(things().objects[other], 0x2d0);
        write(things().objects[other], 0x2d0, flags & !(1 << 30) | if can_end { 0 } else { 1 << 30 });
    }
    write(me.object, 0x440, if suspect.is_arrested_at_once { 8_u32 } else { 0 });
    answer(DEBT, if suspect.is_free_of_debt { 0 } else { 40 });
    answer(FACTION, room(2));
    answer(SLEEPS, sleeps.into());
    answer(RESISTS, suspect.resists.into());
    answer(SEES, suspect.is_seen.into());
    answer(TALKS_WITH, other.map_or(0, |other| things().objects[other]));
    let talks = chance(random, 2);
    answer(TALK, talks.into());
    (alarm, suspect, talks)
}

/// Gives the game a trespasser who is sent away.
fn set_eviction(random: &mut Random, package: Object) -> (Eviction, bool, bool) {
    let (is_forbidden_room, have_guards_responded, is_known) =
        (chance(random, 5), chance(random, 2), !chance(random, 4));
    let eviction = Eviction {
        until_warning: one_of(random, &[0.0, -0.1, 0.5, 9.9, 10.0, 13.0]),
        warnings: random.integer_between(0, 5),
        crime: chance(random, 2).then_some(3),
        patience: one_of(random, &[0, 2, 3, 3]),
        ..Eviction::default()
    };
    write(package, 0xc8, eviction.until_warning);
    write(package, 0xcc, eviction.warnings);
    write(package, 0xd8, if eviction.crime.is_some() { 3 } else { -1 });
    write(package, 0xdc, eviction.patience);
    let crime = room(0x10);
    write(crime, 0x4c, have_guards_responded);
    answer(CRIME_AT, if is_known { crime } else { 0 });
    answer(IS_FORBIDDEN, is_forbidden_room.into());
    (eviction, is_forbidden_room, have_guards_responded && is_known)
}

#[test]
#[ignore = "needs the game's executable"]
fn people_pursue_and_arrest_the_same_nearby() {
    const PURSUE: usize = 0x1_40e7_ec20;
    const MIDDLE: usize = 8;
    let persistence = Persistence::default();
    let (mut arrests, mut fights, mut reports) = (0, 0, 0);
    // What the game asks the two for through their classes.
    let of_player = [(0x6c8, DEBT), (0x2e0, 0)];
    let class: Object = read(things_object(PLAYER), 0);
    let debts: Vec<_> = of_player
        .iter()
        .map(|&(at, which)| {
            let stand_in = if which == DEBT { stub::<DEBT> as *const c_void } else { stub::<0> as *const c_void };
            (read::<Object>(class, at), stand_in)
        })
        .collect();
    let stubs: Vec<_> = pursuit_stubs(&[]).into_iter().chain(debts).collect();
    with_worlds(&stubs, 20_000, |game, me, random, world| {
        let world = arranged(world, random);
        write(me.object, 0x300, me.process);
        write(me.process, MIDDLE, room(0x40));
        let pursued = set_pursued(me, random, &world);
        let place = pursued.map(|(place, _)| place);
        let package = fake(0x20, &[]);
        let (is_upright, seconds) = (chance(random, 2), random.between(0.0, 1.0));
        answer(RUNNING_PACKAGE, package);
        answer(own::POSTURE, if is_upright { 0 } else { 3 });
        write(0x1_45b5_b6d0, 0, seconds);
        let which = random.below(5);
        let (mut eviction, mut alarm, mut talks) = (Eviction::default(), Alarm::default(), false);
        let reason = if which < 2 {
            let (given, is_forbidden_room, have_guards_responded) = set_eviction(random, package);
            eviction = given;
            answer(IS_SENDING_AWAY, 1);
            Reason::Trespass { eviction: &mut eviction, is_forbidden_room, have_guards_responded }
        } else if which < 4 {
            let suspect;
            (alarm, suspect, talks) = set_suspect(random, me, package, place);
            answer(IS_ALARMED, 1);
            Reason::Crime(&mut alarm, suspect)
        } else {
            Reason::Unknown
        };
        let about = format!("{pursued:?} {reason:?}");
        call!(game, PURSUE, fn(Object, Object, i32), me.process, me.object, 0);
        let theirs = what_they_did(&calls(), &world, place);
        take_back(place);
        write(things().objects[PLAYER], 0x300, 0_usize);
        let pursued = pursued.map(|(_, pursued)| pursued);
        let mut ours = Ours { did: Vec::new(), talks };
        pursue_near(pursued.as_ref(), pursued.is_some(), is_upright, reason, seconds, &persistence, &mut ours);
        assert_eq!(ours.did, theirs, "{about}");
        if which < 2 {
            assert_eq!(eviction.until_warning, read::<f32>(package, 0xc8), "{about}");
        } else if which < 4 {
            assert_eq!(alarm.talks_first, read::<bool>(package, 0xd8), "{about}");
        }
        let count = |is: fn(&Deed) -> bool| usize::from(theirs.iter().any(is));
        arrests += count(|deed| matches!(deed, Deed::SettleAlarm(_)));
        fights += count(|deed| matches!(deed, Deed::Fight(_)));
        reports += count(|deed| matches!(deed, Deed::ReportTrespass(_)));
    });
    assert!(arrests > 30 && fights > 300 && reports > 300, "{arrests} {fights} {reports}");
}

/// Somebody, also before any test has the stage.
fn things_object(place: usize) -> Object {
    drop(super::stage::stage());
    things().objects[place]
}
