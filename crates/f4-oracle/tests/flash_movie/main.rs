//! Our menus work with movies in our player as they do in the game's own.

mod bars;
mod both;
#[path = "../../../../experiments/ruffle/src/compare.rs"]
mod compare;
mod menus;
#[expect(dead_code, reason = "the other test needs more of it")]
#[path = "../scaleform/objects/player.rs"]
mod player;
mod talk;
mod things;
