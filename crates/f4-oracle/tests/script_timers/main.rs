//! Lets scripts ask to be told something later, in the game's own handlers of events and in the port, and compares who
//! is told what, and in which order.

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

mod asking;
mod games;
mod steps;
mod theirs;
mod world;
