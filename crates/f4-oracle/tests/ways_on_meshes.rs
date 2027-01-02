//! Ways on the meshes of the game's own plugin, for who asks there, against the game: where somebody stands or could
//! stand, who gets a path and when, how a new path joins the old one, and requests and paths in saves.

#[path = "combat_ways/ground.rs"]
#[expect(dead_code, reason = "fighters look up more")]
mod ground;
#[path = "ways_on_meshes/line.rs"]
mod line;
#[path = "movement_agents/original.rs"]
#[expect(dead_code, reason = "who moves needs more of it")]
mod original;
#[path = "ways_on_meshes/places.rs"]
mod places;
#[path = "ways_on_meshes/records.rs"]
mod records;
#[path = "movement_agents/saves.rs"]
mod streams;
#[path = "paths/world.rs"]
#[expect(dead_code, reason = "paths need more of it")]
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

/// The numbers of some meshes to begin with: one of this many. `F4_ALL_WAYS` takes ten times as many.
fn some_meshes(one_of: usize) -> Vec<u32> {
    let step = if std::env::var_os("F4_ALL_WAYS").is_some() { one_of / 10 } else { one_of };
    ground::records().keys().copied().skip(step / 2).step_by(step.max(1)).collect()
}

impl ground::Ground {
    /// Who finds paths on these meshes.
    fn builder<'a>(&'a self, walker: &'a f4_navigation::Walker) -> f4_navigation::PathBuilder<'a> {
        let (map, meshes, settings) = (&self.maps.map, &self.meshes, &self.settings);
        f4_navigation::PathBuilder { map, meshes, surroundings: &self.world, settings, walker }
    }
}
