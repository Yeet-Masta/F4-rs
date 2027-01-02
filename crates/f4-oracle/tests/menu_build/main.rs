//! The menus for building a settlement in their real movies: two movies of the same file run side by side in the game's
//! player. The game's own menus work on one, and ours on the other.
//!
//! What the menus want of the rest of the game ends in [`border`], which writes it down. Ours has to write the same.

mod border;
mod building;
mod caravan;
mod loaded;
mod names;
#[path = "../settlements/original.rs"]
#[expect(dead_code, reason = "the tests of power and resources need more of it")]
mod original;
mod ours;
#[path = "../scaleform/objects/player.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod player;
mod settlement;
mod shown;
#[path = "../settlement_rules/stage.rs"]
#[expect(dead_code, reason = "the tests of the rules need more of it")]
mod stage;
mod stand_ins;
mod theirs;
mod workshop;

/// How many situations a test makes up: these, or twenty times as many if `F4_ALL_MENUS` is set.
fn rounds(usual: u32) -> u32 {
    if std::env::var_os("F4_ALL_MENUS").is_some() { usual * 20 } else { usual }
}
