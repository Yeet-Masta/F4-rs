//! Runs Flash movies: the menus of the game, and those of mods.
//!
//! The player is [Ruffle](https://github.com/ruffle-rs/ruffle), with changes of ours for what Scaleform does in another
//! way than Flash. What Scaleform has beyond Flash, the package `scaleform.gfx`, is ActionScript of our own, which each
//! movie gets before Ruffle sees it.
//!
//! Errors of scripts do not end a movie. [`Flash::take_messages`] gives them to whoever wants to hear.

#![forbid(unsafe_code)]

mod clock;
mod errors;
mod flash;
mod fonts;
mod input;
mod objects;
mod pictures;
mod requests;
mod scaleform;
mod texts;
mod values;

pub use errors::Message;
pub use flash::{Flash, OpenError};
pub use fonts::{Fonts, FoundFont, Style};
pub use pictures::{Picture, Pictures};
pub use requests::{Request, Shared, Wanted};
pub use texts::Words;
