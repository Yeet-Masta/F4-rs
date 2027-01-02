//! `f4_ai::combat::cover` against the game: which edges of the meshes of the game's own plugin protect somebody, where one
//! hides and attacks behind them, who has which place, and the way to cover.

#[path = "combat_cover/actor.rs"]
mod actor;
#[path = "combat_cover/along.rs"]
mod along;
#[path = "combat_ways/beside.rs"]
mod beside;
#[path = "combat_ways/case.rs"]
mod case;
#[path = "combat_ways/compare.rs"]
mod compare;
#[path = "combat_cover/edges.rs"]
mod edges;
#[path = "combat_ways/fighter.rs"]
mod fighter;
#[path = "combat_cover/fighting.rs"]
mod fighting;
#[path = "combat_ways/ground.rs"]
mod ground;
#[path = "combat_cover/hiding.rs"]
mod hiding;
#[path = "combat_ways/looking.rs"]
mod looking;
#[path = "combat_cover/seekers.rs"]
mod seekers;
#[path = "combat_cover/taken.rs"]
mod taken;
#[path = "combat_cover/using.rs"]
mod using;
#[path = "combat_cover/ways.rs"]
mod ways;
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
