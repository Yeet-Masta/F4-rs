//! `f4_ai::combat::ways` against the game: how somebody who fights looks for a place and a way there, on the meshes of
//! the game's own plugin.

#[path = "combat_ways/areas.rs"]
mod areas;
#[path = "combat_ways/beside.rs"]
mod beside;
#[path = "combat_ways/case.rs"]
mod case;
#[path = "combat_ways/compare.rs"]
mod compare;
#[path = "combat_ways/fighter.rs"]
mod fighter;
#[path = "combat_ways/fighting.rs"]
mod fighting;
#[path = "combat_ways/ground.rs"]
mod ground;
#[path = "combat_ways/known.rs"]
mod known;
#[path = "combat_ways/looking.rs"]
mod looking;
#[path = "combat_ways/places.rs"]
mod places;
#[path = "paths/world.rs"]
#[expect(dead_code, reason = "fighters need less of it than paths do")]
mod world;

/// The main plugin of the game. Others could differ from one owner to the next.
const PLUGIN: &str = "Fallout4.esm";
/// Where the game has a mesh in its form, and the description of a mesh in that.
const MESH: usize = 0x28;
const INFO: usize = 0x1e8;
/// Where a description has its mesh, if that is loaded.
const MESH_OF_INFO: usize = 0x40;
/// Where the game has its only map of all meshes.
const MAP: usize = 0x1_45a0_5f90;
/// Where the game has its only `BSPathing`.
const PATHING: usize = 0x1_458c_eb18;

/// Room for an object of the game, aligned as it may need.
fn room(size: usize) -> Box<[u128]> {
    vec![0; size.div_ceil(16)].into_boxed_slice()
}
