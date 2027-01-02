//! Gives things their scripts and tells those what happens, with the game's own machine and with the port.

#[macro_use]
#[path = "../script_machine/original.rs"]
mod original;

#[path = "../script_machine/both.rs"]
#[expect(dead_code, reason = "the tests of the machine itself use more of it")]
mod both;
#[path = "../script_machine/compiled.rs"]
#[expect(dead_code, reason = "the tests of the machine itself use more of it")]
mod compiled;
#[path = "../script_machine/deeds.rs"]
mod deeds;

mod forms;
mod happenings;
mod lamps;
mod life;
mod owned;
mod play;
mod world;
