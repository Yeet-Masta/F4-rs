//! Ways beside the meshes, which both programs leave to the physics. Here they are made up, and the same for both.

use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

use f4_ai::combat::ways::OffMeshes;
use f4_forms::{Link, form::FormId, navmesh::Place};
use f4_navigation::{Footing, Location, PathPoint, Stop};
use f4_oracle::{game::Game, records::GameForm};
use glam::Vec3;

use crate::world::{GameSpot, place_at, spot};

/// A number that looks like chance, but is always the same for the same place.
fn chance(place: Vec3) -> u32 {
    let bits = place.to_array().map(f32::to_bits);
    bits.into_iter().fold(7, |sum: u32, number| (sum ^ number).wrapping_mul(0x9e37_79b1).rotate_left(13))
}

/// The places on the way between two that are beside the meshes. For one in four there is no way.
fn places_between(from: Vec3, to: Vec3) -> Option<Vec<Vec3>> {
    let chance = chance(from);
    let count = chance % 4;
    let middle = (1..=count).map(|number| from.lerp(to, number as f32 / (count + 1) as f32) + Vec3::Y * 5.0);
    (!(chance >> 8).is_multiple_of(4)).then(|| std::iter::once(from).chain(middle).chain([to]).collect())
}

/// The edge to which the way from a place leads.
fn edge_from(place: Vec3, count: usize) -> usize {
    (chance(place) >> 4) as usize % count
}

/// What the port is told.
#[derive(Debug)]
pub struct Beside;

fn points(places: &[Vec3]) -> Vec<PathPoint> {
    let point = |&position: &Vec3| PathPoint {
        footing: Footing::Unknown,
        position,
        tangent: Vec3::ZERO,
        is_in_water: false,
        action: None,
        is_not_loaded: false,
    };
    places.iter().map(point).collect()
}

impl OffMeshes for Beside {
    fn way(&self, from: &Stop, to: &Stop) -> Option<Vec<PathPoint>> {
        Some(points(&places_between(from.position, to.position)?))
    }

    fn way_to_mesh(&self, from: &Stop, edges: &[Location]) -> Option<Vec<PathPoint>> {
        let edge = edges[edge_from(from.position, edges.len())];
        let mut points = points(&places_between(from.position, edge.position)?);
        points.last_mut()?.footing = Footing::Triangle(edge.at);
        Some(points)
    }
}

/// `BSNavmeshEdgeLocation`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct GameEdge {
    info: usize,
    triangle: u16,
    _a: [u16; 3],
    edge: usize,
    position: [f32; 3],
    _b: u32,
}

/// The ways that were asked for, and are told when the same question comes again.
type Waiting = HashMap<[u32; 3], Option<Vec<GameSpot>>>;

fn waiting() -> MutexGuard<'static, Waiting> {
    static WAITING: LazyLock<Mutex<Waiting>> = LazyLock::new(Mutex::default);
    WAITING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Answers as the game does: at first, somebody has to wait until the physics has found the way.
unsafe fn answer(place: [f32; 3], list: usize, find: impl FnOnce() -> Option<Vec<GameSpot>>) -> u32 {
    const PENDING: u32 = 0;
    const FOUND: u32 = 1;
    const FAILED: u32 = 2;
    /// `BSTArray<BSPathingNode, BSScrapArrayAllocator>::Add`.
    const ADD: usize = 0x1_4255_8de0;
    let key = place.map(f32::to_bits);
    let Some(known) = waiting().remove(&key) else {
        waiting().insert(key, find());
        return PENDING;
    };
    let Some(spots) = known else { return FAILED };
    for spot in spots {
        // SAFETY: the signature is that of the original, which gets the place as a value of its own.
        unsafe {
            let add: unsafe extern "win64" fn(usize, *const GameSpot, *const [f32; 3]) -> u32 =
                std::mem::transmute(ADD);
            add(list, &spot, &[0.0; 3]);
        }
    }
    FOUND
}

/// Places in the same space as another one. As in the game, they do not say yet on which mesh they are.
unsafe fn spots(like: GameSpot, places: &[Vec3]) -> Vec<GameSpot> {
    // SAFETY: the game's place has a cell, which says what it is at 0x10.
    let [world, number] = unsafe { GameForm { address: like.cell }.get::<[u32; 2]>(0x10) };
    let link = |number| Link::new(FormId(number));
    let space = match world {
        0 => Place::Cell(Some(link(number))),
        world => Place::World { world: Link::new(FormId(world)), x: 0, y: 0 },
    };
    places.iter().map(|&place| spot(place, place_at(space, place))).collect()
}

/// Stands in for `BSPathManager::GetRayCastPath`.
unsafe extern "win64" fn way(_: usize, _: usize, from: *const GameSpot, to: *const GameSpot, list: usize) -> u32 {
    // SAFETY: the game gives two places and a list for the points.
    unsafe {
        let (from, to) = (*from, *to);
        let find = || Some(spots(from, &places_between(from.position.into(), to.position.into())?));
        // The same place can be asked for with an edge, too.
        let [x, y, z] = from.position;
        answer([x, y, -z], list, find)
    }
}

/// Stands in for `BSPathManager::GetRayCastPathToNavMesh`.
unsafe extern "win64" fn way_to_mesh(
    _: usize,
    _: usize,
    edges: usize,
    from: *const GameSpot,
    list: usize,
    _: bool,
) -> u32 {
    // SAFETY: the game gives a list of edges, a place and a list for the points. A list has the address of its items at
    // 8, and their number at 0x18.
    unsafe {
        let from = *from;
        let find = || {
            let edges = GameForm { address: edges };
            let (items, count): (usize, u32) = (edges.get(8), edges.get(0x18));
            let number = edge_from(from.position.into(), count as usize);
            let edge: GameEdge = GameForm { address: items + number * size_of::<GameEdge>() }.get(0);
            let mut spots = spots(from, &places_between(from.position.into(), edge.position.into())?);
            let last = spots.last_mut()?;
            (last.mesh, last.triangle) = (edge.info, edge.triangle);
            Some(spots)
        };
        answer(from.position, list, find)
    }
}

/// Lets the game ask here.
pub unsafe fn prepare(game: &mut Game) {
    // SAFETY: the signatures are those of the original.
    unsafe {
        game.replace(0x1_424a_4f70, way as *const c_void);
        game.replace(0x1_424a_4fd0, way_to_mesh as *const c_void);
    }
}

/// Forgets what nobody came back for.
pub fn forget() {
    waiting().clear();
}
