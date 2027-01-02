//! What the player keeps, apart from what every actor has.
//!
//! - [`SavedPlayer`]: all of it as a save has it. Its default is what the player has before a game begins.

pub mod saved;

pub use self::saved::SavedPlayer;
