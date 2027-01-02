//! What others ask about settlements.

use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{Mutex, PoisonError},
};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::FormId;
use f4_gameplay::settlement::{
    building::SizeLimits,
    questions::{Shortage, count_built, nearest_workbench, size_of},
    resources::{Missing, Supply},
    session::{Refusal, Session},
};
use glam::Vec3;

use crate::{
    original::{
        Object, POSITION, Value, actor_value, call, id_of, known, known_form, make_thing, read, room, world, write,
    },
    stage::{THING, WORKSHOP, alone, build_at, link, rarely, with_all},
};

/// Who is in the area of which workbench.
static INSIDE: Mutex<Vec<Object>> = Mutex::new(Vec::new());

extern "win64" fn is_inside(workbench: Object, _: Object) -> bool {
    INSIDE.lock().unwrap_or_else(PoisonError::into_inner).contains(&workbench)
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_workbench_is_nearest() {
    /// What the search of the game does with each reference.
    const LOOK_AT: usize = 0x1_4021_2e10;
    let mut game = alone();
    for seed in 1..=2_000 {
        let mut random = Random::new(seed);
        world().keywords.clear();
        let mut place = || Vec3::from_array([(); 3].map(|()| random.below(7) as f32 * 100.0));
        let from = place();
        let places = [(); 5].map(|()| place());
        let player = make_thing(&game, THING, 0);
        let mut workbenches = Vec::new();
        let mut things = Vec::new();
        let mut inside = Vec::new();
        for (id, place) in (WORKSHOP.0..).map(FormId).zip(places) {
            let thing = make_thing(&game, id, 0);
            write(thing, POSITION, place.to_array());
            let is_inside = random.below(3) != 0;
            if is_inside {
                inside.push(thing);
            }
            if random.below(4) != 0 {
                world().keywords.insert((thing, known_form(known::WORKSHOP)));
                workbenches.push((id, place, is_inside));
            }
            things.push(thing);
        }
        *INSIDE.lock().unwrap_or_else(PoisonError::into_inner) = inside;
        let (origin, closest, mut found) = (from.to_array(), f32::MAX, 0_usize);
        let search: [Object; 4] = [
            (&raw const origin).expose_provenance(),
            (&raw const closest).expose_provenance(),
            player,
            (&raw mut found).expose_provenance(),
        ];
        with_all(&mut game, &[(0x1_401f_4960, is_inside as *const c_void)], |game| {
            for thing in &things {
                call!(game, LOOK_AT, fn(&[Object; 4], Object) -> u32, &search, *thing);
            }
        });
        let theirs = (found != 0).then(|| id_of(found));
        assert_eq!(nearest_workbench(from, workbenches), theirs, "{seed}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_things_are_missing() {
    const BEDS: usize = 0x1_401e_ec30;
    const RATINGS: [(usize, usize); 3] = [
        (known::MISSING_FOOD, 0x1_401e_eb10),
        (known::MISSING_WATER, 0x1_401e_eb70),
        (known::MISSING_SAFETY, 0x1_401e_ebd0),
    ];
    static HAS_BEDS: Mutex<bool> = Mutex::new(false);
    extern "win64" fn has_beds(_: Object) -> bool {
        *HAS_BEDS.lock().unwrap()
    }
    let mut game = alone();
    let values = game.actor_values();
    for ((place, _), value) in RATINGS.iter().zip(&values) {
        write(*place, 0, value.address);
    }
    for seed in 1..=500 {
        let mut random = Random::new(seed);
        let workbench = make_thing(&game, WORKSHOP, 0);
        let missing = [(); 3].map(|()| random.below(5) as f32 - 2.0);
        for ((place, _), number) in RATINGS.iter().zip(missing) {
            let value = Value { rest: number, ..Value::default() };
            world().values.insert((workbench, known_form(*place)), value);
        }
        let supply = Supply { population: 3.0, beds: random.below(6) as f32, ..Supply::default() };
        *HAS_BEDS.lock().unwrap() = supply.has_enough_beds();
        let mut theirs = Vec::new();
        with_all(&mut game, &[(0x1_4021_01a0, has_beds as *const c_void)], |game| {
            let addresses = RATINGS.map(|(_, address)| address).into_iter().chain([BEDS]);
            theirs = addresses.map(|address| call!(game, address, fn(Object) -> i32, workbench) < 0).collect();
        });
        let [food, water, safety] = missing;
        let Shortage { food, water, safety, beds } = Shortage::new(&Missing { food, water, safety }, &supply);
        assert_eq!(vec![food, water, safety, beds], theirs, "{missing:?} {supply:?}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn as_many_stand_there() {
    let game = alone();
    let bases: Vec<_> = (0..4_u32)
        .map(|number| {
            let base = game.create_form(Tag(*b"ACTI")).unwrap().address;
            write(base, 0x14, 0xff00_1000 + number);
            base
        })
        .collect();
    for seed in 1..=300 {
        let mut random = Random::new(seed);
        let workbench = make_thing(&game, WORKSHOP, bases[0]);
        build_at(&game, workbench);
        let mut ours = Vec::new();
        for number in 0..random.below(20) {
            let base = bases[random.below(4) as usize];
            let thing = make_thing(&game, FormId(THING.0 + number), base);
            if !rarely(&mut random, 4) {
                link(&game, thing, workbench, known_form(known::ITEM));
                ours.push(id_of(base));
            }
        }
        for base in &bases {
            let theirs = call!(game, 0x1_401e_f130, fn(Object) -> u32, *base);
            assert_eq!(count_built(id_of(*base), ours.iter().copied()), theirs, "{seed}");
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn settlements_have_the_same_size() {
    /// The actor values of a workbench, by where the game's table has each: the most and what is there, of triangles and
    /// of how often something is drawn.
    const VALUES: [usize; 4] = [0x3c8, 0x3d0, 0x3d8, 0x3e0];
    /// Where the game keeps the same while the player builds.
    const SIZES: [usize; 4] = [0x1_458d_fe2c, 0x1_458d_fdc4, 0x1_458d_f620, 0x1_458d_f61c];
    let game = alone();
    for seed in 0..500 {
        let limits: SizeLimits = game.settings(seed % 5);
        let mut random = Random::new(seed + 1);
        let workbench = make_thing(&game, WORKSHOP, 0);
        let numbers = VALUES.map(|_| if rarely(&mut random, 3) { 0.5 } else { random.below(3_000_000) as f32 * 1.25 });
        for (place, number) in VALUES.into_iter().zip(numbers) {
            let value = Value { base: number, ..Value::default() };
            world().values.insert((workbench, actor_value(&game, place)), value);
        }
        call!(game, 0x1_4020_5040, fn(Object), workbench);
        let [most_triangles, most_draws, triangles, draws] = numbers;
        let (most, current) = size_of([most_triangles, most_draws], [triangles, draws], &limits);
        let ours = [most.triangles, most.draws, current.triangles, current.draws];
        assert_eq!(ours, SIZES.map(|place| read::<u32>(place, 0)), "{numbers:?}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn building_is_refused_for_the_same_reasons() {
    static FACTS: Mutex<(Object, bool, bool)> = Mutex::new((0, false, false));
    extern "win64" fn nearest(_: Object) -> Object {
        FACTS.lock().unwrap().0
    }
    extern "win64" fn is_blocked(_: Object) -> bool {
        FACTS.lock().unwrap().1
    }
    extern "win64" fn can_do_everything() -> bool {
        FACTS.lock().unwrap().2
    }
    /// Whether the player builds.
    const IS_BUILDING: usize = 0x1_458d_f5e5;
    let mut game = alone();
    let workbench = make_thing(&game, WORKSHOP, 0);
    let functions: [(usize, *const c_void); 3] =
        [(0x1_401f_5610, nearest as _), (0x1_4040_c6d0, is_blocked as _), (0x1_40ea_3ba0, can_do_everything as _)];
    let mut answers = HashMap::new();
    for case in 0..8 {
        let [is_building, blocked, all] = [1, 2, 4].map(|bit| case & bit != 0);
        *FACTS.lock().unwrap() = (workbench, blocked, all);
        write(IS_BUILDING, 0, is_building);
        let status = room(4);
        with_all(&mut game, &functions, |game| {
            call!(game, 0x1_401e_e670, fn(Object) -> Object, status);
        });
        write(IS_BUILDING, 0, false);
        let mut session = Session::default();
        if is_building {
            session.begin(Some(WORKSHOP), true);
        }
        let ours = session.refusal(blocked, all);
        // Each answer has one number.
        let number: u32 = read(status, 0);
        assert_eq!(*answers.entry(number).or_insert(ours), ours, "{number} in case {case}");
    }
    assert_eq!(answers.len(), 3);
    assert_eq!(answers[&0], None::<Refusal>);
}
