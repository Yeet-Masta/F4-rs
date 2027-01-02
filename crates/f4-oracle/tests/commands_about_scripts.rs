//! Commands about scripts: the game's own ones with its own machine, and ours with the port's.

#[macro_use]
#[path = "script_machine/original.rs"]
#[expect(dead_code, reason = "the tests of the machine itself use more of it")]
mod original;

#[path = "script_machine/compiled.rs"]
#[expect(dead_code, reason = "as above")]
mod compiled;
#[path = "script_machine/deeds.rs"]
#[expect(dead_code, reason = "as above")]
mod deeds;
#[path = "script_frame/game.rs"]
#[expect(dead_code, reason = "the tests of frames use more of it")]
mod game;
#[path = "script_frame/kitchen.rs"]
#[expect(dead_code, reason = "as above")]
mod kitchen;

#[path = "commands"]
mod commands {
    #[expect(dead_code, reason = "no command here answers anything")]
    mod asking;
    mod made_up;
    mod printed;
    mod script_commands;
}
