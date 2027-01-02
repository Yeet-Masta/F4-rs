//! Paths for both programs.

use std::cell::RefCell;

use f4_navigation::{Footing, PathPoint};
use glam::Vec3;

use crate::original::Choices;

pub type Address = *mut std::ffi::c_void;

thread_local! {
    /// All memory for objects of the game since the last [`forget_memory`].
    static MEMORY: RefCell<Vec<Box<[u128]>>> = const { RefCell::new(Vec::new()) };
}

/// Frees what the test before has made.
pub fn forget_memory() {
    MEMORY.take();
}

/// Memory for an object of the game, which is all 0.
pub fn memory(size: usize) -> Address {
    let mut memory = vec![0u128; size.div_ceil(16)].into_boxed_slice();
    let address = memory.as_mut_ptr().cast();
    MEMORY.with_borrow_mut(|all| all.push(memory));
    address
}

/// Writes a value into an object of the game.
pub fn put<T>(object: Address, offset: usize, value: T) {
    // SAFETY: the objects are made by `memory` and larger than all offsets that are used here.
    unsafe { object.byte_add(offset).cast::<T>().write_unaligned(value) };
}

/// Reads a value from an object of the game.
pub fn get<T: Copy>(object: Address, offset: usize) -> T {
    // SAFETY: as for `put`.
    unsafe { object.byte_add(offset).cast::<T>().read_unaligned() }
}

/// So many users that the game never frees it.
pub const MANY_USERS: u32 = 1 << 30;

/// The size of a `BSPathingNode`.
pub const NODE: usize = 0x48;

/// A `BSPathingSolution` with these points.
pub fn solution(points: &[PathPoint]) -> Address {
    let solution = memory(0xb0);
    put(solution, 0, MANY_USERS);
    let nodes = memory(NODE * points.len().max(1));
    for (number, point) in points.iter().enumerate() {
        put(nodes, NODE * number, point.position.to_array());
        put(nodes, NODE * number + 0x28, u16::MAX);
        put(nodes, NODE * number + 0x38, point.tangent.to_array());
    }
    put(solution, 0x90, nodes);
    put(solution, 0x98, points.len() as u32);
    put(solution, 0xa0, points.len() as u32);
    solution
}

/// A path as the builder makes them: from point to point, with tangents that are about as long as the way there.
pub fn any_points(choices: &mut Choices, most: u32) -> Vec<PathPoint> {
    let count = choices.0.below(most) + 1;
    let mut position = choices.vector(500.0);
    let mut heading = choices.angle();
    let is_level = choices.one_in(2);
    let point = |position, tangent| PathPoint {
        footing: Footing::Unknown,
        position,
        tangent,
        is_in_water: false,
        action: None,
        is_not_loaded: false,
    };
    (0..count)
        .map(|_| {
            let length = if choices.one_in(8) { choices.between(0.0, 12.0) } else { choices.between(10.0, 400.0) };
            let way = Vec3::new(heading.sin(), heading.cos(), 0.0);
            let strength = if choices.one_in(8) { 0.0 } else { length * choices.between(0.3, 1.5) };
            let here = point(position, way * strength);
            heading += if choices.one_in(3) { 0.0 } else { choices.between(-1.8, 1.8) };
            position += Vec3::new(heading.sin(), heading.cos(), 0.0) * length;
            position.z += if is_level { 0.0 } else { choices.between(-0.5, 0.5) * length };
            here
        })
        .collect()
}

extern "win64" fn unknown<const PLACE: usize>(_: Address) -> usize {
    eprintln!("the game calls function {PLACE} of an object, which has no answer");
    std::process::abort()
}

/// Functions that say where they are in a table, and end the program.
macro_rules! unknown {
    ($($place:literal)*) => { [$(unknown::<$place> as *const std::ffi::c_void),*] };
}

/// An object with a table of functions, which are at these places.
pub fn object(functions: &[(usize, *const std::ffi::c_void)]) -> Address {
    let unknown = unknown!(
        0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35 36 37 38 39
    );
    let table = memory(unknown.len() * 8);
    put(table, 0, unknown);
    for &(index, function) in functions {
        put(table, index * 8, function);
    }
    let object = memory(0x40);
    put(object, 0, table);
    put(object, 8, MANY_USERS);
    object
}
