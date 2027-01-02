//! What the player reads and clicks: menus, the HUD and the Pip-Boy, with the Flash player that runs them.
//!
//! A menu has two halves. Its [movie](Movie) is a Flash file of the game or of a mod, and some player runs it. Its
//! [`Menu`] is the game's half, and knows the game but not the player. They reach each other **by name only**, as in
//! the original, because mods replace movies and add their own:
//!
//! - The movie calls functions of the object `BGSCodeObj`, which the game puts into it. [`Menu::call`] answers them,
//!   or a function that somebody [added](Menus::add_function).
//! - The game sets variables of the movie and calls its functions.
//!
//! The rest of the game opens and closes menus with [`Message`](f4_world::Message)s, and never holds one.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod buttons;
pub mod controls;
pub mod cursor;
pub mod debug;
pub mod favorites;
pub mod hints;
pub mod hud;
pub mod items;
pub mod menu;
pub mod menus;
pub mod models;
pub mod movie;
pub mod names;
pub mod objects;
pub mod pipboy;
pub mod stack;
pub mod translate;

pub use self::{
    menu::{Depth, Features, Menu, MenuKind, Menus, Reaction},
    movie::{Calls, Movie, Object, Value},
};
