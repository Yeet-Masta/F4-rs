//! Runs Flash movies: the menus of the game, and those of mods.
//!
//! The player is [Ruffle](https://github.com/ruffle-rs/ruffle), with changes of ours for what Scaleform does in another
//! way than Flash. What Scaleform has beyond Flash, the package `scaleform.gfx`, is ActionScript of our own, which each
//! movie gets before Ruffle sees it.
//!
//! Errors of scripts do not end a movie. Ruffle writes them down with `tracing`, where nobody listens yet.

#![forbid(unsafe_code)]

mod draw;
mod flash;
mod requests;
mod scaleform;

pub use draw::{Canvas, Drawn};
pub use flash::{Flash, OpenError};
pub use requests::{Request, Wanted};
