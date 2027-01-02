//! Whether something is between somebody and their target.

use std::cell::{Cell, RefCell};

use f4_core::random::Random;
use f4_gameplay::wounds::sight::{Aim, Look, Obstacle, SightRules};
use f4_oracle::game::game;
use glam::Vec3;

use super::{
    falls::call,
    game_side::{Patch, at, cast, object, place, prepare, write, zeros},
    stage::{Stage, chance, set_stage, vector},
};

/// Something between two places, as physics of the game has it.
#[derive(Clone, Copy, Debug)]
struct Thing {
    part: f32,
    /// Whose it is: nobody's, the target's, somebody's, or that of a thing.
    owner: Owner,
    is_trigger: bool,
    has_model: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Owner {
    Nobody,
    Target,
    Person,
    Object,
}

thread_local! {
    /// What is found one look after the other, and how often the game has looked.
    static FOUND: RefCell<Vec<Vec<Thing>>> = const { RefCell::new(Vec::new()) };
    static LOOKS: RefCell<Vec<[Vec3; 2]>> = const { RefCell::new(Vec::new()) };
    static IS_STRICT: Cell<bool> = const { Cell::new(false) };
    static ASIDE: Cell<Vec3> = const { Cell::new(Vec3::ZERO) };
    static EYES: Cell<Vec3> = const { Cell::new(Vec3::ZERO) };
    static COMMAND: Cell<usize> = const { Cell::new(0) };
    static MUZZLE: Cell<usize> = const { Cell::new(0) };
    static BOUNDS: Cell<Option<[Vec3; 2]>> = const { Cell::new(None) };
    static HIT: Cell<usize> = const { Cell::new(0) };
}

/// Addresses that stand for models, and say by themselves which of the last things they belong to.
const MODELS: usize = 0x1000;

fn last(model: usize) -> Thing {
    FOUND.with_borrow(|found| found[LOOKS.with_borrow(Vec::len) - 1][model - MODELS])
}

/// Meters in a game unit, as the game has it.
fn scale() -> f32 {
    // SAFETY: a number of the game.
    unsafe { at(0x1_45ac_701c) }
}

crate::stand_ins! { looking:
    0x1_40dc_a9d0 aside(to: &mut [f32; 3], _actor: usize, _target: usize, _angle: f32) { *to = ASIDE.get().to_array(); }
    0x1_40e7_8520 head(_process: usize) -> usize { cast().bones[1] }
    0x1_4005_8c10 has_loaded(_actor: usize, _: u32) -> bool { false }
    0x1_4124_e7f0 is_strict(_camera: usize, state: u32) -> bool { assert_eq!(state, 12); IS_STRICT.get() }
    0x1_41d8_9040 find_layer(_filter: usize, _name: usize, to: &mut u32) -> bool { *to = 40; true }
    0x1_41d7_0640 pick(_world: usize, ray: usize) -> bool {
        // SAFETY: a `bhkPickData` has its start, its way with a fourth number, and what collects the hits there.
        unsafe {
            let start: [f32; 3] = at(ray + 0x20);
            let way: [f32; 4] = at(ray + 0x30);
            let [start, way] = [Vec3::from_array(start), Vec3::from_slice(&way) * way[3]].map(|it| it / scale());
            LOOKS.with_borrow_mut(|looks| looks.push([start, start + way]));
            let hits = FOUND.with_borrow(|found| found[LOOKS.with_borrow(Vec::len) - 1].len());
            let collector: usize = at(ray + 0xd0);
            let list = zeros(hits.max(1) * 0x60);
            for hit in 0..hits {
                write(list + hit * 0x60 + 0x40, hit as u32);
            }
            write(collector + 0x20, list);
            write(collector + 0x28, hits as u32);
            // Nobody frees a list with this.
            write(collector + 0x2c, 0x8000_0000u32);
        }
        true
    }
    0x1_41d7_2d40 model_of(_ray: usize, hit: usize) -> usize {
        // SAFETY: the list that `pick` has made.
        let model = MODELS + unsafe { at::<u32>(hit + 0x40) } as usize;
        HIT.set(model);
        if last(model).has_model { model } else { 0 }
    }
    0x1_4040_8580 owner(model: usize) -> usize {
        if model == 0 { return 0; }
        match last(model).owner {
            Owner::Nobody => 0,
            Owner::Target => cast().other,
            Owner::Person => cast().actor,
            Owner::Object => THING.with(|thing| *thing),
        }
    }
    0x1_41d7_3090 is_trigger(_ray: usize, _hit: usize) -> bool { last(HIT.get()).is_trigger }
    0x1_41d7_3040 part(_ray: usize, _hit: usize) -> f32 { last(HIT.get()).part }
    0x1_40fe_2340 command(_vats: usize, to: &mut usize) -> bool { *to = COMMAND.get(); *to != 0 }
    0x1_402b_fcd0 release(_command: usize) {}
    0x1_40d9_79b0 muzzle(_actor: usize, _: u32) -> usize { MUZZLE.get() }
    0x1_41d7_f370 body(_node: usize) -> usize { usize::from(BOUNDS.get().is_some()) }
    0x1_41d8_10c0 bounds(_body: usize, to: &mut [[f32; 4]; 2]) {
        *to = BOUNDS.get().expect("bounds").map(|corner| (corner * scale()).extend(0.0).to_array());
    }
}

thread_local!(static THING: usize = {
    // Something that is no person, and that nobody frees.
    let thing = zeros(0x100);
    // SAFETY: a reference counts there, and its kind is beside it.
    unsafe { write(thing + place::COUNT, 1_000_000u32); write(thing + 0x1a, 0x40u8) };
    thing
});

extern "win64" fn eyes(_: usize, to: &mut [f32; 3]) -> *const [f32; 3] {
    *to = EYES.get().to_array();
    to
}

extern "win64" fn is_seen_from_outside(_: usize) -> bool {
    !IS_OWN_VIEW.get()
}

thread_local!(static IS_OWN_VIEW: Cell<bool> = const { Cell::new(false) });

/// Lets the actor of the game say where their eyes are.
fn open_eyes() {
    // SAFETY: the actor has a table of its own.
    unsafe {
        let table: usize = at(cast().actor);
        write(table + 0x3d8, eyes as *const std::ffi::c_void);
        let table: usize = at(cast().player);
        write(table + 0x470, is_seen_from_outside as *const std::ffi::c_void);
        write(cast().player + place::CELL, cast().cell);
    }
}

fn random_things(random: &mut Random) -> Vec<Thing> {
    let count = if chance(random, 2) { 0 } else { random.below(4) };
    (0..count)
        .map(|_| Thing {
            part: random.unit(),
            owner: [Owner::Nobody, Owner::Target, Owner::Person, Owner::Object][random.below(4) as usize],
            is_trigger: chance(random, 4),
            has_model: !chance(random, 6),
        })
        .collect()
}

#[test]
#[ignore = "needs the game's executable"]
fn cameras_see_targets_from_the_same_places() {
    /// Where a node has its place in the world.
    const PLACE: usize = 0xa0;
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    let _more = Patch::new(&mut game, &looking());
    open_eyes();
    let mut random = Random::new(14);
    let mut results = [0; 3];
    for case in 0..20_000u32 {
        let rules: SightRules = game.settings(if case % 2 == 0 { 0 } else { case });
        // With more steps than this, the list of what is found ends.
        if rules.steps > 20.0 {
            continue;
        }
        let mut mine = Stage::random(&mut random);
        mine.body.has_model = true;
        mine.body.thinks = true;
        cast.set(&game, &mine);
        set_stage(mine.clone());
        let found: Vec<_> = (0..50).map(|_| random_things(&mut random)).collect();
        let look = Look {
            eyes: vector(&mut random, 900.0),
            aside: vector(&mut random, 1.0).normalize(),
            target: vector(&mut random, 900.0),
            is_strict: chance(&mut random, 3),
        };
        FOUND.set(found.clone());
        LOOKS.take();
        IS_STRICT.set(look.is_strict);
        ASIDE.set(look.aside);
        EYES.set(look.eyes);
        // SAFETY: the other one has a process of their own, whose head is that of the test.
        unsafe {
            write(cast.other + place::PROCESS, cast.process);
            write(cast.bones[1] + PLACE, look.target.to_array());
        }
        let theirs = call!(game, 0x1_40da_7b00, fn(usize, usize, f32) -> f32, cast.actor, cast.other, 0.0);
        let looks = RefCell::new(Vec::new());
        let ours = look.farthest(&rules, |from, to| {
            let things = found[looks.borrow().len()].clone();
            looks.borrow_mut().push([from, to]);
            let counts = |thing: &Thing| thing.has_model && !thing.is_trigger && thing.owner != Owner::Target;
            let obstacle = |thing: Thing| Obstacle { part: thing.part, is_person: thing.owner == Owner::Person };
            things.into_iter().filter(counts).map(obstacle)
        });
        assert_eq!(theirs, ours, "case {case}: {look:?} {rules:?}");
        let looks = looks.take();
        let theirs = LOOKS.take();
        assert_eq!(theirs.len(), looks.len(), "case {case}: {look:?}");
        for (theirs, ours) in theirs.iter().flatten().zip(looks.iter().flatten()) {
            // Places go to meters and back.
            assert!(theirs.abs_diff_eq(*ours, 0.01), "{theirs} {ours}");
        }
        results[if ours == 0.0 { 0 } else { 1 + usize::from(look.is_strict) }] += 1;
    }
    // SAFETY: as it was.
    unsafe { write(cast.other + place::PROCESS, 0usize) };
    assert!(results.iter().all(|count| *count > 1_000), "{results:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn shots_reach_the_same_targets() {
    const PLACE: usize = 0xa0;
    /// Where a command has what it is aimed at.
    const AIMED_AT: usize = 0x10;
    /// How far the game moves the world for the player's own view.
    const VIEW_OFFSET: usize = 0x1_45c0_8e30;
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    let _more = Patch::new(&mut game, &looking());
    open_eyes();
    let mut random = Random::new(15);
    let (command, muzzle) = (zeros(0x200), object(0x200, &[]));
    COMMAND.set(command);
    let mut results = [0; 2];
    for case in 0..10_000u32 {
        let mut mine = Stage::random(&mut random);
        mine.body.has_model = true;
        cast.set(&game, &mine);
        set_stage(mine.clone());
        let offset = vector(&mut random, 50.0);
        IS_OWN_VIEW.set(chance(&mut random, 2));
        let corners = [vector(&mut random, 900.0), vector(&mut random, 900.0)];
        let aim = Aim {
            muzzle: chance(&mut random, 2).then(|| vector(&mut random, 900.0)),
            eyes: vector(&mut random, 900.0),
            view_offset: if mine.body.is_player && IS_OWN_VIEW.get() { offset } else { Vec3::ZERO },
            bone: vector(&mut random, 900.0),
            bounds: chance(&mut random, 2).then_some(corners),
        };
        EYES.set(aim.eyes);
        BOUNDS.set(aim.bounds);
        MUZZLE.set(if aim.muzzle.is_some() { muzzle } else { 0 });
        let found = random_things(&mut random);
        FOUND.set(vec![found.clone()]);
        LOOKS.take();
        // SAFETY: nodes have their places there, and the command what it is aimed at.
        unsafe {
            write(muzzle + PLACE, aim.muzzle.unwrap_or_default().to_array());
            write(cast.bones[3] + PLACE, aim.bone.to_array());
            write(command + AIMED_AT, cast.bones[3]);
            write(VIEW_OFFSET, offset.extend(0.0).to_array());
        }
        let theirs = call!(game, 0x1_40da_8330, fn(usize, usize) -> bool, cast.actor, cast.other);
        let looked = Cell::new([Vec3::ZERO; 2]);
        let ours = aim.is_free(|from, to| {
            looked.set([from, to]);
            found.first().filter(|thing| thing.has_model).map(|thing| thing.owner == Owner::Target)
        });
        assert_eq!(theirs, ours, "case {case}: {aim:?} {found:?}");
        let [way] = LOOKS.take()[..] else { panic!("one look") };
        for (theirs, ours) in way.iter().zip(looked.get()) {
            assert!(theirs.abs_diff_eq(ours, 0.01), "{theirs} {ours}: {aim:?}");
        }
        results[usize::from(ours)] += 1;
    }
    assert!(results.iter().all(|count| *count > 1_000), "{results:?}");
}
