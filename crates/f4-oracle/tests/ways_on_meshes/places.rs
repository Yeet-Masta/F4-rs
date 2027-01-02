//! Where somebody stands, and where they could stand: the searches of the game and ours on the same meshes.

use std::{cell::RefCell, ffi::c_void, sync::OnceLock};

use f4_ai::movement::travel::{
    land::{Land, Standing},
    spot::{Ground as _, Stance},
};
use f4_core::random::Random;
use f4_forms::{Link, form::FormId, navmesh::Place};
use f4_navigation::{
    ClosedDoors, Footing, Hazard, HazardKind, Location, Moves, PathPoint, Reach, Walker,
    requests::{Pick, Roads, Room, Stroll},
};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use crate::{
    MESH_OF_INFO, PATHING,
    ground::{Ground, LOADED},
    original::{Address, MANY_USERS, begin, bits, call, get, memory, part, put, replace},
    some_meshes,
    world::{GameSpot, Maps, locks, spot},
};

thread_local! {
    /// The random numbers that the game gets.
    static RANDOM: RefCell<Random> = RefCell::new(Random::new(1));
}

mod answers {
    use super::*;

    pub unsafe extern "win64" fn below(count: u32) -> u32 {
        RANDOM.with_borrow_mut(|random| random.below(count))
    }

    pub unsafe extern "win64" fn between(least: f32, most: f32) -> f32 {
        RANDOM.with_borrow_mut(|random| random.between(least, most))
    }

    pub unsafe extern "win64" fn unit() -> f32 {
        RANDOM.with_borrow_mut(Random::unit)
    }

    /// `Pathing::GetAllLoadedNavmeshes`, which gives the descriptions of the meshes in the order of their addresses.
    pub unsafe extern "win64" fn all_loaded(_: Address, list: Address) -> bool {
        /// The function that puts one into such a list, where it belongs.
        const ADD: usize = 0x1_4077_20c0;
        let loaded = LOADED.lock().unwrap().clone();
        for mesh in loaded {
            // SAFETY: a mesh has its description there, and the signature is that of the original.
            unsafe {
                let info = std::ptr::with_exposed_provenance::<usize>(mesh + crate::INFO);
                let add: unsafe extern "win64" fn(Address, *const usize) -> u32 = std::mem::transmute(ADD);
                add(list, info);
            }
        }
        true
    }
}

/// Gives the game the random numbers of this test, and what its searches ask for beside the meshes.
fn prepare(game: &mut Game) {
    replace! { game,
        0x1_41b1_2c80 => answers::below,
        0x1_41b1_2e50 => answers::between,
        0x1_41b1_2ec0 => answers::unit,
    }
}

/// Where the game has its only `BSPathingCellManager`.
const CELLS: usize = 0x1_45a0_60e0;

/// A table of functions that stays, with one of them replaced. The object that it is for may be used by any test.
fn with_function(table: Address, count: usize, number: usize, function: usize) -> Address {
    let mut functions: Vec<usize> = (0..count).map(|number| get(table, 8 * number)).collect();
    functions.resize(count.max(number + 1), 0);
    functions[number] = function;
    functions.leak().as_mut_ptr().cast()
}

/// Lets the game's `BSPathing` say which meshes are loaded, and lets its `BSPathingCellManager` find those to which one
/// gets from somewhere close by. That is the game's own function, and asks nobody else.
fn show_loaded(game: &Game) {
    const FIND_CONNECTED: usize = 0x1_4076_baf0;
    static TABLES: OnceLock<[usize; 2]> = OnceLock::new();
    // SAFETY: the test world has put both objects there, with so many functions.
    unsafe {
        let [pathing, cells] = [PATHING, CELLS].map(|place| *game.global::<Address>(place));
        let tables = TABLES.get_or_init(|| {
            let loaded = with_function(get(pathing, 0), 3, 3, answers::all_loaded as *const () as usize);
            [loaded, with_function(get(cells, 0), 10, 7, FIND_CONNECTED)].map(|table| table.expose_provenance())
        });
        put(pathing, 0, tables[0]);
        put(cells, 0, tables[1]);
    }
}

/// Tries some questions on the meshes around some places. `ask` gets the meshes, and says whether there was an answer.
fn compare(one_of: usize, times: usize, mut ask: impl FnMut(&Ground, &mut Random) -> bool) {
    let mut counts = [0; 2];
    for number in some_meshes(one_of) {
        let mut game = game();
        begin();
        prepare(&mut game);
        let mut random = Random::new(number);
        let Some(ground) = Ground::load(game, number, 4, &mut random) else { continue };
        show_loaded(&ground.game);
        for _ in 0..times {
            counts[usize::from(ask(&ground, &mut random))] += 1;
        }
    }
    println!("{counts:?}");
    // Both happen: an answer, and none.
    assert!(counts.iter().all(|count| *count > 20), "{counts:?}");
}

fn place_of(ground: &Ground, at: &Location) -> Place {
    ground.maps.map.info(Link::new(FormId(ground.number(at.at.mesh())))).unwrap().place.unwrap()
}

fn any_walker(random: &mut Random) -> Walker {
    let all = [
        Moves::WALK,
        Moves::WALK | Moves::SWIM,
        Moves::SWIM,
        Moves::WALK | Moves::LARGE,
        Moves::WALK | Moves::FLOAT,
        Moves::WALK | Moves::SWIM,
    ];
    Walker {
        radius: [10.0, 35.0, 35.0, 90.0][random.below(4) as usize],
        height: 128.0,
        moves: all[random.below(6) as usize],
        closed_doors: [ClosedDoors::Avoid, ClosedDoors::Open, ClosedDoors::IfAllowed][random.below(3) as usize],
    }
}

fn any_offset(random: &mut Random, far: f32) -> Vec3 {
    Vec3::new(random.signed_unit(), random.signed_unit(), random.signed_unit() * 0.2) * far
}

fn any_hazards(around: Vec3, random: &mut Random) -> Vec<Hazard> {
    let hazard = |random: &mut Random| {
        let position = around + any_offset(random, 300.0);
        let kind = match random.below(4) {
            0 => HazardKind::Line(position + any_offset(random, 300.0)),
            1 => HazardKind::Blocked,
            _ => HazardKind::Sphere,
        };
        Hazard { position, radius: random.between(20.0, 250.0), cost: random.between(0.5, 90.0), kind }
    };
    (0..random.below(4)).map(|_| hazard(random)).collect()
}

/// A `BSPathingAvoidNodeArray`.
fn list(hazards: &[Hazard]) -> Address {
    const SIZE: usize = 0x24;
    let nodes = memory(SIZE * hazards.len().max(1));
    for (number, hazard) in hazards.iter().enumerate() {
        let (kind, end) = match hazard.kind {
            HazardKind::Sphere => (0_u32, Vec3::ZERO),
            HazardKind::Line(end) => (1, end),
            HazardKind::Blocked => (2, Vec3::ZERO),
        };
        let node = part(nodes, SIZE * number);
        put(node, 0, [hazard.position.to_array(), end.to_array()]);
        put(node, 0x18, [hazard.radius, hazard.cost]);
        put(node, 0x20, kind);
    }
    let all = memory(0x20);
    put(all, 0, nodes);
    put(all, 8, hazards.len() as u32);
    put(all, 0x10, hazards.len() as u32);
    put(all, 0x18, MANY_USERS);
    all
}

/// Whether a place that the game gave is the same as ours, mesh and triangle included.
fn same_location(ground: &Ground, ours: &Location, theirs: &GameSpot) -> bool {
    bits(ours.position) == bits(Vec3::from(theirs.position))
        && ground.number(ours.at.mesh()) == Maps::id(theirs.mesh)
        && ours.at.triangle() == theirs.triangle
}

#[test]
#[ignore = "needs the game"]
fn people_find_the_same_places_nearby() {
    /// Where a request to get close to something has what it adds to others.
    const APART_FROM: usize = 0x148;
    const DISTANCES: usize = 0x178;
    const FLAGS: usize = 0x180;
    /// A flag of places that are nowhere.
    const IS_NOWHERE: u8 = 2;
    compare(60, 24, |ground, random| {
        let from = ground.any_place(random);
        let walker = any_walker(random);
        let hazards = any_hazards(from.position, random);
        let least = random.between(0.0, 600.0);
        let roads = [Roads::Any, Roads::Any, Roads::Only, Roads::Never][random.below(4) as usize];
        let pick = match random.below(4) {
            0 => Pick::ByMiddle,
            1 => Pick::Anywhere(None),
            2 => Pick::Anywhere(Some(from.position + any_offset(random, 300.0))),
            _ => Pick::Anywhere(Some(from.position)),
        };
        let wanted = Stroll {
            from: from.position,
            place: place_of(ground, &from),
            distance: [least, least + random.between(10.0, 900.0)],
            roads,
            pick,
            hazards: &hazards,
        };

        let request = memory(0x190);
        let game = &*ground.game;
        call!(game, 0x1_4078_e5e0, (Address) -> Address, request);
        put(request, 8, MANY_USERS);
        put(request, 0x10, spot(wanted.from, wanted.place));
        let apart = if let Pick::Anywhere(apart) = pick { apart } else { None };
        let mut apart_from = spot(apart.unwrap_or_default(), wanted.place);
        apart_from.flags |= if apart.is_none() { IS_NOWHERE } else { 0 };
        put(request, APART_FROM, apart_from);
        put(request, DISTANCES, wanted.distance);
        put(request, FLAGS, [roads == Roads::Only, roads == Roads::Never, pick != Pick::ByMiddle, false]);
        put(request, 0x98, if hazards.is_empty() { std::ptr::null_mut() } else { list(&hazards) });
        put(request, 0xc0, [walker.radius, walker.height]);
        let (doors, keys) = match walker.closed_doors {
            ClosedDoors::Avoid => (2_u32, 0),
            ClosedDoors::Open => (1, 0),
            ClosedDoors::IfAllowed => (3, locks()),
        };
        put(request, 0xd0, keys);
        put(request, 0xd8, doors << 2 | 1);
        put(request, 0xdc, walker.moves.bits());
        let seed = random.number();
        RANDOM.set(Random::new(seed));
        let nowhere = [f32::MAX; 3];
        let place = memory(0x10);
        put(place, 0, nowhere);
        let pointer = memory(0x10);
        put(pointer, 0, request);
        let has_way =
            call!(game, 0x1_4076_8f60, (Address, Address, Address) -> bool, std::ptr::null_mut(), pointer, place);
        // If there is none, the game leaves the place as it is.
        let was_found: bool = get(request, FLAGS + 3);
        let theirs = (if pick == Pick::ByMiddle { has_way } else { was_found })
            .then(|| bits(Vec3::from(get::<[f32; 3]>(place, 0))));

        let ours = ground.builder(&walker).stroll(&wanted, &mut Random::new(seed));
        assert_eq!(ours.map(|ours| bits(ours.position)), theirs, "{wanted:?} {walker:?}");
        ours.is_some()
    });
}

#[test]
#[ignore = "needs the game"]
fn people_find_the_same_room() {
    compare(40, 24, |ground, random| {
        let from = ground.any_place(random);
        let walker = any_walker(random);
        let position = from.position + if random.below(6) == 0 { Vec3::Z * 500.0 } else { Vec3::ZERO };
        let hazards = any_hazards(position, random);
        let wanted = Room {
            from: position,
            place: place_of(ground, &from),
            within: [60.0, 512.0, 2000.0][random.below(3) as usize],
            radius: random.between(5.0, 120.0),
            hazards: &hazards,
            in_water: random.below(2) == 0,
        };
        let ours = ground.builder(&walker).room(&wanted);
        let (start, found) = (memory(0x30), memory(0x30));
        put(start, 0, spot(wanted.from, wanted.place));
        put(found, 0, spot(Vec3::MAX, Place::Cell(None)));
        let avoided = if hazards.is_empty() { std::ptr::null_mut() } else { list(&hazards) };
        let was_found = call!(
            &ground.game,
            0x1_4076_ca50,
            (Address, Address, f32, f32, Address, Address, u8, bool) -> bool,
            std::ptr::null_mut(),
            start,
            wanted.within,
            wanted.radius,
            found,
            avoided,
            walker.moves.bits(),
            wanted.in_water
        );
        assert_eq!(ours.is_some(), was_found, "{wanted:?} {walker:?} {ours:?}");
        if let Some(ours) = ours {
            let theirs = get::<GameSpot>(found, 0);
            assert!(same_location(ground, &ours, &theirs), "{ours:?} and not {theirs:?}");
        }
        was_found
    });
}

#[test]
#[ignore = "needs the game"]
fn people_stand_on_the_same_ground() {
    compare(40, 60, |ground, random| {
        let at = ground.any_place(random);
        let place = place_of(ground, &at);
        let walker = any_walker(random);
        let (map, meshes, settings) = (&ground.maps.map, &ground.meshes, &ground.settings);
        let land = Land { map, meshes, surroundings: &ground.world, settings };
        let standing = Standing { land, place };
        let position = at.position + any_offset(random, 60.0);
        let water = position.z + random.between(-50.0, 50.0);
        let stance = Stance::new(position, walker.moves, water);
        let ours = standing.find(&stance);

        // `FindTriangleForLocationTraversableFilter`, or the one for water, as the game makes them for a person.
        let game = &*ground.game;
        let filter = memory(0x20);
        let below = if walker.moves.contains(Moves::FLOAT) { f32::MAX } else { 0.0 };
        if let Some(water) = stance.water {
            let create = 0x1_4248_c6e0;
            // SAFETY: the signature is that of the original.
            unsafe {
                game.function::<unsafe extern "win64" fn(Address, f32, u8, f32, f32) -> Address>(create)(
                    filter,
                    water,
                    walker.moves.bits(),
                    below,
                    64.0,
                )
            };
        } else {
            call!(game, 0x1_4248_c5c0, (Address, u8, f32, f32) -> Address, filter, walker.moves.bits(), below, 64.0);
        }
        let theirs = memory(0x30);
        put(theirs, 0, spot(position, place));
        call!(game, 0x1_4248_9ab0, (Address, Address) -> bool, theirs, filter);
        let found: GameSpot = get(theirs, 0);
        let mesh = (found.mesh != 0).then(|| Maps::id(found.mesh));
        assert_eq!(ours.mesh.map(|mesh| mesh.id.0), mesh, "{stance:?}");
        assert_eq!(ours.triangle.unwrap_or(u16::MAX), found.triangle, "{stance:?}");

        let range = memory(0x10);
        let has_range = call!(game, 0x1_4248_9490, (Address, Address) -> bool, theirs, range);
        let span = standing.span(&ours);
        let range = get::<[f32; 2]>(range, 0);
        assert_eq!(span.is_some(), has_range, "{ours:?}");
        // The game adds the parts of the height up in another order.
        let is_close = |span: [f32; 2]| (0..2).all(|end| (span[end] - range[end]).abs() < 0.01);
        assert!(span.is_none_or(is_close), "{span:?} and not {range:?}");

        // Somebody who goes on a little, and who is asked whether they are still on the same triangle.
        if let Some(triangle) = ours.triangle {
            let next = position + any_offset(random, 90.0) * [0.2, 1.0, 4.0][random.below(3) as usize];
            // SAFETY: a description has its mesh there.
            let mesh = unsafe { *game.global::<Address>(found.mesh + MESH_OF_INFO) };
            let (goal, rise) = (memory(0x10), memory(0x10));
            put(goal, 0, next.to_array());
            let is_on = call!(
                game,
                0x1_424b_3180,
                (Address, u16, Address, Address) -> bool,
                mesh,
                triangle,
                goal,
                rise
            );
            let theirs = is_on.then(|| get::<f32>(rise, 0));
            assert_eq!(standing.rise(&ours, next), theirs, "{ours:?} {next}");
        }
        ours.triangle.is_some()
    });
}

#[test]
#[ignore = "needs the game"]
fn people_have_the_same_ground_around_them() {
    compare(40, 40, |ground, random| {
        let at = ground.any_place(random);
        let place = place_of(ground, &at);
        let walker = any_walker(random);
        let position = at.position + any_offset(random, 50.0);
        let radius = random.between(0.0, 90.0);
        let hint = PathPoint {
            footing: Footing::Triangle(at.at),
            position: at.position,
            tangent: Vec3::ZERO,
            is_in_water: false,
            action: None,
            is_not_loaded: false,
        };
        let builder = ground.builder(&walker);
        let ours = f4_ai::movement::travel::ahead::start(&builder, position, &hint, place, radius);

        let game = &*ground.game;
        let (known, next, there) = (memory(0x30), memory(0x30), memory(0x10));
        // SAFETY: a mesh that is loaded has its description.
        let info = ground.maps.infos[&ground.number(at.at.mesh())];
        let mut from = spot(at.position, place);
        (from.mesh, from.meshes, from.triangle) = (info, 0, at.at.triangle());
        put(known, 0, from);
        put(there, 0, position.to_array());
        call!(game, 0x1_4248_9110, (Address, Address, Address) -> Address, next, there, known);
        let theirs = call!(game, 0x1_4248_acf0, (Address, f32) -> bool, next, radius);
        assert_eq!(ours.is_some(), theirs, "{at:?} {position} {radius}");
        theirs
    });
}

#[test]
#[ignore = "needs the game"]
fn the_closest_places_on_meshes_are_the_same() {
    compare(40, 40, |ground, random| {
        let at = ground.any_place(random);
        let place = place_of(ground, &at);
        let far = [10.0, 300.0, 3000.0][random.below(3) as usize];
        let position = at.position + any_offset(random, far);
        let (map, meshes, settings) = (&ground.maps.map, &ground.meshes, &ground.settings);
        let land = Land { map, meshes, surroundings: &ground.world, settings };
        let ours = land.closest(place, position, &Reach::USUAL);
        let game = &*ground.game;
        let from = spot(position, place);
        let (cell, wanted, found) = (memory(0x10), memory(0x10), memory(0x10));
        put(cell, 0, from.cell);
        put(wanted, 0, position.to_array());
        let has_place = call!(
            game,
            0x1_4076_8b20,
            (Address, Address, Address, Address) -> bool,
            std::ptr::null_mut(),
            cell,
            wanted,
            found
        );
        let theirs = has_place.then(|| bits(Vec3::from(get::<[f32; 3]>(found, 0))));
        assert_eq!(ours.map(|ours| bits(ours.position)), theirs, "{position}");
        ours.is_some()
    });
}
