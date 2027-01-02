//! How people begin to follow an escort, or the player to talk.

use f4_ai::packages::{
    choose::{Content, MadePackage},
    inputs::older::{Details, Older},
    made::Occupation,
    rules::{
        flags::Flags,
        kind::{Action, Kind},
    },
};
use f4_forms::{
    FormId, Link,
    package::{PackagePlace, PackageTarget, PlaceChoice, TargetChoice},
};

use super::{
    beginnings::{KEEP_PACKAGE, more_stubs, with_worlds},
    doings::{LOOK_AT, RUNNING_PACKAGE, USES_FURNITURE, own},
    stage::{COUNT, ME, Object, PEOPLE, PLAYER, call, chance, id, one_of, package, read, room, things, write},
    stubs::{answer, calls, stubs},
};

const PLACE: usize = 0x38;
const TARGET: usize = 0x40;
const FLAGS: usize = 0x20;
const ACTION: usize = 0xc0;
const COMBAT_STYLE: usize = 0x68;

/// What the game's package is about: the form, and how far away that may be.
fn aim(package: Object) -> (FormId, i32) {
    let target: Object = read(package, TARGET);
    let handle: u32 = read(target, 8);
    assert_eq!(read::<u8>(target, 0), 0);
    (id(things().handles.iter().position(|&known| known == handle).unwrap()), read(target, 0x10))
}

/// Compares what both packages say.
fn compare(ours: &MadePackage, theirs: Object, about: &str) {
    let Content::Older(older) = &ours.content else { unreachable!() };
    let Some(PackageTarget { who: TargetChoice::Reference(Some(who)), value }) = older.target else {
        panic!("{older:?}")
    };
    assert_eq!((who.id, value), aim(theirs), "{about}");
    assert_eq!(read::<i8>(theirs, 0x24), ours.package.kind, "{about}");
    assert_eq!(read::<i32>(theirs, ACTION), ours.action.number(), "{about}");
    let is_created = Flags::IS_CREATED.bits();
    assert_eq!(read::<u32>(theirs, FLAGS) & !is_created, ours.package.flags & !is_created, "{about}");
}

#[test]
#[ignore = "needs the game's executable"]
fn people_come_to_the_player_the_same() {
    const COME: usize = 0x1_40e3_9650;
    const OWN_PACKAGE: usize = 0x1_40e7_2d30;
    const IS_COMMANDED: usize = 0x1_40d8_a610;
    const FOLLOWED: usize = 0xb8;
    let more = stubs! { 0x1_40d8_a610 0x1_40e7_2d30 0x1_40e7_03c0 0x1_40e6_2ec0 0x1_40e7_2b90 };
    let stubs: Vec<_> = more_stubs().into_iter().chain(more.iter().copied()).collect();
    let (mut came, mut stayed) = (0, 0);
    with_worlds(&stubs, 20_000, |game, me, random, _| {
        let kind = (!chance(random, 6))
            .then(|| one_of(random, &[Kind::Wander, Kind::Travel, Kind::Explore, Kind::Follow, Kind::Custom]));
        let action = one_of(random, &[Action::Wander, Action::Travel, Action::Follow]);
        // Behind the last step the game has no list any more.
        let step = random.below(action.step_list().len() as u32 + 1);
        let flags = 6 | random.below(2) << 23 | random.below(2) << 20;
        let (stays, is_forced) = (chance(random, 2), chance(random, 5));
        let [commanded, obeys, talks] = [0; 3].map(|_| chance(random, 8));
        let behavior = random.below(1024);
        let uses_furniture = chance(random, 2);
        let waits = chance(random, 2);

        let given = room(0x20);
        write(given, 0x24, kind.map_or(0, Kind::number));
        write(given, ACTION, action.number());
        write(given, FLAGS, flags);
        write(given, COMBAT_STYLE, 0x88_usize);
        answer(RUNNING_PACKAGE, if kind.is_some() { given } else { 0 });
        let about = room(8);
        write(about, 0x24, behavior);
        answer(OWN_PACKAGE, about);
        answer(IS_COMMANDED, commanded.into());
        answer(USES_FURNITURE, uses_furniture.into());
        write(me.process, 0x34, step);
        write(me.high, 0x570, obeys);
        write(me.high, 0x574, [talks, waits]);
        write(me.process, FOLLOWED, 0_u32);
        call!(game, COME, fn(Object, Object, bool, bool), me.process, me.object, stays, is_forced);

        let calls = calls();
        let put = calls.iter().find(|call| call.function == own::PUT_PACKAGE);
        let occupation = Occupation {
            kind,
            step: action.step_at(step),
            is_with_player: commanded || obeys || talks,
            greets: behavior & 1 != 0 && behavior >> 9 & 1 != 0,
        };
        assert_eq!(put.is_some(), is_forced || occupation.lets_come(), "{occupation:?}");
        let Some(put) = put else {
            stayed += 1;
            return;
        };
        let mut before =
            kind.map(|_| MadePackage::older(FormId(0xff00_0001), Older::new(Kind::Follow).unwrap(), Action::Follow));
        if let Some(before) = &mut before {
            before.package.flags = flags;
        }
        let player = Link::new(id(PLAYER));
        let ours = MadePackage::come_to_player(FormId(0xff00_0002), player, stays, before.as_ref()).unwrap();
        compare(&ours, put.arguments[1], &format!("{occupation:?} {stays}"));
        assert_eq!(read::<Object>(put.arguments[1], COMBAT_STYLE), if kind.is_some() { 0x88 } else { 0 });
        assert_eq!(put.arguments[2] as u8 == 0, waits);
        assert!(calls.iter().any(|call| call.function == LOOK_AT));
        assert_eq!(calls.iter().any(|call| call.function == own::GET_UP), uses_furniture && !stays);
        assert_eq!(read::<u32>(me.process, FOLLOWED), things().handles[PLAYER]);
        came += 1;
    });
    assert!(came > 3000 && stayed > 3000, "{came} {stayed}");
}

#[test]
#[ignore = "needs the game's executable"]
fn people_follow_an_escort_the_same() {
    const FOLLOW_ESCORT: usize = 0x1_40e2_9f90;
    const ADD_FOLLOWER: usize = 0x1_40da_6e40;
    const FOLLOW_RADIUS: usize = 0x10;
    const CHOSEN: usize = 0xbc;
    let more = stubs! { 0x1_40da_6e40 0x1_40e7_01e0 };
    let stubs: Vec<_> = more_stubs().into_iter().chain(more.iter().copied()).collect();
    let mut followed = 0;
    with_worlds(&stubs, 8000, |game, me, random, world| {
        // The one who follows needs a class and a process too.
        let place = random.below(COUNT as u32) as usize;
        let (object, goal) = (things().objects[place], things().objects[2]);
        let is_gone = world.things[place].is_gone;
        let old = [0, 0x300].map(|at| read::<Object>(object, at));
        if place < PEOPLE {
            write(object, 0, read::<Object>(me.object, 0));
            write(object, 0x300, room(0x40));
        }
        write(me.object, 0x300, me.process);
        let escort = package(game, Kind::Escort.number());
        let (radius, distance) = (random.below(900), random.integer_between(0, 900));
        let flags = random.below(u32::MAX) | 6;
        call!(game, 0x1_4072_6850, fn(Object, Object), read(escort, PLACE), goal);
        write(read::<Object>(escort, TARGET), 0x10, distance);
        write(read::<Object>(escort, 0x30), FOLLOW_RADIUS, radius);
        write(escort, FLAGS, flags);
        write(me.process, 0x20, escort);
        write(me.process, CHOSEN, things().handles[place]);
        answer(USES_FURNITURE, 1);
        call!(game, FOLLOW_ESCORT, fn(Object, Object, Object), me.process, me.object, escort);
        write(object, 0, old[0]);
        write(object, 0x300, if place == ME { me.process } else { old[1] });

        let calls = calls();
        let put = calls.iter().find(|call| call.function == own::PUT_PACKAGE);
        assert_eq!(put.is_some(), place < PEOPLE && place != ME && place != PLAYER && !is_gone);
        let Some(put) = put else { return };
        let mut older = Older::new(Kind::Escort).unwrap();
        older.flags = Flags::from_bits_retain(flags);
        let goal = PlaceChoice::Reference(Some(Link::new(id(2))));
        older.place = Some(PackagePlace { at: goal, ..PackagePlace::default() });
        older.target = Some(PackageTarget { who: TargetChoice::Kind(0), value: distance });
        if let Some(Details::Escort { follow_radius, .. }) = older.details_mut() {
            *follow_radius = radius;
        }
        let before = MadePackage::older(FormId(0xff00_0001), older, Action::EscortPerson);
        let ours = MadePackage::follow_escort(FormId(0xff00_0002), Link::new(id(ME)), &before).unwrap();
        let theirs = put.arguments[1];
        compare(&ours, theirs, &format!("{place} {radius} {flags:x}"));
        let Content::Older(older) = &ours.content else { unreachable!() };
        let their_place: Object = read(theirs, PLACE);
        assert_eq!(read::<u32>(their_place, 0xc), older.place.unwrap().radius);
        assert_eq!(read::<u32>(their_place, 0x18), things().handles[2]);
        assert!([KEEP_PACKAGE, ADD_FOLLOWER].iter().all(|&it| calls.iter().any(|call| call.function == it)));
        followed += 1;
    });
    assert!(followed > 2000, "{followed}");
}
