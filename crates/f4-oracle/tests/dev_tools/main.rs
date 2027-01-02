//! Tools for who makes mods or looks for an error: the game's own and those of the port.

#[macro_use]
#[path = "../script_machine/original.rs"]
#[expect(dead_code, reason = "the tests of the machine itself use more of it")]
mod original;

#[path = "../script_machine/compiled.rs"]
#[expect(dead_code, reason = "the tests of the machine itself use more of it")]
mod compiled;
#[path = "../script_machine/deeds.rs"]
#[expect(dead_code, reason = "the tests of the machine itself use more of it")]
mod deeds;
#[path = "../script_frame/game.rs"]
#[expect(dead_code, reason = "the tests of frames use more of it")]
mod game;
#[path = "../script_frame/kitchen.rs"]
#[expect(dead_code, reason = "the tests of frames use more of it")]
mod kitchen;
#[path = "../script_frame/pair.rs"]
#[expect(dead_code, reason = "the tests of frames use more of it")]
mod pair;

#[path = "../visibility/library.rs"]
#[expect(dead_code, reason = "the tests of visibility itself use more of it")]
mod library;

mod describe;
mod editor;
mod havok;
mod pictures;
mod profile;
mod shapes;
mod story;
