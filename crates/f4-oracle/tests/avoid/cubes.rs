//! What is in the way, as the game's physics says it.

use std::{cell::RefCell, ffi::c_void};

use f4_navigation::avoid::clearance::{Cube, Finding, Probe, Touch};
use f4_oracle::game::game;
use glam::{Mat3, Vec3};

use super::{
    doors::{self, Yard, link, number_of},
    original::{Address, Choices, begin, call, get, is_complete, memory, object, part, put},
    people::{CELL, StandIns},
};

thread_local! {
    /// What touches the cube, each with its material and the number of its door.
    static TOUCHES: RefCell<Vec<(u32, u32)>> = const { RefCell::new(Vec::new()) };
    /// The cube for which the game has asked.
    static ASKED: RefCell<Option<Asked>> = const { RefCell::new(None) };
}

/// The corners of a shape, in its own space, and where that is. Both are in the units of the physics.
#[derive(Clone, Copy, Debug)]
struct Asked {
    corners: [Vec3; 8],
    rotation: Mat3,
    position: Vec3,
}

/// The material that stands for stairs.
const STAIRS: u32 = 3;

/// `hknpWorld::getClosestPoints`, which adds what it finds to a list.
unsafe extern "win64" fn touches(_: Address, query: Address, transform: Address, found: Address) {
    /// Where a query has its shape, and that the distance to its corners from the place where that is noted.
    const SHAPE: usize = 0x20;
    const CORNERS: usize = 0x30;
    /// Where the list has its items, and how many there are. Each has its body and the key of a shape in that.
    const ITEMS: usize = 0x20;
    const COUNT: usize = 0x28;
    const ITEM: usize = 0x60;
    const BODY: usize = 0x40;
    const KEY: usize = 0x48;
    let shape = part(get::<Address>(query, SHAPE), CORNERS);
    let corners = part(shape, usize::from(get::<u16>(shape, 2)));
    let vector = |place: Address, number: usize| Vec3::from(get::<[f32; 3]>(place, number * 0x10));
    ASKED.replace(Some(Asked {
        corners: [0, 1, 2, 3, 4, 5, 6, 7].map(|number| vector(corners, number)),
        rotation: Mat3::from_cols(vector(transform, 0), vector(transform, 1), vector(transform, 2)),
        position: vector(transform, 3),
    }));
    let items = get::<Address>(found, ITEMS);
    TOUCHES.with_borrow(|touches| {
        for (number, (material, _)) in touches.iter().enumerate() {
            put(items, number * ITEM + BODY, number as u32);
            put(items, number * ITEM + KEY, *material);
        }
        put(found, COUNT, touches.len() as u32);
    });
}

unsafe extern "win64" fn nothing(_: Address) {}

/// The material of a shape, which is its key here.
unsafe extern "win64" fn material(_: Address, key: u32) -> u32 {
    key
}

unsafe extern "win64" fn is_stairs(material: u32) -> bool {
    material == STAIRS
}

/// What a body belongs to.
unsafe extern "win64" fn owner(body: Address) -> Address {
    get(body, 0)
}

/// `BSPathing` is asked for the door that an object belongs to.
pub unsafe extern "win64" fn door_of(_: Address, thing: usize, place: Address) -> bool {
    put(place, 0, doors::object_of(thing as u32));
    thing != 0
}

/// Gives back the physics of a cell.
unsafe extern "win64" fn world(cell: Address) -> Address {
    get(cell, WORLD)
}

/// Where a cell of the tests has its physics, and whether it is attached.
const WORLD: usize = 0x40;
const ATTACHED: usize = 0x48;

unsafe extern "win64" fn is_attached(cell: Address) -> bool {
    get(cell, ATTACHED)
}

/// A `PathingCell` with or without physics.
pub fn cell(has_physics: bool, is_attached_now: bool) -> Address {
    let cell = object(&[(7, world as *const c_void), (9, is_attached as *const c_void)]);
    put(cell, ATTACHED, is_attached_now);
    if has_physics {
        // Bodies get what they belong to later.
        let (physics, game_world) = (memory(0x800), memory(0x80));
        put(physics, 0x20, memory(BODY_SIZE * MOST));
        put(physics, 0x150, memory(0x600));
        put(game_world, 0x60, physics);
        put(cell, WORLD, game_world);
    }
    cell
}

/// Whether a cell has physics.
pub fn has_physics(cell: Address) -> bool {
    !get::<Address>(cell, WORLD).is_null()
}

/// The size of a body, and how many there are at most.
const BODY_SIZE: usize = 0x90;
const MOST: usize = 8;

/// Lets these things touch whatever somebody asks for in a cell.
pub fn show(cell: Address, touches: &[Touch]) {
    let numbers =
        touches.iter().map(|touch| (if touch.is_stairs { STAIRS } else { 1 }, touch.door.map_or(0, |door| door.id.0)));
    TOUCHES.replace(numbers.clone().collect());
    let game_world = get::<Address>(cell, WORLD);
    if game_world.is_null() {
        return;
    }
    let bodies = get::<Address>(get(game_world, 0x60), 0x20);
    for (number, (_, door)) in numbers.enumerate() {
        let owner = memory(0x20);
        put(owner, 0x10, door as usize);
        put(bodies, BODY_SIZE * number, owner);
    }
}

pub fn any_touches(choices: &mut Choices) -> Vec<Touch> {
    let count = choices.0.below(6);
    let door = |choices: &mut Choices| choices.0.below(5) + 1;
    (0..count)
        .map(|_| Touch { is_stairs: !choices.one_in(3), door: choices.one_in(4).then(|| link(door(choices))) })
        .collect()
}

/// The game's functions that these stand in for.
pub const REPLACED: [(usize, *const c_void); 7] = [
    (0x1_4151_ff30, touches as *const c_void),
    (0x1_41d6_d8d0, nothing as *const c_void),
    (0x1_41d6_d8f0, nothing as *const c_void),
    (0x1_41d6_d8b0, nothing as *const c_void),
    (0x1_41d8_c310, material as *const c_void),
    (0x1_41d8_f650, is_stairs as *const c_void),
    (0x1_41d7_f270, owner as *const c_void),
];

#[test]
#[ignore = "needs the game's executable"]
fn the_same_things_are_in_the_way() {
    let mut game = game();
    let _stand_ins = StandIns::new(&mut game, &[&REPLACED]);
    /// How many units of the physics a unit of the game is.
    const SCALE: usize = 0x1_4659_4a00;
    // SAFETY: a number in the image.
    let scale = unsafe { *game.global::<f32>(SCALE) };
    assert!((scale - 1.0 / 70.0).abs() < 1e-3, "{scale}");
    let mut kinds = [0; 4];
    for seed in 0..3000 {
        begin();
        doors::begin();
        let choices = &mut Choices::new(seed);
        doors::show(&game, &Yard::default());
        let touches = any_touches(choices);
        let has_world = !choices.one_in(10);
        let cell = cell(has_world, true);
        show(cell, &touches);

        let probe = Probe {
            position: choices.vector(4000.0),
            radius: choices.between(5.0, 60.0),
            height: choices.between(0.0, 60.0),
            heading: choices.between(-6.3, 6.3),
        };
        let query = memory(0x40);
        put(query, 0, probe.position);
        put(query, CELL, cell);
        put(query, 0x30, [probe.radius, probe.height, probe.heading]);
        let result = memory(0x10);
        let (manager, _) = (memory(0x40), ASKED.take());
        assert!(call!(game, 0x1_4253_0f70, (Address, Address, Address) -> bool, manager, query, result));
        let theirs = (get::<u32>(result, 0) == 0, get::<Address>(result, 8));
        if !has_world {
            // Nothing is in the way in a cell without physics.
            assert!(!theirs.0 && theirs.1.is_null() && ASKED.take().is_none());
            continue;
        }
        let finding: Finding = touches.iter().copied().collect();
        let door = (!theirs.1.is_null()).then(|| link(number_of(theirs.1)));
        assert_eq!(finding, Finding { is_blocked: theirs.0, door }, "{seed} {touches:?}");
        kinds[usize::from(finding.is_blocked) * 2 + usize::from(door.is_some())] += 1;

        let Cube { middle, half, rotation } = probe.cube();
        let asked = ASKED.take().unwrap();
        // Ours turns with the sines of the system, and the original with its own, which are within 3e-7.
        assert!(asked.rotation.abs_diff_eq(rotation, 2e-6), "{seed}: {} {rotation}", asked.rotation);
        assert_eq!((asked.position, half * scale), (middle * scale, asked.corners[0].x), "{seed}");
        for (number, corner) in asked.corners.iter().enumerate() {
            let sign = |bit: usize| if number & bit == 0 { 1.0 } else { -1.0 };
            assert_eq!(*corner, Vec3::new(sign(1), sign(2), sign(4)) * (half * scale), "{seed}");
        }
        assert!(is_complete(), "{seed}");
    }
    assert!(kinds.iter().all(|&count| count > 100), "{kinds:?}");
}
