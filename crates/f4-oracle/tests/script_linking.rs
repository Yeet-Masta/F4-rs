//! Links scripts with the game's own machine and with the port, and compares what both say about them.

#[macro_use]
#[path = "script_machine/original.rs"]
#[expect(dead_code, reason = "the tests of the machine itself use more of it")]
mod original;

#[path = "script_linking/bytes.rs"]
mod bytes;
#[path = "script_machine/compiled.rs"]
#[expect(dead_code, reason = "the tests of the machine itself use more of it")]
mod compiled;
#[path = "script_machine/deeds.rs"]
#[expect(dead_code, reason = "the stand-ins for the game need it")]
mod deeds;
#[path = "script_linking/files.rs"]
mod files;
#[path = "script_linking/layouts.rs"]
mod layouts;
#[path = "script_linking/natives.rs"]
mod natives;
#[path = "script_linking/pair.rs"]
mod pair;
#[path = "script_linking/questions.rs"]
mod questions;
