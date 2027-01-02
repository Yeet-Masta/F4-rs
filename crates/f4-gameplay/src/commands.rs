//! Commands of the console in the running game.
//!
//! [`f4_script::console`] takes lines apart and finds the command. What a command does is here: [`Running`] is the game
//! as the console sees it, and hands each command to the file for its
//! [group](f4_script::console::Group).
//!
//! | Module | Commands |
//! |---|---|
//! | [`answers`] | Those that answer something, most of them by asking what conditions ask |
//! | [`people`] | Those that change people, and the quests and talk that they are in |
//! | [`world`] | Those that change things, places, weather and time |
//! | [`scripts`] | Those that show or change scripts |
//! | [`state`] | Those that show or change what the game knows |
//! | [`display`] | Those that change what one sees and hears |
//! | [`anew`] | Those that are empty in the released game |
//!
//! # A new command
//!
//! Add a line with its name, as the table of the original spells it, to `carry_out` in the file of its group. It finds
//! what was typed in [`Call::arguments`](f4_script::console::Call::arguments), in the order of its parameters, and gives
//! back its value in an expression, which is 0 for nearly all of them. Nothing means that it failed.
//!
//! ```ignore
//! match &*call.command.name {
//!     "SetGhost" => set_ghost(game, call),
//!     _ => game.not_there_yet(call),
//! }
//! ```

pub mod anew;
pub mod answers;
pub mod display;
pub mod object_types;
pub mod people;
pub mod running;
pub mod scripts;
pub mod state;
pub mod world;

pub use running::{Files, Running};
