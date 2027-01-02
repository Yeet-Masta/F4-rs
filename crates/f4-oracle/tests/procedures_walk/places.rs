//! Positions in cells, and navigation meshes, as the game has them.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::c_void,
};

use f4_ai::packages::{places::Space, tree::walk::order::Where};
use f4_forms::{Link, form::FormId, navmesh::Place};
use f4_navigation::{Footing, PathPoint};
use glam::Vec3;

use crate::{
    events::{asked, did},
    memory::{Address, get, object, put},
};

/// Where a `BSPathingLocation` has its mesh, its cell and its triangle.
const MESH: usize = 0x10;
const CELL: usize = 0x20;
const TRIANGLE: usize = 0x28;
/// Where a cell has its number here.
const NUMBER: usize = 0x10;
const NO_TRIANGLE: u16 = u16::MAX;
/// How large a point of a way is, and where it has the tangent.
const POINT: usize = 0x48;
const TANGENT: usize = 0x38;

thread_local! {
    /// Whether positions are on a triangle now.
    static HAS_TRIANGLES: Cell<bool> = const { Cell::new(true) };
}

pub fn set_triangles(are_there: bool) {
    HAS_TRIANGLES.set(are_there);
}

pub fn has_triangles() -> bool {
    HAS_TRIANGLES.get()
}

/// The cell with a number.
pub fn place(number: u32) -> Place {
    Place::Cell(Some(Link::new(FormId(number))))
}

pub fn number(place: Place) -> f32 {
    match place {
        Place::Cell(Some(cell)) => cell.id.0 as f32,
        _ => 0.0,
    }
}

/// The space with a number: a room above 0, and a world below.
pub fn space(number: i32) -> Option<Space> {
    match number {
        0 => None,
        1.. => Some(Space::Room(Link::new(FormId(number as u32)))),
        _ => Some(Space::World(Link::new(FormId(number.unsigned_abs())))),
    }
}

pub fn number_of_space(space: Option<Space>) -> i32 {
    match space {
        None => 0,
        Some(Space::Room(cell)) => cell.id.0 as i32,
        Some(Space::World(world)) => -(world.id.0 as i32),
    }
}

/// The number of the space that the game means by a cell and a world. A world is no object here, but twice its number, and
/// one more if companions are not put there.
pub fn space_of_game(cell: Address, world: Address) -> i32 {
    if world != 0 {
        -((world / 2) as i32)
    } else if cell != 0 {
        get(cell, NUMBER)
    } else {
        0
    }
}

pub fn numbers(place: &Where) -> [f32; 4] {
    let Vec3 { x, y, z } = place.position;
    [x, y, z, number_of_space(place.space) as f32]
}

/// Fills a `BSPathingLocation` with a position in a space. The cells of worlds have objects of their own.
pub fn write_where(location: Address, position: Vec3, space: i32) {
    thread_local!(static CELLS: RefCell<HashMap<(i32, [i32; 2]), Address>> = RefCell::default());
    let square = position.truncate() / 4096.0;
    let square = if space < 0 { [square.x.floor() as i32, square.y.floor() as i32] } else { [0, 0] };
    let cell = CELLS.with_borrow_mut(|cells| {
        *cells.entry((space, square)).or_insert_with(|| {
            let cell = Box::leak(Box::new([0_u64; 4])).as_mut_ptr().expose_provenance();
            put(cell, NUMBER, space);
            cell
        })
    });
    put(cell, 8, 0x1000_u32);
    put(location, 0, [0_u64; 6]);
    put(location, 0, position.to_array());
    put(location, CELL, if space == 0 { 0 } else { cell });
}

/// The place that a `BSPathingLocation` stands for.
pub fn where_of_game(location: Address) -> Where {
    let cell: Address = get(location, CELL);
    Where { position: vector(location), space: space(if cell == 0 { 0 } else { get(cell, NUMBER) }) }
}

pub fn vector(address: Address) -> Vec3 {
    Vec3::from_array(get(address, 0))
}

/// The position and the cell of a `BSPathingLocation`.
pub fn read(location: Address) -> (Vec3, f32) {
    let cell: Address = get(location, CELL);
    (vector(location), if cell == 0 { 0.0 } else { get::<u32>(cell, NUMBER) as f32 })
}

/// A cell that is never freed by the game.
fn cell(number: u32) -> Address {
    let cell = object(0x20);
    put(cell, 8, 0x100_u32);
    put(cell, NUMBER, number);
    cell
}

/// Fills a `BSPathingLocation`.
pub fn write(location: Address, position: Vec3, number: u32, mesh: Address) {
    put(location, 0, [0_u64; 6]);
    put(location, 0, position.to_array());
    put(location, MESH, mesh);
    put(location, CELL, cell(number));
    put(location, TRIANGLE, if has_triangles() { 0 } else { NO_TRIANGLE });
}

/// The `BSNavmesh` of all tests: two triangles, of which the second is under water.
pub struct Mesh;

impl Mesh {
    pub const CORNERS: [[Vec3; 3]; 2] = [
        [Vec3::new(10.0, 20.0, 3.0), Vec3::new(400.0, 50.0, 9.0), Vec3::new(-30.0, 700.0, -20.0)],
        [Vec3::new(-800.0, 20.0, 30.0), Vec3::new(40.0, -500.0, 90.0), Vec3::new(-300.0, -70.0, 50.0)],
    ];

    pub fn build() -> Address {
        let (mesh, corners, triangles) = (object(0x200), object(6 * 12), object(2 * 24));
        for (index, corner) in Self::CORNERS.as_flattened().iter().enumerate() {
            put(corners, index * 12, corner.to_array());
            put(triangles, index / 3 * 24 + index % 3 * 2, index as u16);
        }
        put(triangles, 24 + 0x14, 4_u32);
        put(mesh, 8, 0x100_u32);
        put(mesh, 0x10, corners);
        put(mesh, 0x28, triangles);
        put(mesh, 0x38, 2_u32);
        mesh
    }
}

/// A `BSPathingSolution` with these points, in cells with the numbers from 1.
pub fn way(points: &[PathPoint], mesh: Address) -> Address {
    let (way, list) = (object(0xb0), object(points.len().max(1) * POINT));
    for (index, point) in points.iter().enumerate() {
        let at = list + index * POINT;
        let mesh = if point.footing == Footing::Unknown { 0 } else { mesh };
        write(at, point.position, index as u32 + 1, mesh);
        put(at, TRIANGLE, u16::from(point.is_in_water));
        put(at, TANGENT, point.tangent.to_array());
    }
    put(way, 0, 0x100_u32);
    put(way, 0x90, list);
    put(way, 0xa0, points.len() as u32);
    way
}

/// What replaces functions of the game.
pub const STAND_INS: &[(usize, *const c_void)] = &[
    (0x1_4248_9110, with_hint as _),
    (0x1_4248_9ab0, find_triangle as _),
    (0x1_4248_9830, mesh_of as _),
    (0x1_4248_af80, is_close as _),
];

/// Stands for the constructor of a location from a position, near another one.
unsafe extern "win64" fn with_hint(location: Address, position: Address, hint: Address) -> Address {
    let (position, (_, number)) = (vector(position), read(hint));
    write(location, position, number as u32, get(hint, MESH));
    location
}

/// Stands for `BSPathingLocation::ResolveNavMeshInfo`.
unsafe extern "win64" fn find_triangle(location: Address, _: Address) -> bool {
    put(location, TRIANGLE, if has_triangles() { 0 } else { NO_TRIANGLE });
    has_triangles()
}

/// Stands for `BSPathingLocation::GetNavMesh`.
unsafe extern "win64" fn mesh_of(location: Address, found: *mut Address) -> bool {
    let mesh: Address = get(location, MESH);
    if mesh != 0 {
        put(mesh, 8, 0x100_u32);
    }
    // SAFETY: the game passes room for a pointer.
    unsafe { found.write(mesh) };
    mesh != 0
}

/// Stands for `BSPathingLocation::IsCloseTo`, as `Pathing::IsCloseTo` does it.
unsafe extern "win64" fn is_close(one: Address, other: Address, distance: f32) -> bool {
    let (one, other) = (where_of_game(one), where_of_game(other));
    one.space.is_some()
        && one.space == other.space
        && one.position.distance_squared(other.position) <= distance * distance
}

/// How high the water is at a position. Both sides ask for it.
pub fn water_at(position: Vec3) -> f32 {
    asked("water", position.to_array()).between(-300.0, 300.0)
}

pub unsafe extern "win64" fn water_height(_: Address, location: Address) -> f32 {
    water_at(read(location).0)
}

/// Notes where somebody is put.
pub fn is_put(position: Vec3, number: f32, angles: Vec3) {
    did("put", position.to_array().into_iter().chain([number]).chain(angles.to_array()));
}
