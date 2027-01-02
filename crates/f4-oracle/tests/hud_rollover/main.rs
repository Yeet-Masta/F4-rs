//! `f4_ui::hud::rollover` and `f4_ui::hud::quick_container` against the game's own: what the HUD says about what one
//! looks at, what the buttons do, when there is a list of a container, and both parts in the HUD's movie.
//!
//! What the lists have in them, and in which order, is compared in `item_cards`, which has the things.

mod commands;
mod container;
mod movie;
#[path = "../scaleform/objects/player.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod player;
mod prompts;
mod sights;
#[path = "../hud_frame/world.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod world;

use f4_core::random::Random;

/// How many cases a test makes up: these, or as many as `F4_CASES` says.
fn cases(usual: u32) -> u32 {
    std::env::var("F4_CASES").ok().and_then(|cases| cases.parse().ok()).unwrap_or(usual)
}

/// True once in so many times.
fn once_in(times: u32, random: &mut Random) -> bool {
    random.below(times) == 0
}

/// One of these.
fn one_of<T: Copy>(choices: &[T], random: &mut Random) -> T {
    choices[random.below(choices.len() as u32) as usize]
}
