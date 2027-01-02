//! The ragdolls of the owner's files: bodies and joints in meshes, and the skeletons that they belong to.

use std::{num::NonZero, sync::LazyLock};

use f4_formats::{
    archive::{Archive, Entry},
    nif::{Block, Nif},
};
use f4_oracle::data;

/// A mesh with a ragdoll.
#[derive(Clone)]
pub struct Found {
    /// Its path in lower case.
    pub path: String,
    /// The Havok data of the ragdoll.
    pub data: Vec<u8>,
}

/// All ragdolls in meshes of the base game, in the order of their archive.
pub fn all() -> &'static [Found] {
    static ALL: LazyLock<Vec<Found>> = LazyLock::new(read_all);
    &ALL
}

fn read_all() -> Vec<Found> {
    let archive = Archive::open(data::folder().join("Fallout4 - Meshes.ba2")).unwrap();
    /// Only these have ragdolls. Others are in `Fallout4 - Meshes.ba2`, too, and take long to look through.
    const ACTORS: &str = r"meshes\actors\";
    let is_mesh = |entry: &&Entry| {
        let path = data::path_of(entry).to_ascii_lowercase();
        path.starts_with(ACTORS) && path.ends_with(".nif")
    };
    let entries: Vec<_> = archive.entries().iter().filter(is_mesh).collect();
    let threads = std::thread::available_parallelism().map_or(1, NonZero::get);
    let (archive, parts) = (&archive, entries.chunks(entries.len().div_ceil(threads)));
    std::thread::scope(|scope| {
        let read = |part: &[&Entry]| part.iter().filter_map(|entry| ragdoll_of(archive, entry)).collect::<Vec<_>>();
        let parts: Vec<_> = parts.map(|part| scope.spawn(move || read(part))).collect();
        parts.into_iter().flat_map(|part| part.join().unwrap()).collect()
    })
}

fn ragdoll_of(archive: &Archive, entry: &Entry) -> Option<Found> {
    const RAGDOLL: &[u8] = b"hknpRagdollData";

    let bytes = archive.read(entry).unwrap();
    // Most meshes have none. Some are of newer versions, which the game does not read either.
    if !bytes.windows(RAGDOLL.len()).any(|window| window == RAGDOLL) {
        return None;
    }
    let data = Nif::read(&bytes).ok()?.blocks.into_iter().find_map(|block| match block {
        Block::BhkRagdollSystem(system) => Some(system.data),
        _ => None,
    })?;
    Some(Found { path: data::path_of(entry).to_ascii_lowercase(), data: data.to_vec() })
}
