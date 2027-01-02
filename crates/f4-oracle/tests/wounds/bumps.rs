//! Bumping into each other and making way.

use std::{cell::Cell, collections::HashMap};

use f4_core::random::Random;
use f4_gameplay::wounds::{Bump, Deed, Evading, Evasion, Meeting, Site, Sphere, Way};
use f4_oracle::game::game;
use glam::Vec3;

use super::{
    falls::{call, kind, rules},
    game_side::{CLOCK, Patch, at, cast, close, counted, key_at, object, place, prepare, write, zeros},
    stage::{Note, Stage, chance, did, set_stage, stage, vector},
};

/// What the game is asked about somebody who was bumped into.
#[derive(Clone, Copy, Debug, Default)]
struct Scene {
    speed: f32,
    is_ghost: bool,
    makes_way: bool,
    has_complaint: bool,
    nearest: Option<Vec3>,
    /// Somewhere with room, if it is asked for with these.
    room: Option<Vec3>,
    asked_reach: f32,
    asked_radius: f32,
    asked_from: Vec3,
    /// The player's sphere, as the game adds it.
    avoided: Option<(Vec3, f32, f32)>,
    is_walking: bool,
    walked: Option<f32>,
    is_held_by_idle: bool,
    can_strafe: bool,
    radius: f32,
    player_radius: f32,
    has_bumper: bool,
    is_on_way: bool,
}

thread_local! {
    static SCENE: Cell<Scene> = const { Cell::new(Scene {
        speed: 0.0, is_ghost: false, makes_way: false, has_complaint: false, nearest: None, room: None, asked_reach: 0.0,
        asked_radius: 0.0, asked_from: Vec3::ZERO, avoided: None, is_walking: false, walked: None,
        is_held_by_idle: false, can_strafe: false, radius: 0.0, player_radius: 0.0, has_bumper: false,
        is_on_way: false,
    }) };
    static BUMPER: Cell<usize> = const { Cell::new(0) };
}

fn change(action: impl FnOnce(&mut Scene)) {
    let mut scene = SCENE.get();
    action(&mut scene);
    SCENE.set(scene);
}

extern "win64" fn interface(_: usize, name: usize) -> usize {
    const SPEED: usize = 0x1_4659_4b18;
    const WAY: usize = 0x1_4659_48e0;
    thread_local! {
        static SPEEDS: usize = object(0x20, &[(0x8, speed as _)]);
        static WAYS: usize = object(0x20, &[(0x18, place_on_way as _), (0x38, way_found as _)]);
    }
    match name {
        SPEED => SPEEDS.with(|speeds| *speeds),
        WAY => WAYS.with(|ways| *ways),
        _ => 0,
    }
}

extern "win64" fn speed(_: usize) -> f32 {
    SCENE.get().speed
}

extern "win64" fn way_found(_: usize, to: &mut usize) -> bool {
    // A way that nobody frees.
    thread_local!(static FOUND: usize = counted(0x40));
    *to = FOUND.with(|found| *found);
    SCENE.get().walked.is_some()
}

extern "win64" fn place_on_way(_: usize) -> f32 {
    3.0
}

/// The one who moves somebody. It has an interface that says how fast they are, and one for the way that they follow.
pub fn movement() -> usize {
    object(0x20, &[(0x18, interface as _)])
}

/// How much room somebody needs. The first is the state of who is asked.
pub extern "win64" fn room(state: usize) -> f32 {
    let scene = SCENE.get();
    if state == cast().actor + place::STATE { scene.radius } else { scene.player_radius }
}

pub extern "win64" fn begin_package(_: usize, package: usize, interrupts: bool, is_made: bool, _: bool) {
    assert!(is_made);
    // SAFETY: the package of the test.
    assert_eq!(unsafe { at::<u32>(package + 0x20) } & 6, 6);
    did(Deed::MakeWay { bumper: key_at(BUMPER.get()).expect("somebody"), interrupts });
}

crate::stand_ins! { meeting:
    0x1_40d7_3f50 is_ghost(_actor: usize) -> bool { SCENE.get().is_ghost }
    0x1_40e7_2bb0 run_once(_process: usize) -> usize {
        // A package has its type there.
        thread_local!(static PACKAGE: usize = zeros(0x40));
        if !SCENE.get().makes_way {
            return 0;
        }
        let package = PACKAGE.with(|package| *package);
        // SAFETY: the memory is that large.
        unsafe { write(package + 0x24, 0x20u8) };
        package
    }
    0x1_40da_eda0 halt(_actor: usize, _: f32) { did(Deed::Halt); }
    0x1_4071_7660 create_package(kind: u32) -> usize {
        assert_eq!(kind, 0x20);
        let package = zeros(0x80);
        // SAFETY: the memory is that large.
        unsafe { write(package + 0x40, zeros(0x40)) };
        package
    }
    0x1_4072_64f0 make_location(_place: usize) {}
    0x1_4072_6850 set_place(_place: usize, actor: usize) { assert_eq!(actor, cast().actor); }
    0x1_4071_86e0 set_package_place(_package: usize, _place: usize) {}
    0x1_4072_9200 make_target(_target: usize) {}
    0x1_4071_8a60 set_package_target(_package: usize, _target: usize) {}
    0x1_4072_9620 set_target_kind(_target: usize, _kind: u32) {}
    0x1_4072_96a0 set_target(_target: usize, who: usize) { BUMPER.set(who); }
    0x1_4071_c830 find_procedure(_package: usize, _: usize) {}
    0x1_4071_79d0 copy_flags(_package: usize, _from: usize) {}
    0x1_4072_93e0 free_target(_target: usize) {}
    0x1_4072_65f0 free_location(_place: usize) {}
    0x1_40e3_5d50 choose_idle(_process: usize, chooses: bool) { assert!(chooses); did(Deed::ChooseIdle); }
    0x1_40e3_5510 play_bumped(_process: usize, _actor: usize, which: u32) { assert_eq!(which, 0x51); did(Deed::PlayBumped); }
    0x1_407f_a8e0 topic(_story: usize) -> usize { usize::from(SCENE.get().has_complaint) }
    0x1_40e3_a4d0 complain(_process: usize, _actor: usize, _: u32, _: u32, whom: usize) {
        did(Deed::Complain(key_at(whom).expect("somebody")));
    }
    0x1_40e4_7550 ignore_deed(_process: usize, _: u32) { did(Deed::IgnorePlayerDeed); }
}

/// Where the game has the place in a request for a way, how far it flees, and what it keeps away from.
mod request {
    pub const GOAL: usize = 0x58;
    pub const FLEES: usize = 0x140;
    pub const AVOIDS: usize = 0x98;
    /// The table of a request to flee.
    pub const FLEE_SIZE: usize = 0x148;
}

crate::stand_ins! { ways:
    0x1_4000_ab60 resolve(_handle: usize, to: &mut usize) -> bool {
        *to = if SCENE.get().has_bumper { cast().other } else { 0 };
        *to != 0
    }
    0x1_40e6_fe70 find_target(_process: usize, _actor: usize) {}
    0x1_40da_e8e0 current_way(_actor: usize, to: &mut usize) { *to = CURRENT.get(); }
    0x1_4076_8700 place_at(_pathing: usize, to: usize, point: &[f32; 3], _actor: usize) -> usize {
        // SAFETY: a place for somebody to be begins with the point.
        unsafe { write(to, [0u8; 0x30]); write(to, *point); }
        ASKED_PLACE.set(Vec3::from_array(*point));
        to
    }
    0x1_4076_8570 place_of(_pathing: usize, to: usize, _actor: usize) -> usize {
        // SAFETY: as above.
        unsafe { write(to, [0u8; 0x30]) };
        to
    }
    0x1_40d7_1b70 abilities(_actor: usize) -> u8 { 0 }
    0x1_4248_c5c0 filter(filter: usize, _abilities: u8, _: f32, reach: f32) -> usize { assert_eq!(reach, 64.0); filter }
    0x1_4248_9fb0 nearest(place: usize, _filter: usize) -> bool {
        let found = SCENE.get().nearest;
        if let Some(found) = found {
            // SAFETY: as above.
            unsafe { write(place, found.to_array()) };
        }
        found.is_some()
    }
    0x1_4076_caf0 make_crowd(_crowd: usize, _list: usize, _actor: usize, _: f32) {}
    0x1_4002_4370 rides(_actor: usize) -> bool { false }
    0x1_4076_d570 add_sphere(_list: usize, center: &[f32; 3], radius: f32, cost: f32) -> u32 {
        change(|scene| scene.avoided = Some((Vec3::from_array(*center), radius, cost)));
        0
    }
    0x1_4248_8da0 make_place(to: usize) -> usize {
        // SAFETY: as above.
        unsafe { write(to, [0u8; 0x30]) };
        to
    }
    0x1_4248_91f0 copy_place(to: usize, from: usize) -> usize {
        // SAFETY: as above.
        unsafe { write(to, at::<[u8; 0x28]>(from)) };
        to
    }
    0x1_4248_91c0 free_place(_place: usize) {}
    0x1_4078_5810 make_search(_search: usize) {}
    0x1_4078_58b0 free_search(_search: usize) {}
    0x1_4078_58f0 find_room(_search: usize, from: &[f32; 3], reach: f32, radius: f32, to: usize) -> bool {
        change(|scene| {
            scene.asked_from = Vec3::from_array(*from);
            (scene.asked_reach, scene.asked_radius) = (reach, radius);
        });
        let found = SCENE.get().room;
        if let Some(found) = found {
            // SAFETY: as above.
            unsafe { write(to, found.to_array()) };
        }
        found.is_some()
    }
    0x1_40d8_66a0 height(_actor: usize) -> f32 { 120.0 }
    0x1_40d8_6820 float_height(_actor: usize) -> f32 { 0.0 }
    0x1_40d8_6500 path_radius(_actor: usize) -> f32 { 30.0 }
    0x1_40da_f470 walk(_actor: usize, to: &mut usize) { *to = 0; }
    0x1_40da_e310 follow(_actor: usize, way: *const usize) {
        // SAFETY: the game gives a counted pointer to the request, which has these places. Only one that flees goes on
        // behind the others.
        let way = unsafe {
            let way = *way;
            let flees = at::<u8>(way + 0x82) & 2 != 0;
            let spheres: usize = at(way + request::AVOIDS);
            let count: u32 = at(spheres + 0x10);
            assert_eq!(count, 1);
            let sphere: [f32; 9] = at(at::<usize>(spheres));
            Way {
                goal: Vec3::from_array(at(way + request::GOAL)),
                flees: flees.then(|| at(way + request::FLEES)),
                avoids: Sphere { center: Vec3::from_slice(&sphere[..3]), radius: sphere[6], cost: sphere[7] },
            }
        };
        did(Deed::Follow(way));
    }
    0x1_424c_ba60 can_strafe(_state: usize) -> bool { SCENE.get().can_strafe }
    0x1_40da_fb70 keep_looking(_actor: usize, _heading: f32) { did(Deed::KeepLooking); }
    0x1_40da_f800 is_walking(_actor: usize) -> bool { SCENE.get().is_walking }
    0x1_40da_dbf0 mover(_actor: usize) -> *const usize {
        thread_local!(static MOVER: usize = movement());
        MOVER.with(std::ptr::from_ref)
    }
    0x1_4249_ca00 is_valid(_way: usize) -> bool { true }
    0x1_4249_d410 length(_way: usize, from: f32, _to: f32) -> f32 {
        assert_eq!(from, 0.0);
        SCENE.get().walked.expect("a way")
    }
    0x1_40d7_1da0 is_held(_actor: usize) -> bool { SCENE.get().is_held_by_idle }
    0x1_40db_86e0 is_moving(_actor: usize) -> bool { false }
    0x1_40e3_58c0 stop_idle(_process: usize, _actor: usize, _: bool, _: bool) { did(Deed::StopIdle); }
    0x1_40e2_a800 next_step(_process: usize, _actor: usize, steps: u32) { assert_eq!(steps, 1); did(Deed::NextStep); }
    0x1_40da_e940 turn_to(_actor: usize, place: &[f32; 3], within: f32) {
        did(Deed::TurnTo { place: Vec3::from_array(*place), within });
    }
}

thread_local! {
    static CURRENT: Cell<usize> = const { Cell::new(0) };
    static ASKED_PLACE: Cell<Vec3> = const { Cell::new(Vec3::ZERO) };
}

fn random_bump(mine: &mut Stage, random: &mut Random) {
    if let Some(known) = &mut mine.wounds.close {
        known.bump = [None, Some(Bump::Small), Some(Bump::Large)][random.below(3) as usize];
        known.pushed_since = (!chance(random, 3)).then(|| random.between(0.0, 20.0));
        known.waits_since = (!chance(random, 3)).then(|| random.between(0.0, 20.0));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_react_to_bumps_the_same() {
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    let _more = Patch::new(&mut game, &meeting());
    let mut random = Random::new(21);
    let mut seen = HashMap::<String, usize>::new();
    for case in 0..30_000u32 {
        let current = rules(&game, if case % 3 == 0 { 0 } else { case / 50 + 1 });
        let mut mine = Stage::random(&mut random);
        random_bump(&mut mine, &mut random);
        let scene = Scene {
            speed: random.between(0.0, 10.0),
            is_ghost: chance(&mut random, 8),
            makes_way: chance(&mut random, 8),
            has_complaint: chance(&mut random, 2),
            ..Scene::default()
        };
        SCENE.set(scene);
        cast.set(&game, &mine);
        let before = mine.clone();
        set_stage(before.clone());
        let now = random.between(10.0, 30.0);
        // SAFETY: a number of the game.
        unsafe { *game.global::<f32>(CLOCK) = now };
        let meeting = Meeting {
            bumper: mine.keys[1],
            now,
            speed: scene.speed,
            is_ghost: scene.is_ghost,
            makes_way: scene.makes_way,
            has_complaint: scene.has_complaint,
        };
        let (is_brushed, is_large, is_working) =
            (chance(&mut random, 2), chance(&mut random, 2), chance(&mut random, 3));
        let (actor, process, other) = (cast.actor, cast.process, cast.other);
        if !is_brushed {
            call!(game, 0x1_40d8_0dc0, fn(usize, usize, bool, bool), actor, other, is_large, is_working);
        } else if mine.body.thinks {
            call!(game, 0x1_40e4_4810, fn(usize, usize, usize), process, actor, other);
        }
        let bump = if is_large { Bump::Large } else { Bump::Small };
        mine.hurt(&current, |hurt| {
            if is_brushed { hurt.be_brushed(&meeting) } else { hurt.be_bumped(&meeting, bump, is_working) }
        });
        let about = || format!("case {case}: {meeting:?} {is_brushed} {is_large} {is_working}\n{before:#?}");
        assert_eq!(stage(|stage| stage.notes.clone()), mine.notes, "{}", about());
        cast.compare(&mine, about);
        for note in &mine.notes {
            *seen.entry(kind(note)).or_default() += 1;
        }

        // The small functions that others use.
        if mine.body.thinks {
            let theirs = call!(game, 0x1_40e4_48b0, fn(usize) -> i32, process);
            let bump = mine.wounds.close.and_then(|known| known.bump);
            assert_eq!(theirs, bump.map_or(-1, |bump| bump as i32));
            call!(game, 0x1_40e4_4890, fn(usize, i32), process, 1);
            call!(game, 0x1_40e4_8540, fn(usize), process);
            if let Some(known) = &mut mine.wounds.close {
                known.bump = Some(Bump::Large);
                known.pushed_since = None;
            }
            cast.compare(&mine, || format!("case {case}, after"));
        }
    }
    assert!(seen.len() == 7 && seen.values().all(|count| *count > 500), "{seen:?}");
}

/// Our side of what the game asks about places.
struct Ground(Scene, Cell<Option<(Vec3, f32, f32)>>, Cell<Vec3>);

impl Site for Ground {
    fn nearest(&self, place: Vec3) -> Option<Vec3> {
        self.2.set(place);
        self.0.nearest
    }

    fn room(&self, place: Vec3, reach: f32, radius: f32, avoided: &[Sphere]) -> Option<Vec3> {
        let theirs = SCENE.get();
        // The place is where the game has it, or a little off if its own square root made it.
        assert!(place.abs_diff_eq(theirs.asked_from, 1e-3), "{place} {}", theirs.asked_from);
        assert_eq!((reach, radius), (theirs.asked_reach, theirs.asked_radius));
        let [player] = avoided else { panic!("{avoided:?}") };
        self.1.set(Some((player.center, player.radius, player.cost)));
        self.0.room
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_make_way_the_same() {
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    let _meeting = Patch::new(&mut game, &meeting());
    let _ways = Patch::new(&mut game, &ways());
    // SAFETY: nobody else is near in the game, and the player is somewhere.
    unsafe {
        *game.global::<usize>(0x1_458c_ee98) = zeros(0x200);
        write(cast.player + place::CELL, cast.cell);
    }
    let mut random = Random::new(66);
    let (mut seen, mut ends) = (HashMap::<String, usize>::new(), [0usize; 3]);
    for case in 0..30_000u32 {
        let current = rules(&game, if case % 3 == 0 { 0 } else { case / 50 + 1 });
        let mut mine = Stage::random(&mut random);
        mine.body.thinks = true;
        // The game does this only for those at whom it looks most closely.
        let close = mine.wounds.close.unwrap_or_default();
        mine.wounds.close = Some(close);
        mine.wounds.near = Some(mine.wounds.near.unwrap_or_default());
        random_bump(&mut mine, &mut random);
        let (position, bumper, player) =
            (vector(&mut random, 500.0), vector(&mut random, 500.0), vector(&mut random, 500.0));
        let near = |random: &mut Random| position + vector(random, 200.0);
        let scene = Scene {
            nearest: (!chance(&mut random, 4)).then(|| near(&mut random)),
            room: (!chance(&mut random, 4)).then(|| near(&mut random)),
            is_walking: !chance(&mut random, 3),
            walked: chance(&mut random, 2).then(|| random.between(0.0, 900.0)),
            is_held_by_idle: chance(&mut random, 2),
            can_strafe: chance(&mut random, 2),
            radius: random.between(5.0, 60.0),
            player_radius: random.between(5.0, 60.0),
            has_bumper: !chance(&mut random, 5),
            is_on_way: chance(&mut random, 2),
            ..Scene::default()
        };
        SCENE.set(scene);
        cast.set(&game, &mine);
        let before = mine.clone();
        set_stage(before.clone());
        let now = random.between(0.0, 40.0);
        let chooses_idle = chance(&mut random, 4);
        let own = object(request::FLEE_SIZE, &[]);
        CURRENT.set(if scene.is_on_way { own } else { 0 });
        // SAFETY: the places of the original's fields.
        unsafe {
            *game.global::<f32>(CLOCK) = now;
            write(cast.actor + place::POSITION, position.to_array());
            write(cast.other + place::POSITION, bumper.to_array());
            write(cast.player + place::POSITION, player.to_array());
            write(cast.close + close::WAY, own);
            write(cast.close + close::CHOOSES_IDLE, chooses_idle);
        }
        call!(game, 0x1_40e5_bbe0, fn(usize, usize), cast.process, cast.actor);

        let ground = Ground(scene, Cell::new(None), Cell::new(Vec3::ZERO));
        let evading = Evading {
            now,
            position,
            radius: scene.radius,
            bumper: scene.has_bumper.then_some(bumper),
            is_on_way: scene.is_on_way,
            chooses_idle,
            is_walking: scene.is_walking,
            walked: scene.walked,
            is_held_by_idle: scene.is_held_by_idle,
            can_strafe: scene.can_strafe,
            crowd: &[],
            player: Some((player, scene.player_radius)),
        };
        let does = mine.hurt(&current, |hurt| hurt.evade(&evading, &ground));
        ends[does as usize] += 1;
        let about = || format!("case {case}: {evading:#?} {scene:#?}\n{before:#?}\n{:?}", current.bumps);
        if does == Evasion::Begins {
            assert_eq!(SCENE.get().avoided, ground.1.get(), "{}", about());
            assert!(ground.2.get().abs_diff_eq(ASKED_PLACE.get(), 1e-3), "{}", about());
        }
        let notes = stage(|stage| stage.notes.clone());
        let same = |theirs: &Note, ours: &Note| match (theirs, ours) {
            // A goal that is no place of the game comes from its own square root.
            (Note::Did(Deed::Follow(theirs)), Note::Did(Deed::Follow(ours))) => {
                theirs.goal.abs_diff_eq(ours.goal, 1e-3) && theirs.flees == ours.flees && theirs.avoids == ours.avoids
            }
            _ => theirs == ours,
        };
        let is_same = notes.len() == mine.notes.len() && notes.iter().zip(&mine.notes).all(|(a, b)| same(a, b));
        assert!(is_same, "the game: {notes:?}\nours: {:?}\n{}", mine.notes, about());
        cast.compare(&mine, about);
        for note in &mine.notes {
            *seen.entry(kind(note)).or_default() += 1;
        }
    }
    assert!(ends.iter().all(|count| *count > 1_000), "{ends:?}");
    assert!(seen.len() >= 7, "{seen:?}");
}
