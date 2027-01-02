//! What the game would ask the world, weapons and other actors for. It is made up here, and the same for both programs.

use std::{
    ffi::c_void,
    sync::atomic::{AtomicU32, Ordering},
};

use f4_ai::combat::cover::{CoverWorld, MeshEdge, Side, Stance};
use f4_core::random::Random;
use f4_oracle::{game::Game, records::GameForm};
use glam::Vec3;

use crate::{INFO, world::Maps};

/// A different number for each search, so that not all of them get the same answers.
pub static SEARCH: AtomicU32 = AtomicU32::new(0);

/// The time in the game.
pub const NOW: f32 = 1000.0;

/// The questions that get made-up answers.
#[derive(Clone, Copy, Debug)]
enum Question {
    IsFree = 1,
    Ground,
    CanHit,
    CanMove,
    Moved,
}

/// A number below `end` that only depends on the search, the question and some numbers.
fn made_up(question: Question, words: &[u32], end: u32) -> u32 {
    let mix = |sum: u32, word: u32| (sum ^ word).wrapping_mul(0x0100_0193).rotate_left(13);
    let first = [SEARCH.load(Ordering::Relaxed), question as u32];
    Random::new(first.iter().chain(words).copied().fold(0x811c_9dc5, mix)).below(end)
}

/// The same answers for the port.
#[derive(Clone, Copy, Debug)]
pub struct MadeUp;

/// How far below the place from which one looks down the ground is. Most places have none so near.
fn depth(x: f32, y: f32) -> Option<f32> {
    let depth = made_up(Question::Ground, &[x.to_bits(), y.to_bits()], 120);
    (depth < 60).then_some(depth as f32)
}

fn hits(stance: u8, is_left: bool, heading: f32, from: Vec3) -> bool {
    let [x, y, z] = from.to_array().map(f32::to_bits);
    made_up(Question::CanHit, &[u32::from(stance), u32::from(is_left), heading.to_bits(), x, y, z], 4) != 0
}

fn can_move(mesh: u32, piece: u16) -> bool {
    made_up(Question::CanMove, &[mesh, u32::from(piece)], 4) == 0
}

/// How long ago what is on a triangle has moved. `None` if that is not known.
fn moved(mesh: u32, triangle: u16) -> Option<f32> {
    [Some(0.5), Some(2.0), Some(30.0), None][made_up(Question::Moved, &[mesh, u32::from(triangle)], 4) as usize]
}

impl CoverWorld for MadeUp {
    fn is_free(&self, place: Vec3) -> bool {
        made_up(Question::IsFree, &place.to_array().map(f32::to_bits), 8) != 0
    }

    fn ground_near(&self, place: Vec3, most: f32) -> Option<Vec3> {
        Some(place.with_z(place.z + most - depth(place.x, place.y)?))
    }

    fn can_hit(&self, stance: Stance, side: Side, heading: f32, from: Vec3) -> bool {
        hits(stance as u8, side == Side::Left, heading, from)
    }

    fn seconds_since_move(&self, edge: &MeshEdge) -> Option<f32> {
        let triangle = edge.triangle.map_or(u16::MAX, |(triangle, _)| triangle);
        can_move(edge.mesh.id.0, edge.piece).then(|| moved(edge.mesh.id.0, triangle).unwrap_or(f32::MAX))
    }
}

/// The place that an argument points to.
unsafe fn at(place: *const [f32; 3]) -> Vec3 {
    // SAFETY: the game gives a place.
    unsafe { *place }.into()
}

unsafe fn number_of(mesh: usize) -> u32 {
    // SAFETY: the game gives a mesh that is loaded.
    Maps::id(unsafe { GameForm { address: mesh }.get(INFO) })
}

/// Stands in for `CombatPositionMap::CheckPosition`.
unsafe extern "win64" fn is_free(_: usize, _: usize, _: f32, place: *const [f32; 3]) -> bool {
    // SAFETY: the game gives a place.
    MadeUp.is_free(unsafe { at(place) })
}

/// Stands in for `CombatUtilities::CalculateObstacleLOS`, which says whether nothing is in between.
unsafe extern "win64" fn is_open(from: *const [f32; 3], _: usize, hit: *mut [f32; 3]) -> bool {
    // SAFETY: the game gives two places.
    unsafe {
        let from = at(from);
        let Some(depth) = depth(from.x, from.y) else { return true };
        *hit = from.with_z(from.z - depth).into();
    }
    false
}

/// Stands in for `CombatCoverSearchData::CheckAim`.
unsafe extern "win64" fn can_hit(data: usize, stance: *const [u8; 3], heading: f32, from: *const [f32; 3]) -> bool {
    /// Where the flags are, and the one for who wants to shoot. Everybody else need not hit anything.
    const FLAGS: usize = 4;
    const SHOOTS: u32 = 1;
    // SAFETY: the game gives a fighter, a stance and a place.
    unsafe {
        let [stance, _, is_left] = *stance;
        GameForm { address: data }.get::<u32>(FLAGS) & SHOOTS == 0 || hits(stance, is_left != 0, heading, at(from))
    }
}

/// Stands in for `BSNavmesh::IsCoverEdgeDynamic`.
unsafe extern "win64" fn is_dynamic(mesh: usize, piece: u16) -> bool {
    // SAFETY: the game gives a mesh.
    can_move(unsafe { number_of(mesh) }, piece)
}

/// Stands in for `CombatCoverUtilities::GetDynamicCoverUpdateTimeStamp`.
unsafe extern "win64" fn moved_at(time: *mut f32, mesh: usize, triangle: u16) -> *mut f32 {
    // SAFETY: the game gives a mesh, and room for a time.
    unsafe { *time = moved(number_of(mesh), triangle).map_or(f32::MIN, |seconds| NOW - seconds) };
    time
}

/// Stands in for `TES::GetWaterHeight`. It only says how high somebody swims, and nobody asks for that here.
extern "win64" fn water_height(_: usize, _: usize) -> f32 {
    0.0
}

/// Lets the game ask here.
pub unsafe fn prepare(game: &mut Game) {
    /// Where the game has the time.
    const TIME: usize = 0x1_45ac_7a08;
    // SAFETY: the signatures are those of the original.
    unsafe {
        *game.global::<f32>(TIME) = NOW;
        game.replace(0x1_400f_ae30, water_height as *const c_void);
        game.replace(0x1_408b_fc40, is_free as *const c_void);
        game.replace(0x1_410b_17b0, is_open as *const c_void);
        game.replace(0x1_4100_a0f0, can_hit as *const c_void);
        game.replace(0x1_424a_ec70, is_dynamic as *const c_void);
        game.replace(0x1_4101_0ce0, moved_at as *const c_void);
    }
}
