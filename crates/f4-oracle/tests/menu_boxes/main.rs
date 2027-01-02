//! Message boxes, prompts, waiting, the fader, videos, help and the loading screen: the game's own menus and ours get the
//! same, and do the same. Both have the movie of the game in the game's own player.

mod boxes;
mod engine;
mod fading;
mod pair;
#[path = "../scaleform/objects/player.rs"]
#[expect(dead_code, reason = "other tests use the rest of it")]
mod player;
mod prompts;
mod stage;
mod videos;
mod waiting;
