//! What a call hands over: the game's own functions for scripts with what they take and give, and the same calls through
//! the game and through the port.

mod calls;
mod classes;
#[expect(dead_code, reason = "the test of the machine uses more of it")]
#[path = "../script_machine/compiled.rs"]
mod compiled;
#[expect(dead_code, reason = "the test of the machine uses more of it")]
#[path = "../script_machine/deeds.rs"]
mod deeds;
mod example;
#[expect(dead_code, reason = "the test of the machine uses more of it")]
#[path = "../script_machine/original.rs"]
mod original;
#[expect(dead_code, reason = "the test of the small classes uses more of it")]
#[path = "../script_classes/records.rs"]
mod records;
#[expect(dead_code, reason = "the test of the small classes uses more of it")]
#[path = "../script_classes/side.rs"]
mod side;
#[expect(dead_code, reason = "the test of the small classes uses more of it")]
#[path = "../script_classes/world.rs"]
mod small_classes;
mod table;
mod trap;
mod world;
