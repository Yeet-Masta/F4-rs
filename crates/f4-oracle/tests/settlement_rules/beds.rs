//! Which beds are under a roof.

use std::{
    ffi::c_void,
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_core::{
    maths::{
        rotation::{AngleOrder, from_angles},
        transform::Transform,
    },
    random::Random,
};
use f4_formats::plugin::Tag;
use f4_forms::FormId;
use f4_gameplay::settlement::{
    beds::{Probe, ShelterSearch, bed_after},
    changes::ResourceChange,
};
use f4_physics::METER;
use glam::Vec3;

use crate::{
    loaded::nothing,
    original::{Object, Value, actor_value, call, change_functions, make_thing, read, room, value, world, write},
    stage::{alone, rarely, with_all},
};

/// What the game casts, and what the stand-ins tell it.
static CAST: Mutex<Cast> = Mutex::new(Cast { bounds: [[0.0; 4]; 2], hits: 0, place: [0.0; 16], seen: None });

struct Cast {
    bounds: [[f32; 4]; 2],
    /// How many balls meet something.
    hits: u32,
    /// Where the bed is: its axes, and its place with its size.
    place: [f32; 16],
    seen: Option<Seen>,
}

/// What the game cast.
struct Seen {
    balls: Vec<[f32; 3]>,
    radius: f32,
    rotation: [f32; 12],
    from: [f32; 3],
    way: [f32; 3],
}

fn cast() -> MutexGuard<'static, Cast> {
    CAST.lock().unwrap_or_else(PoisonError::into_inner)
}

extern "win64" fn bounds_of(_: Object, _: Object, bounds: &mut [[f32; 4]; 2]) {
    *bounds = cast().bounds;
}

extern "win64" fn world_of_physics(_: Object) -> Object {
    let world = room(0x80);
    write(world, 0x60, room(0x10));
    world
}

/// Puts one body into a list of the game, whose items are on pages.
extern "win64" fn find_bodies(_: Object, bodies: Object) {
    /// Where the list has its first page, its last one, and the places behind the last item and of the first.
    const FIRST_PAGE: usize = 8;
    const LAST_PAGE: usize = 0x18;
    const END: usize = 0x28;
    const BEGIN: usize = 0x30;
    const PAGE_SIZE: usize = 0x110;
    let page = room(PAGE_SIZE);
    write(page, 0, room(0x10));
    for (place, value) in [(FIRST_PAGE, page), (LAST_PAGE, page), (END, page + 8), (BEGIN, page)] {
        write(bodies, place, value);
    }
}

/// The shape of a body, of which only the box around it is asked.
extern "win64" fn shape(_: Object) -> Object {
    let shape = room(0x10);
    let functions = [
        nothing as *const c_void,
        nothing as _,
        nothing as _,
        nothing as _,
        nothing as _,
        nothing as _,
        bounds_of as _,
    ];
    write(shape, 0, functions.to_vec().leak().as_ptr().expose_provenance());
    shape
}

extern "win64" fn model(_: Object) -> Object {
    room(0x10)
}

extern "win64" fn place_of(_: Object, place: &mut [f32; 16]) {
    *place = cast().place;
}

/// `hknpDynamicCompoundShape`, which is made of the balls.
extern "win64" fn join_balls(_: Object, description: Object) -> Object {
    /// How large an instance is, and where it has its place and its shape.
    const SIZE: usize = 0x80;
    const PLACE: usize = 0x30;
    const SHAPE: usize = 0x50;
    const RADIUS: usize = 0x14;
    let (balls, count): (Object, u32) = (read(description, 0), read(description, 8));
    let places = (0..count as usize).map(|place| read(balls + place * SIZE, PLACE)).collect();
    let radius = read(read(balls, SHAPE), RADIUS);
    cast().seen = Some(Seen { balls: places, radius, rotation: [0.0; 12], from: [0.0; 3], way: [0.0; 3] });
    0
}

extern "win64" fn cast_balls(_: Object, query: Object, rotation: &[f32; 12], collector: Object) {
    const FROM: usize = 0x30;
    const WAY: usize = 0x40;
    const COUNT: usize = 0x28;
    let mut cast = cast();
    write(collector, COUNT, cast.hits);
    let seen = cast.seen.as_mut().unwrap();
    (seen.rotation, seen.from, seen.way) = (*rotation, read(query, FROM), read(query, WAY));
}

fn assert_close(ours: Vec3, theirs: [f32; 3], what: &str) {
    let theirs = Vec3::from_array(theirs) * METER;
    assert!(ours.distance(theirs) <= theirs.length() * 1e-5 + 1e-3, "{what}: {ours} here, {theirs} in the game");
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_beds_are_sheltered() {
    const CELL: usize = 0xb8;
    const MODEL: usize = 0x460 / 8;
    /// The flags of a cell, and that of a room.
    const CELL_FLAGS: usize = 0x40;
    const IS_INTERIOR: u16 = 1;
    let functions: [(usize, *const c_void); 11] = [
        (0x1_403b_49a0, world_of_physics as _),
        // `GatherNPCollisionObjects`, `GetShape` and `GetTransform`.
        (0x1_41d8_ce50, find_bodies as _),
        (0x1_41d7_f810, shape as _),
        (0x1_4040_8850, place_of as _),
        // The destructor of the list of bodies.
        (0x1_4023_9600, nothing as _),
        // The constructor and destructor of the compound shape, and `hknpWorld::castShape`.
        (0x1_4165_c4a0, join_balls as _),
        (0x1_4165_c640, nothing as _),
        (0x1_4151_fd40, cast_balls as _),
        (0x1_41d6_d8d0, nothing as _),
        (0x1_41d6_d8f0, nothing as _),
        (0x1_41d6_d8b0, nothing as _),
    ];
    let mut game = alone();
    game.havok();
    let base = game.create_form(Tag(*b"FURN")).unwrap().address;
    world().beds.insert(base);
    let bed_value = actor_value(&game, value::BED);
    for seed in 1..=1_000 {
        let mut random = Random::new(seed);
        let search: ShelterSearch = game.settings(0);
        let mut number = |most: f32| (random.below(2_001) as f32 / 1_000.0 - 1.0) * most;
        let low = Vec3::new(number(1.0), number(1.0), number(1.0));
        let high = low + Vec3::new(number(1.0).abs(), number(2.0).abs(), number(1.0).abs());
        let bed = Transform {
            rotation: from_angles(AngleOrder::Zxy, Vec3::new(number(0.5), number(0.5), number(3.0))),
            translation: Vec3::new(number(5_000.0), number(5_000.0), number(500.0)),
            scale: 1.0,
        };
        let axes = bed.rotation.to_cols_array_2d();
        let place = [axes[0], axes[1], axes[2], bed.translation.to_array()].map(|[x, y, z]| [x, y, z, 1.0]);
        let (is_interior, hits) = (rarely(&mut random, 5), random.below(5));
        *cast() = Cast {
            bounds: [low, high].map(|corner| corner.extend(0.0).to_array()),
            hits,
            place: std::array::from_fn(|index| place[index / 4][index % 4]),
            seen: None,
        };

        let thing = make_thing(&game, FormId(0xff00_0800), base);
        let cell = room(0x100);
        write(cell, CELL_FLAGS, if is_interior { IS_INTERIOR } else { 0 });
        write(thing, CELL, cell);
        change_functions(thing, 0, &[(MODEL, model as _)]);
        let damage = if rarely(&mut random, 2) { -1.0 } else { 0.0 };
        world().values.insert((thing, bed_value), Value { base: 1.0, damage, rest: 0.0 });
        with_all(&mut game, &functions, |game| call!(game, 0x1_4021_0d50, fn(Object), thing));
        write(thing, CELL, 0_usize);

        if let Some(seen) = &cast().seen {
            let ours = Probe::over([low * METER, high * METER], &bed, &search);
            for (ours, theirs) in ours.balls.iter().zip(&seen.balls) {
                assert_close(*ours, *theirs, "a ball");
            }
            assert_eq!(seen.balls.len(), 4);
            assert!((ours.radius - seen.radius * METER).abs() < 1e-3);
            assert_close(ours.from, seen.from, "the start");
            assert_close(ours.way, seen.way, "the way");
            let rotation = ours.rotation.to_cols_array_2d().concat();
            let theirs = [0, 1, 2, 4, 5, 6, 8, 9, 10].map(|index| seen.rotation[index]);
            assert_eq!(rotation, theirs);
        } else {
            assert!(is_interior, "{seed}: the game did not look for a roof");
        }
        let change = bed_after(is_interior || hits >= 3, 1.0 + damage, 1.0);
        let after = match change {
            Some(ResourceChange::Lose(amount)) => damage - amount,
            Some(ResourceChange::Regain(amount)) => (damage + amount).min(0.0),
            None => damage,
        };
        assert_eq!(world().values[&(thing, bed_value)].damage, after, "{seed}: {is_interior} {hits} {damage}");
    }
}
