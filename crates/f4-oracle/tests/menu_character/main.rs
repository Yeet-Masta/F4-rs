//! The perk chart, S.P.E.C.I.A.L. and the menu for looks: the game's own menus in their own movies, beside ours in the
//! same ones.
//!
//! Both get the same messages, keys and calls. After each step, both movies have to show the same, and both must have
//! wanted the same of the game. What the game's menus call ends in functions of these tests, which write it down.

mod invitation;
mod level_up;
#[path = "../races/loaded.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod loaded;
mod looks;
#[path = "../races/made_up.rs"]
mod made_up;
mod people;
#[path = "../scaleform/objects/player.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod player;
mod special;
mod stage;
#[path = "../hud_frame/world.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod world;
