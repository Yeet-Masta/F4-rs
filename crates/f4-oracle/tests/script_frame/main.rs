//! When scripts run in a frame, what the game does for them later, and what they write into logs: with the game's own
//! functions and with the port.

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

mod debugging;
mod files;
mod frames;
mod game;
#[expect(dead_code, reason = "the tests of profiles use more of it")]
mod kitchen;
mod pair;
