//! What may stand where.

use std::{
    ffi::c_void,
    ptr,
    sync::{Mutex, OnceLock},
};

use f4_formats::plugin::Tag;
use f4_forms::{FormId, FormType, keyword::Keyword};
use f4_gameplay::settlement::placement::{
    AreaLimits, Border, ClearLimits, Ground, KeepsClear, LocationArea, NewWire, Problem, Spot, WireLimits,
};
use f4_oracle::{assert_same, game::Game, numbers::many_cases};
use glam::Vec3;
use proptest::prelude::*;

use crate::original::{
    Object, POSITION, Value, alone, call, change_functions, extra, make_thing, read, room, wire_base, with_stand_in,
    world, write,
};

/// What the game says about the last place.
const STATUS: usize = 0x1_458d_f5ee;
const IS_FINE: u8 = 1;

/// Places that are in a row now and then, so that they are on an edge.
fn coordinate() -> impl Strategy<Value = f32> {
    prop_oneof![(-3_i32..4).prop_map(|step| step as f32 * 16.0), -64.0_f32..64.0]
}

fn place() -> impl Strategy<Value = Vec3> {
    [coordinate(), coordinate(), coordinate()].prop_map(Vec3::from_array)
}

fn handle(game: &Game, thing: Object) -> u32 {
    let mut handle = 0_u32;
    call!(game, 0x1_4041_1410, fn(Object, &mut u32) -> Object, thing, &mut handle);
    handle
}

fn status_of(problem: Option<Problem>) -> u8 {
    match problem {
        None => IS_FINE,
        Some(Problem::NoSecondEnd) => 2,
        Some(Problem::GoesThroughThings) => 3,
        Some(Problem::NeedsDirt) => 4,
        Some(Problem::Water) => 5,
        Some(Problem::TooLong) => 6,
        Some(Problem::Outside) => 7,
        Some(Problem::AlreadyWired) => 8,
    }
}

/// A border that the game made. It says itself what is inside: that is not what is tested here.
struct TheirBorder<'a> {
    game: &'a Game,
    border: Object,
    is_disabled: bool,
}

impl Border for TheirBorder<'_> {
    fn is_disabled(&self) -> bool {
        self.is_disabled
    }

    fn contains(&self, place: Vec3) -> bool {
        call!(self.game, 0x1_4040_8de0, fn(Object, &[f32; 3]) -> bool, self.border, &place.to_array())
    }
}

/// What the stand-ins below give.
#[derive(Default)]
struct Given {
    location: Object,
    is_double: bool,
    /// The water that the thing is in, and that of the cell.
    water: [Option<f32>; 2],
    touching: Vec<Option<f32>>,
    /// References that stand for what touches the place.
    bodies: Vec<Object>,
    is_dirt: bool,
    is_inside: bool,
    shape: Object,
}

static GIVEN: Mutex<Option<Given>> = Mutex::new(None);

fn given<R>(get: impl FnOnce(&Given) -> R) -> R {
    get(GIVEN.lock().unwrap().as_ref().unwrap())
}

fn give(new: Given) {
    *GIVEN.lock().unwrap() = Some(new);
}

extern "win64" fn location() -> Object {
    given(|given| given.location)
}

/// Says that the point for wires of a thing is where the thing is.
extern "win64" fn wire_point(thing: Object, _: u32, point: Object) -> bool {
    write(point, 0, read::<[f32; 3]>(thing, POSITION));
    true
}

extern "win64" fn has_wire(_: Object, _: Object, _: u32) -> bool {
    given(|given| given.is_double)
}

extern "win64" fn is_inside(_: Object, _: Object) -> bool {
    given(|given| given.is_inside)
}

/// Something that the game only passes on.
extern "win64" fn something() -> Object {
    static SOMETHING: OnceLock<Object> = OnceLock::new();
    *SOMETHING.get_or_init(|| room(0x200))
}

extern "win64" fn nothing() {}

extern "win64" fn water_of_thing(_: Object) -> f32 {
    given(|given| given.water[0]).unwrap_or(f32::MIN)
}

extern "win64" fn water_of_cell(_: Object, _: Object, height: Object, _: Object) -> bool {
    let water = given(|given| given.water[1]);
    if let Some(water) = water {
        write(height, 0, water);
    }
    water.is_some()
}

extern "win64" fn find_bodies(_: Object, _: Object, hits: Object) {
    let count = given(|given| given.touching.len()) as u32;
    let bodies: Object = read(hits, 0);
    for body in 0..count {
        write(bodies, body as usize * 4, body);
    }
    write(hits, 8, count);
}

extern "win64" fn body_model(_: Object, body: u32) -> Object {
    body as Object
}

extern "win64" fn body_reference(body: Object) -> Object {
    given(|given| given.bodies[body])
}

extern "win64" fn is_water(thing: Object) -> bool {
    let place = given(|given| given.bodies.iter().position(|&body| body == thing));
    given(|given| given.touching[place.unwrap()]).is_some()
}

extern "win64" fn depth(_: Object, _: Object, _: Object, _: Object) -> f32 {
    1.0
}

extern "win64" fn material() -> u32 {
    1
}

extern "win64" fn is_dirt(_: u32, _: Object) -> bool {
    given(|given| given.is_dirt)
}

extern "win64" fn model(_: Object) -> Object {
    given(|given| given.shape)
}

/// Gives the game what it needs to know water and bodies.
fn prepare_surroundings(game: &mut Game) {
    /// Where the game has the number of a place for each thread, in which Havok's memory for a short time is.
    const MEMORY: usize = 0x1_45b0_2960;
    const NEW_PLACE: usize = 0x1_42c1_7528;
    const SET_PLACE: usize = 0x1_42c1_74f8;
    const THE_PLAYER: usize = 0x1_45aa_4388;
    const THE_WORLD: usize = 0x1_45aa_4288;
    let stand_ins = [
        (0x1_401f_4960, is_inside as *const c_void),
        (0x1_400f_8c40, something as _),
        (0x1_4011_3420, something as _),
        (0x1_403b_49a0, something as _),
        (0x1_400f_7a80, something as _),
        (0x1_4041_0b80, water_of_thing as _),
        (0x1_403b_4d90, water_of_cell as _),
        (0x1_4151_f470, find_bodies as _),
        (0x1_41d8_c5f0, body_model as _),
        (0x1_4040_8580, body_reference as _),
        (0x1_40d8_6f30, depth as _),
        (0x1_4021_6e90, material as _),
        (0x1_4021_4030, is_dirt as _),
        (0x1_41d6_d8b0, nothing as _),
        (0x1_41d6_d8d0, nothing as _),
        (0x1_41d6_d8f0, nothing as _),
    ];
    for (address, stand_in) in stand_ins {
        // SAFETY: the signatures are those of the originals as far as the stand-ins look at their arguments.
        unsafe { game.replace(address, stand_in) };
    }
    static IS_READY: OnceLock<()> = OnceLock::new();
    IS_READY.get_or_init(|| {
        let place = call!(game, read::<usize>(NEW_PLACE, 0), fn() -> u32);
        let (memory, size) = (room(0x40), 0x1000);
        let start = room(size);
        write(memory, 0x10, size as i32);
        write(memory, 0x18, [start, start + size]);
        call!(game, read::<usize>(SET_PLACE, 0), fn(u32, Object) -> i32, place, memory);
        write(MEMORY, 0, place);
        write(THE_PLAYER, 0, something());
        write(THE_WORLD, 0, something());
    });
}

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_places_are_in_a_settlement(
        place in place(),
        workbench in place(),
        location in prop::option::of((coordinate().prop_map(f32::abs), prop::option::of(place()))),
        // What each border is, its size, where it is, how it is turned and scaled, and whether it is switched off.
        borders in prop::collection::vec(
            (1_i32..6, place(), place(), [-3.0_f32..3.0, -3.0..3.0, -3.0..3.0], 50_u16..200, any::<bool>()),
            0..4,
        ),
        // Most places are far from every edge. These are on that of a location, or close to the bottom of a box.
        is_on_edge in any::<bool>(),
        above_bottom in prop::option::of(-6.0_f32..2.0),
        seed in any::<u32>(),
    ) {
        const BORDER: usize = 0x1_458e_0218;
        /// Settlements are larger than what stands in them.
        const SCALE: f32 = 64.0;
        const IS_DISABLED: u32 = 1 << 11;
        let mut game = alone();
        if read::<Object>(BORDER, 0) == 0 {
            write(BORDER, 0, game.create_form(Keyword::TAG).unwrap().address);
        }
        let limits: AreaLimits = game.settings(seed);
        let (mut place, workbench) = (place * SCALE, workbench * SCALE);
        let mut borders = borders;
        if let (Some(above), Some((kind, size, middle, angles, scale, _))) = (above_bottom, borders.first_mut()) {
            const BOX: i32 = 1;
            (*kind, *angles, *scale) = (BOX, [0.0; 3], 100);
            place = *middle * SCALE + Vec3::Z * (above - size.z.abs() * 2.0 * SCALE);
        }
        let mut next = 0x0100_0100;
        let mut make = |game: &Game, place: Vec3| {
            next += 1;
            let thing = make_thing(game, FormId(next), 0);
            write(thing, POSITION, place.to_array());
            thing
        };
        let bench = make(&game, workbench);
        let borders: Vec<_> = borders
            .into_iter()
            .map(|(kind, size, place, angles, scale, is_disabled)| {
                let border = make(&game, place * SCALE);
                write(border, 0xc0, angles);
                write(border, 0x108, scale);
                let size = (size.abs() * 2.0 * SCALE).to_array();
                let shape = call!(
                    game,
                    0x1_401b_bc00,
                    fn(i32, &[f32; 3], &[f32; 4]) -> Object,
                    kind,
                    &size,
                    &[0.0; 4]
                );
                call!(game, 0x1_4009_38f0, fn(Object, Object), extra(border), shape);
                if is_disabled {
                    write(border, 0x10, read::<u32>(border, 0x10) | IS_DISABLED);
                }
                let handle = handle(&game, border);
                call!(
                    game,
                    0x1_4008_dda0,
                    fn(Object, &u32, Object),
                    extra(bench),
                    &handle,
                    read::<Object>(BORDER, 0)
                );
                (border, is_disabled)
            })
            .collect();
        let location = location.map(|(radius, marker)| LocationArea {
            radius: radius * SCALE,
            marker: marker.map(|marker| marker * SCALE),
        });
        if let Some(location) = location.filter(|_| is_on_edge && borders.is_empty()) {
            place = location.marker.unwrap_or(workbench) + Vec3::X * location.radius;
        }
        let their_location = location.map_or(0, |location| {
            let theirs = room(0x100);
            write(theirs, 0x70, location.marker.map_or(0, |marker| handle(&game, make(&game, marker))));
            write(theirs, 0x74, location.radius);
            theirs
        });
        give(Given { location: their_location, ..Given::default() });
        let mut theirs = false;
        with_stand_in(&mut game, 0x1_4020_8430, self::location as *const c_void, |game| {
            theirs = call!(game, 0x1_401f_47c0, fn(Object, &[f32; 3]) -> bool, bench, &place.to_array());
        });
        let borders = borders.iter().map(|&(border, is_disabled)| TheirBorder { game: &game, border, is_disabled });
        prop_assert_eq!(limits.contains(place, borders, workbench, location), theirs);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn things_need_the_same_ground(
        is_wire in any::<bool>(),
        values in [0_u8..3, 0_u8..3, 0_u8..3],
        is_inside in prop::bool::weighted(0.9),
        height in coordinate(),
        water in [prop::option::of(coordinate()), prop::option::of(coordinate())],
        touching in prop::collection::vec(prop::option::weighted(0.8, coordinate()), 0..4),
        is_dirt in any::<bool>(),
        is_sunk in any::<bool>(),
    ) {
        const VALUES: [usize; 3] = [0x1_458e_0100, 0x1_458e_0090, 0x1_458e_00c8];
        const THE_WORKBENCH: usize = 0x1_458d_fdbc;
        const THE_ITEM: usize = 0x1_458d_f96c;
        /// How deep the thing may be in the ground, and whether there is some.
        const SINK_DEPTH: usize = 0x1_458d_fee0;
        const HAS_GROUND: usize = 0x1_458e_0948;
        const IS_WATER: usize = 0x188 / 8;
        let mut game = alone();
        prepare_surroundings(&mut game);
        for place in VALUES {
            if read::<Object>(place, 0) == 0 {
                write(place, 0, game.create_form(Tag(*b"AVIF")).unwrap().address);
            }
        }
        // Two of three say no.
        let values = values.map(|value| f32::from(value / 2));
        let base = if is_wire { wire_base(&game) } else { world().switch };
        let thing = make_thing(&game, FormId(0x0100_0200), base);
        write(thing, POSITION, [0.0, 0.0, height]);
        for (place, base) in VALUES.into_iter().zip(values) {
            let value = read::<Object>(place, 0);
            world().values.insert((thing, value), Value { base, ..Value::default() });
        }
        let bodies = (0..touching.len()).map(|number| {
            let body = make_thing(&game, FormId(0x0100_0300 + number as u32), 0);
            change_functions(body, 0, &[(IS_WATER, is_water as *const c_void)]);
            write(body, POSITION, [0.0, 0.0, touching[number].unwrap_or(height - 1.0)]);
            body
        });
        let bodies = bodies.collect();
        give(Given { water, touching: touching.clone(), bodies, is_dirt, is_inside, ..Given::default() });
        let bench = make_thing(&game, FormId(0x0100_0400), 0);
        write(THE_WORKBENCH, 0, handle(&game, bench));
        write(THE_ITEM, 0, 0_u32);
        write(SINK_DEPTH, 0, f32::from(u8::from(is_sunk)));
        write(HAS_GROUND, 0, is_sunk);
        write(STATUS, 0, IS_FINE);
        let fits = call!(game, 0x1_4020_8cc0, fn(Object) -> bool, thing);
        let [only_dirt, only_water, allows_water] = values;
        let ground = Ground::of_thing(is_wire, only_dirt, only_water, allows_water);
        let spot = Spot { height, water: water[0].or(water[1]), touching: &touching, is_dirt, is_sunk };
        let problem = if is_inside { ground.problem(&spot) } else { Some(Problem::Outside) };
        prop_assert_eq!((status_of(problem), problem.is_none()), (read::<u8>(STATUS, 0), fits));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_things_keep_room_clear(
        kind in prop::option::of(prop::sample::select(vec![KeepsClear::Turret, KeepsClear::Marked, KeepsClear::Plant])),
        is_person in any::<bool>(),
        radius in 0.0_f32..128.0,
        seed in any::<u32>(),
    ) {
        const KEYWORD: usize = 0x1_458e_0020;
        const MODEL: usize = 0x460 / 8;
        const FORM_TYPE: usize = 0x1a;
        const ACTOR: u8 = 0x41;
        const PLANT: u8 = 0x29;
        let game = alone();
        if read::<Object>(KEYWORD, 0) == 0 {
            write(KEYWORD, 0, game.create_form(Keyword::TAG).unwrap().address);
        }
        let limits: ClearLimits = game.settings(seed);
        let base = room(0x200);
        let thing = make_thing(&game, FormId(0x0100_0500), base);
        change_functions(thing, 0, &[(MODEL, model as *const c_void)]);
        // People never count, and plants with the keyword have the radius for it.
        let is_turret = kind == Some(KeepsClear::Turret);
        if is_turret || is_person {
            write(thing, FORM_TYPE, ACTOR);
        }
        match kind {
            Some(KeepsClear::Turret) => {
                world().machines.insert(thing);
            }
            Some(KeepsClear::Marked) => {
                world().keywords.insert((thing, read(KEYWORD, 0)));
            }
            Some(KeepsClear::Plant) => write(base, FORM_TYPE, PLANT),
            None => {}
        }
        let shape = room(0x100);
        write(shape, 0xbc, radius);
        give(Given { shape, ..Given::default() });
        let theirs = call!(game, 0x1_4020_5540, fn(Object) -> f32, thing);
        assert_same!(kind.map_or(0.0, |kind| limits.radius(kind, radius)), theirs);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_wires_are_fine(
        half_size in [0.0_f32..700.0, 0.0_f32..700.0, 0.0_f32..700.0],
        goes_through_things in prop::bool::weighted(0.1),
        new in prop::option::of((prop::bool::weighted(0.1), 0_usize..3)),
        seed in any::<u32>(),
    ) {
        /// Whether the last wire went through something.
        const GOES_THROUGH: usize = 0x1_458d_f5ea;
        const THE_ITEM: usize = 0x1_458d_f96c;
        const ENDS: [usize; 2] = [0x1_458d_fdb4, 0x1_458d_fdb8];
        let mut game = alone();
        let limits: WireLimits = game.settings(seed);
        let base = wire_base(&game);
        let wire = make_thing(&game, FormId(0x0100_0600), base);
        let things = [0x0100_0601, 0x0100_0602].map(|id| make_thing(&game, FormId(id), 0));
        call!(
            game,
            0x1_4009_a800,
            fn(Object, *const f32, *const f32, &[f32; 3], *const u8),
            extra(wire),
            ptr::null(),
            ptr::null(),
            &half_size,
            ptr::null()
        );
        write(GOES_THROUGH, 0, goes_through_things);
        write(THE_ITEM, 0, if new.is_some() { handle(&game, wire) } else { 0 });
        // Nothing, the same thing twice, or two things.
        let ends = match new {
            Some((_, 1)) => [things[0]; 2],
            Some((_, 2)) => things,
            _ => [0; 2],
        };
        for (place, end) in ENDS.into_iter().zip(ends) {
            write(place, 0, if end == 0 { 0 } else { handle(&game, end) });
        }
        let new = new.map(|(is_double, ends)| NewWire { is_double, has_ends: ends == 2 });
        give(Given { is_double: new.is_some_and(|new| new.is_double), ..Given::default() });
        let mut fits = false;
        with_stand_in(&mut game, 0x1_4020_09a0, has_wire as *const c_void, |game| {
            fits = call!(game, 0x1_401f_bf00, fn(Object) -> bool, wire);
        });
        let problem = limits.problem(Vec3::from_array(half_size), goes_through_things, new);
        prop_assert_eq!((status_of(problem), problem.is_none()), (read::<u8>(STATUS, 0), fits));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn wires_sag_the_same(distance in 0.0_f32..1500.0, seed in any::<u32>()) {
        let game = alone();
        let limits: WireLimits = game.settings(seed);
        let squared = distance * distance;
        assert_same!(limits.slack(squared), call!(game, 0x1_401f_ff50, fn(f32) -> f32, squared));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn wires_reach_as_far(places in [place(), place()], scale in 1.0_f32..16.0, seed in any::<u32>()) {
        let mut game = alone();
        let limits: WireLimits = game.settings(seed);
        let places = places.map(|place| place * scale);
        let things = [0, 1].map(|number| {
            let thing = make_thing(&game, FormId(0x0100_0700 + number as u32), 0);
            write(thing, POSITION, places[number].to_array());
            thing
        });
        let mut theirs = false;
        with_stand_in(&mut game, 0x1_4020_0080, wire_point as *const c_void, |game| {
            theirs = call!(game, 0x1_4021_4e10, fn(Object, Object) -> bool, things[0], things[1]);
        });
        prop_assert_eq!(limits.reaches(places[0], places[1]), theirs);
    }
}
