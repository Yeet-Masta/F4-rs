//! Commands of the console in the running game.
//!
//! Each file here has the commands of one file of `f4_gameplay::commands`. Those that answer are compared with the game
//! in `commands_about_people` and `commands_about_world`, as each of the two needs a made-up world of its own.

#[expect(dead_code, reason = "the made-up worlds of the other tests use the rest")]
mod asking;
mod changing;
mod display;
mod made_up;
mod people_changing;
mod printed;
mod running;
mod settings;
mod state_commands;
