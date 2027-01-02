//! Both maps of the Pip-Boy against the game: its tree of markers, its page of the menu, and the camera and the darkness
//! of the local map.

mod local_map;
#[path = "../pipboy/original.rs"]
#[expect(dead_code, reason = "the tests of the other pages need more of it")]
mod original;
mod page;
mod picture;
mod place;
mod stage;
mod tree;
