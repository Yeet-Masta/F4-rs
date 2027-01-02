//! Debris as one sees it, and the hits that it flies off.

#[path = "../impacts/forms.rs"]
#[expect(dead_code, reason = "other tests use the rest")]
mod forms;
mod hits;
mod numbers;
mod pictures;
mod scene;
#[path = "../debris/world.rs"]
#[expect(dead_code, reason = "other tests use the rest")]
mod world;

use std::ffi::c_void;

use f4_formats::{archive::Archive, nif::Nif};
use f4_oracle::{data, game::Game};

/// The game's own models of debris, with their paths.
fn models() -> Vec<(String, Nif)> {
    let archive = Archive::open(data::folder().join("Fallout4 - Nvflex.ba2")).unwrap();
    let mut models = Vec::new();
    for entry in archive.entries() {
        let path = data::path_of(entry).to_ascii_lowercase();
        if path.starts_with(r"meshes\debris\") {
            models.push((path, Nif::read(&archive.read(entry).unwrap()).unwrap()));
        }
    }
    assert!(models.len() >= 19);
    models
}

/// Lets the game call our functions instead of its own.
///
/// # Safety
///
/// As for [`Game::replace`].
unsafe fn replace_all(game: &mut Game, functions: &[(usize, *const c_void)]) {
    for &(address, function) in functions {
        // SAFETY: the caller vouches for it.
        unsafe { game.replace(address, function) };
    }
}
