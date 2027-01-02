//! Companions who are put beside the player.

use std::{ffi::c_void, sync::Once};

use f4_ai::packages::tree::walk::warp::{
    Companion, Ground, Leader, Outcome, Patience, Scene, Spot, Triangle, WarpSettings,
};
use f4_core::random::Random;
use f4_forms::{Link, form::FormId, navmesh::Place};
use f4_navigation::{Footing, Hazard, PathPoint};
use f4_oracle::game::Game;
use glam::Vec3;

use crate::{
    events::{self, asked, did},
    made_up_world,
    memory::{Address, get, object, put},
    people::{self, Person},
    places::{self, Mesh},
    thing,
};

/// What replaces functions of the game here.
pub const STAND_INS: &[(usize, *const c_void)] = &[
    (0x1_40d3_c6b0, camera as _),
    (0x1_41ba_d300, on_screen as _),
    (0x1_40da_f770, ground_of_leader as _),
    (0x1_4078_58f0, room_near as _),
    (0x1_424b_28d0, closest_in_water as _),
    (0x1_424b_2890, closest as _),
    (0x1_410b_5890, is_straight as _),
    (0x1_40f1_f820, lose_way as _),
    (0x1_40d7_1b70, traversal as _),
];

const COMPANION: u32 = 1;
const LEADER: u32 = 2;
/// The cell of the leader.
const PLACE: u32 = 77;

fn screen(center: Vec3, radius: f32) -> [Vec3; 2] {
    let mut random = asked("screen", center.to_array().into_iter().chain([radius]));
    let least = Vec3::from_array([(); 3].map(|()| random.between(-2.0, 1.2)));
    [least, least + Vec3::from_array([(); 3].map(|()| random.between(0.0, 2.0)))]
}

fn room(position: Vec3, number: f32, hazard: [f32; 5]) -> Option<(Vec3, u32)> {
    let mut random = asked("room", position.to_array().into_iter().chain([number]).chain(hazard));
    let found = Vec3::from_array([(); 3].map(|()| random.between(-900.0, 900.0)));
    (random.below(3) == 0).then_some((found, PLACE + 1))
}

/// The number of the closest triangle, and whether the position is on it.
fn triangle(position: Vec3, in_water: bool) -> Option<(usize, bool)> {
    let mut random = asked("triangle", position.to_array().into_iter().chain([f32::from(in_water)]));
    let found = (random.below(2) as usize, random.below(2) == 0);
    (random.below(6) != 0).then_some(found)
}

fn straight(from: Vec3, to: Vec3) -> bool {
    asked("straight", from.to_array().into_iter().chain(to.to_array())).below(4) != 0
}

unsafe extern "win64" fn camera() -> Address {
    1
}

unsafe extern "win64" fn on_screen(_: Address, ball: *const [f32; 4], least: Address, most: Address, _: f32) {
    // SAFETY: the game passes a ball.
    let [x, y, z, radius] = unsafe { *ball };
    let [ours_least, ours_most] = screen(Vec3::new(x, y, z), radius);
    put(least, 0, ours_least.to_array());
    put(most, 0, ours_most.to_array());
}

unsafe extern "win64" fn ground_of_leader(actor: Address, location: Address) {
    let mesh = if get::<bool>(actor, 0x4b8) { Mesh::build() } else { 0 };
    places::write(location, places::vector(actor + people::POSITION), PLACE, mesh);
}

/// Stands for `NavMeshSearchFitSphere::FindClosestLocationForSphere`.
unsafe extern "win64" fn room_near(
    _: Address,
    wanted: Address,
    reach: f32,
    _: f32,
    found: Address,
    hazards: Address,
    _: u32,
    _: bool,
) -> bool {
    assert_eq!(reach, 200.0);
    assert_eq!(get::<u32>(hazards, 0x10), 1);
    let hazard: Address = get(hazards, 0);
    let (position, number) = places::read(wanted);
    let Some((position, number)) = room(position, number, hazard_of_game(hazard)) else { return false };
    places::write(found, position, number, 0);
    put(found, 0x28, 0_u16);
    true
}

/// The position, the radius and the cost of a `BSPathingAvoidNode`.
fn hazard_of_game(hazard: Address) -> [f32; 5] {
    let [x, y, z] = get(hazard, 0);
    [x, y, z, get(hazard, 0x18), get(hazard, 0x1c)]
}

unsafe extern "win64" fn closest_in_water(
    _: Address,
    position: Address,
    _: Address,
    found: *mut u16,
    is_below: *mut bool,
    _: Address,
) -> bool {
    // SAFETY: the game passes room for both.
    unsafe { give_triangle(triangle(places::vector(position), true), found, is_below) }
}

unsafe extern "win64" fn closest(
    _: Address,
    position: Address,
    found: *mut u16,
    is_below: *mut bool,
    _: Address,
) -> bool {
    // SAFETY: as above.
    unsafe { give_triangle(triangle(places::vector(position), false), found, is_below) }
}

unsafe fn give_triangle(triangle: Option<(usize, bool)>, found: *mut u16, is_below: *mut bool) -> bool {
    let Some((number, is_there)) = triangle else { return false };
    // SAFETY: the callers have room for both.
    unsafe {
        found.write(number as u16);
        is_below.write(is_there);
    }
    true
}

unsafe extern "win64" fn is_straight(_: Address, from: Address, to: Address, _: f32) -> bool {
    straight(places::vector(from), places::vector(to))
}

unsafe extern "win64" fn lose_way(_: Address) {
    did("lose way", []);
}

unsafe extern "win64" fn traversal(_: Address) -> u32 {
    3
}

pub unsafe extern "win64" fn put_somewhere(_: Address, location: Address, angles: Address) {
    let (position, number) = places::read(location);
    places::is_put(position, number, places::vector(angles));
}

pub unsafe extern "win64" fn go_on_at(_: Address, place: f32) {
    did("go on", [place]);
}

/// The world for our side.
struct World;

impl Ground for World {
    fn on_screen(&self, center: Vec3, radius: f32) -> [Vec3; 2] {
        screen(center, radius)
    }

    fn water_height(&self, spot: Spot) -> f32 {
        places::water_at(spot.position)
    }

    fn place_of(&self, point: &PathPoint) -> Option<Place> {
        match point.footing {
            Footing::Mesh(mesh) => Some(places::place(mesh.id.0)),
            _ => None,
        }
    }

    fn room_near(&self, spot: Spot, leader: Hazard) -> Option<Spot> {
        let [x, y, z] = leader.position.to_array();
        let found = room(spot.position, places::number(spot.place), [x, y, z, leader.radius, leader.cost]);
        found.map(|(position, number)| Spot { position, place: places::place(number) })
    }

    fn closest_triangle(&self, position: Vec3, in_water: bool) -> Option<Triangle> {
        triangle(position, in_water).map(|(number, is_below)| Triangle { corners: Mesh::CORNERS[number], is_below })
    }

    fn has_triangle(&self, _: Spot, _: bool) -> bool {
        places::has_triangles()
    }

    fn is_straight(&self, from: Vec3, to: Vec3) -> bool {
        straight(from, to)
    }
}

/// Gives the game what it asks for the water.
pub fn prepare(game: &Game) {
    static ONCE: Once = Once::new();
    const WATER: [(usize, usize); 2] = [(0x1_458c_d038, 0x38), (0x1_45a0_60e0, 0)];
    const PEOPLE_NEARBY: usize = 0x1_458c_ee98;
    ONCE.call_once(|| {
        let room = |size: usize| Box::leak(vec![0_u128; size / 16].into_boxed_slice()).as_mut_ptr().expose_provenance();
        for (global, offset) in WATER {
            let (object, functions) = (room(0x100), room(0x100));
            put(functions, 0x48, places::water_height as *const c_void);
            put(object, offset, functions);
            // SAFETY: the game has such an object there, and nobody else here needs it.
            unsafe { *game.global(global) = object };
        }
        // SAFETY: as above.
        unsafe { *game.global(PEOPLE_NEARBY) = room(0x400) };
    });
}

fn any_point(random: &mut Random, distance: f32) -> Vec3 {
    Vec3::from_array([1.0, 1.0, 0.1].map(|share| random.between(-distance, distance) * share))
}

/// The `CompanionWarpUtil` of somebody.
fn read(util: Address) -> Patience {
    Patience { failures: get(util, 4), frames_left: get(util, 8) }
}

fn one_in(random: &mut Random, count: u32) -> bool {
    random.below(count) == 0
}

/// The points of a way.
fn any_points(distance: f32, random: &mut Random) -> Vec<PathPoint> {
    (0..random.below(9))
        .map(|index| PathPoint {
            footing: if one_in(random, 5) { Footing::Unknown } else { Footing::Mesh(Link::new(FormId(index + 1))) },
            position: any_point(random, distance),
            tangent: Vec3::ZERO,
            is_in_water: one_in(random, 3),
            action: None,
            is_not_loaded: false,
        })
        .collect()
}

fn any_person(distance: f32, count_of_points: usize, random: &mut Random) -> Person {
    let position = any_point(random, distance);
    Person {
        position,
        space: -1,
        surface: position + Vec3::Z * if one_in(random, 2) { 0.0 } else { random.between(0.0, 90.0) },
        angles: if one_in(random, 2) {
            Vec3::new(0.0, 0.0, random.signed_angle())
        } else {
            Vec3::new(random.between(-0.5, 0.5), random.between(-0.5, 0.5), random.signed_angle())
        },
        speed: [0.0, 4.99, 5.0, 300.0][random.below(4) as usize],
        radius: random.between(10.0, 60.0),
        width: random.between(10.0, 60.0),
        float_height: random.between(0.0, 60.0),
        water: (!one_in(random, 2)).then(|| position.z + random.between(-50.0, 50.0)),
        is_in_air: one_in(random, 25),
        is_flying: one_in(random, 25),
        is_indoors: one_in(random, 4),
        cell_is_closed: one_in(random, 10),
        world_is_closed: one_in(random, 10),
        way_left: if one_in(random, 9) { 0.0 } else { random.between(0.0, 2.0 * distance) },
        way_place: random.between(0.0, count_of_points as f32 + 0.5),
        ..Person::default()
    }
}

/// What our code knows of two people. The points are those of the way of the first one, if they have one.
fn scene_of<'a>(
    [companion, leader]: [&Person; 2],
    points: Option<&'a [PathPoint]>,
    leader_has_ground: bool,
    is_player: bool,
) -> Scene<'a> {
    let is_out_of_bounds = |person: &Person| person.cell_is_closed || person.world_is_closed;
    Scene {
        companion: Companion {
            position: companion.position,
            surface_position: companion.surface,
            angles: companion.angles,
            radius: companion.radius,
            width: companion.width,
            float_height: companion.float_height,
            is_in_air: companion.is_in_air || companion.is_flying,
            is_out_of_bounds: is_out_of_bounds(companion),
            is_moving: companion.speed >= 5.0,
            way_left: companion.way_left,
            way: points.map(|points| (points, companion.way_place as usize)),
        },
        leader: Leader {
            position: leader.position,
            surface_position: leader.surface,
            angles: leader.angles,
            ground: leader_has_ground.then_some(Spot { position: leader.position, place: places::place(PLACE) }),
            width: leader.width,
            is_indoors: leader.is_indoors,
            water: leader.water,
            is_in_air: leader.is_in_air || leader.is_flying,
            is_out_of_bounds: is_player && is_out_of_bounds(leader),
        },
    }
}

/// A `CompanionWarpUtil` of the game.
struct Theirs<'a> {
    game: &'a Game,
    util: Address,
}

impl Theirs<'_> {
    fn set_up(&self, settings: &WarpSettings, both: bool) {
        const SET_UP: usize = 0x1_4083_7540;
        // SAFETY: the signature is that of the original.
        let set_up = unsafe { self.game.function::<unsafe extern "win64" fn(Address, u16, f32, u16, bool)>(SET_UP) };
        // SAFETY: as above.
        unsafe { set_up(self.util, settings.failures as u16, settings.longest_detour, 150, both) };
    }

    /// Looks after the companion, or notes that there was no way, with the distance and whether they hide. Says whether
    /// they were moved.
    fn go_on(&self, fails: Option<(f32, bool)>, settings: &WarpSettings) -> bool {
        const IS_TIME: usize = 0x1_4083_7590;
        const LOOK: usize = 0x1_4083_7680;
        const FAIL: usize = 0x1_4083_75b0;
        type Look = unsafe extern "win64" fn(Address, Address, Address, bool) -> bool;
        type Fail = unsafe extern "win64" fn(Address, Address, Address, f32, bool) -> bool;
        let (companion, leader) = (thing(COMPANION), thing(LEADER));
        // SAFETY: the signatures are those of the original.
        unsafe {
            if let Some((distance, hides)) = fails {
                return self.game.function::<Fail>(FAIL)(self.util, companion, leader, distance, hides);
            }
            let is_time = self.game.function::<unsafe extern "win64" fn(Address) -> bool>(IS_TIME)(self.util);
            is_time && {
                self.set_up(settings, false);
                self.game.function::<Look>(LOOK)(self.util, companion, leader, false)
            }
        }
    }
}

#[test]
#[ignore = "needs private/kit"]
fn companions_are_put_to_the_same_places() {
    let game = made_up_world();
    prepare(&game);
    let settings = WarpSettings::default();
    let mut seen = [0; 4];
    for seed in crate::seeds(20_000) {
        crate::memory::forget();
        let mut random = Random::new(seed);
        let random = &mut random;
        let distance = [500.0, 3000.0, 5000.0][random.below(3) as usize];
        let points = any_points(distance, random);
        let has_way = !one_in(random, 6);
        let way = if has_way { places::way(&points, Mesh::build()) } else { 0 };
        let companion = Person { way, ..any_person(distance, points.len(), random) };
        // Another space, as each has a cell of its own.
        let leader = Person { space: -2, ..any_person(distance, points.len(), random) };
        let (leader_has_ground, is_player) = (!one_in(random, 20), !one_in(random, 4));
        people::build(&[companion.clone(), leader.clone()]);
        people::set_player(&game, if is_player { thing(LEADER) } else { 0 });
        put(thing(LEADER), 0x4b8, leader_has_ground);
        places::set_triangles(!one_in(random, 8));
        let way = has_way.then_some(&points[..]);
        let scene = scene_of([&companion, &leader], way, leader_has_ground, is_player);

        let theirs = Theirs { game: &game, util: object(0x10) };
        theirs.set_up(&settings, true);
        let mut ours = Patience::default();
        assert_eq!(ours, read(theirs.util));
        if !one_in(random, 20) {
            ours = Patience { failures: random.below(24) as u16, frames_left: random.below(3) as u16 };
            put(theirs.util, 4, ours.failures);
            put(theirs.util, 8, ours.frames_left);
        }
        for frame in 0..4 {
            let context = format!("seed {seed}, frame {frame}");
            let fails = one_in(random, 4).then(|| (random.between(0.0, 900.0), one_in(random, 2)));
            events::begin(seed);
            let outcome = match fails {
                Some((distance, hides)) => ours.fail(&scene, distance, hides, &World, &settings),
                None => ours.look(&scene, &World, &settings),
            };
            if let Outcome::Moves { to, goes_on_at } = outcome {
                did(if goes_on_at.is_some() { "go on" } else { "lose way" }, goes_on_at.map(|at| at as f32));
                places::is_put(to.position, places::number(to.place), to.angles);
            }
            let our_events = events::take();

            events::begin(seed);
            let is_moved = theirs.go_on(fails, &settings);
            events::compare(&our_events, &events::take(), &format!("{context}, {outcome:?}"));
            assert_eq!(outcome != Outcome::Stays, is_moved, "{context}");
            assert_eq!(ours, read(theirs.util), "{context}");
            seen[match outcome {
                Outcome::Stays => 0,
                Outcome::Moves { goes_on_at: Some(_), .. } => 1,
                Outcome::Moves { goes_on_at: None, .. } => 2,
                Outcome::FindsNoGround => 3,
            }] += 1;
        }
    }
    assert!(seen.iter().all(|&count| count > 100), "{seen:?}");
}
