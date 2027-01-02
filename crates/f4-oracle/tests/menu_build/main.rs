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
mod play;
#[path = "../scaleform/objects/player.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod player;
mod questions;
mod settlement;
mod shown;
#[path = "../settlement_rules/stage.rs"]
#[expect(dead_code, unused_imports, unused_macros, reason = "the tests of the rules need more of it")]
mod stage;
mod stand_ins;
mod theirs;
mod workshop;

/// The situations that a test makes up, by their seeds: so many, or twenty times as many if `F4_ALL_MENUS` is set.
///
/// That can also say which part of them, such as `2/4` for the second quarter, so that several run at once.
fn rounds(usual: u32) -> std::ops::RangeInclusive<u32> {
    let Ok(part) = std::env::var("F4_ALL_MENUS") else { return 1..=usual };
    let all = usual * 20;
    let Some((part, parts)) = part.split_once('/') else { return 1..=all };
    let [part, parts]: [u32; 2] = [part, parts].map(|number| number.parse().expect("a number on each side"));
    all * (part - 1) / parts + 1..=all * part / parts
}
