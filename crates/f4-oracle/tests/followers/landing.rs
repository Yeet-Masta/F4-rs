//! Who flies comes down in the same way, over many frames.

use std::{collections::BTreeMap, ffi::c_void, sync::Mutex};

use f4_ai::{
    life::Flight,
    packages::{
        old::{
            going::Move,
            land::{Flyer, Ground, LandingGoal, LandingPlan},
            travel::{Goal, GoalKind},
        },
        rules::kind::Kind,
        tree::walk::order::Where,
    },
};
use f4_core::random::Random;
use glam::Vec3;

use super::{
    going::{self, CELL, POSITION, Scene, apply_bodies, go, request, space, space_there, theirs, with_minds},
    stage::{
        COUNT, ME, Object, World, apply, call, chance, key, lock, one_of, read, room, seeds, stage, things, write,
    },
    stubs::{answer, fake, reset, stub, stubs, with_stubs},
};

const MARKER: Object = 0x1_459d_6f18;
const IS_LOADED: usize = 0x1_5000_0050;

/// What only who lands is asked.
#[derive(Clone, Copy, Debug)]
struct Descent {
    me: Flyer,
    goal: Option<LandingGoal>,
    /// The closest places on meshes where one can walk, and anywhere.
    closest: [Option<Vec3>; 2],
    height: Option<f32>,
    is_crash_marker: bool,
}

static DESCENT: Mutex<Option<Descent>> = Mutex::new(None);

fn descent<R>(question: impl FnOnce(&Descent) -> R) -> R {
    question(lock(&DESCENT).as_ref().unwrap())
}

impl Ground for Descent {
    fn closest(&self, _: Vec3, walkable: bool) -> Option<Vec3> {
        self.closest[usize::from(!walkable)]
    }
    fn height(&self, _: Vec3) -> Option<f32> {
        self.height
    }
}

mod instead {
    use super::*;

    extern "win64" fn landing_kind() -> u32 {
        9
    }
    extern "win64" fn other_kind() -> u32 {
        8
    }
    pub extern "win64" fn landing() -> u32 {
        landing_kind()
    }
    /// The way that they have, if they have any. Whether it ends with landing, it says itself.
    pub extern "win64" fn current_request(_: Object, request: &mut Object) -> bool {
        let Some(is_loaded) = descent(|descent| descent.me.end_is_loaded) else {
            *request = 0;
            return false;
        };
        // Who has such a way may still wait for the answer.
        let kind = if descent(|descent| descent.me.is_landing) { landing_kind } else { other_kind };
        *request = fake(0x10, &[(8, kind as *const c_void)]);
        write(*request, 8, 0x1000_u32);
        write(*request, 0x58, is_loaded);
        true
    }
    pub extern "win64" fn is_loaded(_: Object, end: Object) -> bool {
        read(end, 0)
    }
    pub extern "win64" fn die(_: Object, _: bool) {
        go(Move::Die);
    }
    pub extern "win64" fn stop_hovering(_: Object) {
        go(Move::StopHovering);
    }
    pub extern "win64" fn has_stopped(_: Object) -> bool {
        descent(|descent| descent.me.stops_hovering)
    }
    pub extern "win64" fn controller(_: Object) -> Object {
        let holder = room(1);
        write(holder, 0, fake(1, &[(0x18, itself as *const c_void), (0x20, way_state as *const c_void)]));
        holder
    }
    extern "win64" fn itself(it: Object, _: Object) -> Object {
        it
    }
    extern "win64" fn way_state(_: Object, _: Object) -> i32 {
        0
    }
    /// The package makes the place to which it leads.
    pub extern "win64" fn place_of_package(_: Object, _: Object) -> Object {
        fake(
            4,
            &[
                (0x90, reference as *const c_void),
                (0x68, has_heading as *const c_void),
                (0x30, heading as *const c_void),
            ],
        )
    }
    extern "win64" fn reference(_: Object, handle: &mut u32) -> Object {
        let goal = descent(|descent| descent.goal.unwrap().reference);
        *handle = goal.map_or(0, |goal| things().handles[going::place_of(goal.key)]);
        std::ptr::from_mut(handle).expose_provenance()
    }
    extern "win64" fn has_heading(_: Object) -> bool {
        descent(|descent| descent.goal.unwrap().heading.is_some())
    }
    extern "win64" fn heading(_: Object) -> f32 {
        descent(|descent| descent.goal.unwrap().heading.unwrap())
    }
    /// Where a reference is, in a room or world that says whether it is loaded.
    pub extern "win64" fn location(_: Object, location: Object, reference: Object) -> Object {
        write(location, 0, [0_u64; 6]);
        write(location, 0, read::<[f32; 3]>(reference, POSITION));
        write(location, 0x20, fake(1, &[(0x50, stub::<IS_LOADED> as *const c_void)]));
        location
    }
    pub extern "win64" fn walking_filter(filter: Object, walks: u8, _: f32, _: f32) -> Object {
        write(filter, 0, usize::from(walks != 0));
        filter
    }
    pub extern "win64" fn move_to_mesh(location: Object, filter: Object) -> bool {
        // The other kind of filter has the address of its class there.
        let is_walking = read::<usize>(filter, 0) == 1;
        let Some(place) = descent(|descent| descent.closest[usize::from(!is_walking)]) else { return false };
        write(location, 0, place.to_array());
        true
    }
    pub extern "win64" fn set_location(location: Object, place: &[f32; 3]) {
        write(location, 0, *place);
    }
    pub extern "win64" fn land_height(_: Object, _: Object, height: &mut f32) -> bool {
        let found = descent(|descent| descent.height);
        *height = found.unwrap_or(*height);
        found.is_some()
    }
    pub extern "win64" fn copy_landing(request: Object, _: Object) -> Object {
        going::instead::new_landing(request);
        write(request, request::LANDS, IS_COPY);
        request
    }
    /// Notes the way. One that was copied only says where else to land.
    pub extern "win64" fn set_out(_: Object, asked: &Object) -> bool {
        let way = if read::<u8>(*asked, request::LANDS) == IS_COPY {
            let goal = Where {
                position: Vec3::from_array(read(*asked, request::GOAL)),
                space: Some(space_there(read(*asked, request::SPACE))),
            };
            assert_eq!((read::<f32>(*asked, request::RADIUS), read::<u8>(*asked, request::GOAL_BITS)), (-1.0, 0));
            Move::LandAround { goal, search: going::search_there(*asked).unwrap() }
        } else {
            assert_eq!(read::<u32>(*asked, 0x140), things().handles[ME]);
            Move::Go(going::way_there(*asked))
        };
        go(way);
        true
    }
    const IS_COPY: u8 = 2;
    pub extern "win64" fn place(_: Object, position: &mut [f32; 3], _: Object) -> Object {
        *position = descent(|descent| descent.goal.unwrap().place.position.to_array());
        std::ptr::from_mut(position).expose_provenance()
    }
    pub extern "win64" fn cell(_: Object, _: Object) -> Object {
        let space = descent(|descent| descent.goal.unwrap().place.space);
        let mut cells = things().objects.iter().map(|&object| read::<Object>(object, CELL));
        cells.find(|&cell| Some(space_there(cell)) == space).unwrap()
    }
    pub extern "win64" fn is_crash(_: Object) -> bool {
        descent(|descent| descent.is_crash_marker)
    }
}

fn landing_stubs() -> Vec<(usize, *const c_void)> {
    use instead as it;
    let simple = stubs! { 0x1_40e2_a710 0x1_40e2_a6b0 0x1_4071_a150 0x1_406a_d9d0 0x1_4248_91c0 };
    let special = [
        (0x1_40da_e8e0, it::current_request as *const c_void),
        (0x1_400f_7200, it::is_loaded as *const c_void),
        (0x1_40e0_3e80, it::die as *const c_void),
        (0x1_40da_d120, it::stop_hovering as *const c_void),
        (0x1_40da_d130, it::has_stopped as *const c_void),
        (0x1_40da_dbf0, it::controller as *const c_void),
        (0x1_4079_5140, it::landing as *const c_void),
        (0x1_4079_4f40, going::instead::new_landing as *const c_void),
        (0x1_4079_4fc0, it::copy_landing as *const c_void),
        (0x1_4076_8620, it::location as *const c_void),
        (0x1_4076_8570, it::location as *const c_void),
        (0x1_4248_9fb0, it::move_to_mesh as *const c_void),
        (0x1_4248_92e0, it::set_location as *const c_void),
        (0x1_4248_c5c0, it::walking_filter as *const c_void),
        (0x1_400f_9fe0, it::land_height as *const c_void),
        (0x1_403f_73d0, it::is_crash as *const c_void),
        (0x1_4071_a5e0, it::place as *const c_void),
        (0x1_4071_a3c0, it::cell as *const c_void),
    ];
    let mine: Vec<_> = simple.iter().copied().chain(special).collect();
    let others = going::stubs().into_iter().filter(|(at, _)| *at != SET_OUT);
    others.chain(mine).chain([(SET_OUT, it::set_out as *const c_void)]).collect()
}

const SET_OUT: usize = 0x1_40da_e310;

fn any_descent(random: &mut Random, world: &World) -> Descent {
    let near = |random: &mut Random| Vec3::new(random.between(-50.0, 50.0), 7.0, random.between(-900.0, 0.0));
    let thing = &world.things[ME];
    let end_is_loaded = (!chance(random, 4)).then(|| chance(random, 2));
    let place = one_of(random, &[2, 3, 6, 7]);
    let is_crash_marker = chance(random, 4);
    let kind =
        if is_crash_marker { GoalKind::CrashMarker } else { one_of(random, &[GoalKind::Thing, GoalKind::Marker]) };
    let target = &world.things[place];
    let there = Where { position: target.position, space: Some(space(target.room)) };
    let reference = Goal { key: key(place), place: there, heading: random.between(-3.0, 3.0), kind, has_model: true };
    Descent {
        me: Flyer {
            place: Where { position: thing.position, space: Some(space(thing.room)) },
            flight: one_of(
                random,
                &[
                    Flight::Cruising,
                    Flight::Cruising,
                    Flight::Cruising,
                    Flight::Hovering,
                    Flight::None,
                    Flight::TakingOff,
                    Flight::Landing,
                    Flight::Perching,
                ],
            ),
            end_is_loaded,
            is_landing: end_is_loaded.is_some() && chance(random, 2),
            stops_hovering: chance(random, 2),
        },
        goal: (!chance(random, 3)).then(|| LandingGoal {
            place: there,
            reference: (!chance(random, 3)).then_some(reference),
            is_loaded: !chance(random, 4),
            heading: chance(random, 2).then(|| random.between(-3.0, 3.0)),
        }),
        closest: [near(random), near(random)].map(|way| chance(random, 2).then(|| thing.position + way)),
        height: chance(random, 2).then(|| random.between(-900.0, 0.0)),
        is_crash_marker,
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_land_the_same() {
    const LAND: usize = 0x1_40e5_5020;
    const PLAN: usize = 0x2a;
    const BITS: [u16; 4] = [0x800, 0x8000, 0x1000, 0x2000];

    let mut counts = BTreeMap::<String, usize>::new();
    let mut searches = [0; 2];
    let mut game = stage();
    with_stubs(&mut game, &landing_stubs(), |game| {
        with_minds(game, |game, mind| {
            let package = fake(0x20, &[]);
            let marker = room(8);
            write(MARKER, 0, marker);
            for seed in seeds(3000) {
                let mut random = Random::new(seed);
                let random = &mut random;
                let mut world = World::new(random);
                let mut plan = LandingPlan {
                    searches_here: chance(random, 2),
                    searches_near_goal: chance(random, 2),
                    offsets_height: chance(random, 2),
                    crashes: chance(random, 6),
                };
                let of = |plan: &LandingPlan| {
                    let LandingPlan { searches_here, searches_near_goal, offsets_height, crashes } = *plan;
                    let all = [searches_here, searches_near_goal, offsets_height, crashes].into_iter().zip(BITS);
                    all.filter(|(is_so, _)| *is_so).map(|(_, bit)| bit).sum::<u16>()
                };
                write(package, 0x24, Kind::Land.number());
                write(package, PLAN, of(&plan));
                for step in 0..10 {
                    world.change(random);
                    for thing in &mut world.things {
                        (thing.is_gone, thing.is_deleted, thing.is_disabled) = (false, false, false);
                    }
                    if chance(random, 2) {
                        // Near the edge of where they begin to look for room.
                        let way = Vec3::new(random.between(4090.0, 4102.0), 0.0, 500.0);
                        world.things[ME].position = world.things[6].position + way;
                    }
                    apply(&world);
                    reset();
                    let positions = std::array::from_fn(|place| world.things[place].position);
                    let scene = Scene::new(random, positions);
                    apply_bodies(&scene);
                    let mut descent = any_descent(random, &world);
                    // The original cannot be asked about who looks for room around no goal at all.
                    descent.me.is_landing &= !plan.searches_near_goal || descent.goal.is_some();
                    for &object in &things().objects[..COUNT] {
                        write(object, 0xe0, 0x77_usize);
                    }
                    if let Some(goal) = descent.goal.and_then(|goal| goal.reference) {
                        let object = things().objects[going::place_of(goal.key)];
                        write(object, 0xc8, goal.heading);
                        write(object, 0xe0, if goal.kind == GoalKind::Marker { marker } else { 0x77 });
                    }
                    let place = fake(2, &[(8, instead::place_of_package as *const c_void)]);
                    write(package, 0x38, if descent.goal.is_some() { place } else { 0 });
                    let flight = u32::from(descent.me.flight as u8) << 14;
                    write(mind.object, 0x130, read::<u32>(mind.object, 0x130) & !(7 << 14) | flight);
                    answer(0x1_40e2_a710, package);
                    answer(0x1_40e2_a6b0, room(4));
                    answer(IS_LOADED, descent.goal.is_some_and(|goal| goal.is_loaded).into());
                    *lock(&DESCENT) = Some(descent);
                    *lock(&going::THEIRS) = Some(scene.clone());
                    let before = plan;
                    call!(game, LAND, fn(Object, Object), mind.process, mind.object);
                    let their_deeds = theirs(|scene| std::mem::take(&mut scene.did));
                    let mut ours = scene;
                    descent.me.land(&mut plan, descent.goal.as_ref(), &descent, &mut ours);
                    assert_eq!(ours.did, their_deeds, "seed {seed}, {step}: {before:?} {descent:?}");
                    assert_eq!(of(&plan), read::<u16>(package, PLAN), "seed {seed}, {step}: {before:?} {descent:?}");
                    searches[0] += usize::from(before.searches_here && !plan.searches_here);
                    searches[1] += usize::from(before.searches_near_goal && !plan.searches_near_goal);
                    for deed in &ours.did {
                        let text = format!("{deed:?}");
                        let name = text.split(['(', ')', ' ', ',', '{']).take(2).collect::<Vec<_>>().join(" ");
                        *counts.entry(name).or_default() += 1;
                    }
                }
            }
        });
    });
    println!("{counts:?} {searches:?}");
    assert!(counts.len() >= 6 && counts.values().all(|&count| count > 100), "{counts:?}");
    assert!(searches.iter().all(|&count| count > 100), "{searches:?}");
}
