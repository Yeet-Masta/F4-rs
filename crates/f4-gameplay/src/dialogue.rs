//! Who says what: the answer that somebody gives to a topic, and what comes of it.
//!
//! - [`Topics`] are all topics in the order in which they are tried.
//! - [`Memory`] is what was said so far. It changes while the game runs, and saves have it.
//! - [`Chooser`] picks an answer.
//! - [`Line`] is an answer while somebody says it, response by response.
//!
//! What dialogue needs to know about the rest of the game comes through [`Circumstances`]. Nothing here makes a sound
//! or moves a face: a [`Line`] says what should happen, as a list of [`Effect`]s.

mod chooser;
mod flags;
mod line;
mod memory;
#[cfg(test)]
pub(crate) mod tests;
mod topics;

use f4_forms::{Link, condition::Condition, quest::Quest};
use f4_world::ReferenceKey;

pub use self::{
    chooser::{Chooser, Quests},
    line::{Effect, Line, Moment, Progress, Voice, VoiceFile, VoiceSettings},
    memory::{Date, Memory},
    topics::{Labels, Occasion, Topics},
};

/// Who talks to whom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Talk {
    /// Who says something.
    pub speaker: Option<ReferenceKey>,
    /// Who is meant.
    pub listener: Option<ReferenceKey>,
}

/// What dialogue has to know about the rest of the game.
pub trait Circumstances {
    /// Whether a condition is true.
    ///
    /// Some conditions throw dice, so each call counts, also one for the same condition.
    fn is_true(&mut self, condition: &Condition, talk: Talk, quest: Option<Link<Quest>>) -> bool;

    /// Whether a quest runs: it has begun, and is neither about to stop nor to be set up again.
    fn is_running(&self, quest: Link<Quest>) -> bool;

    /// The player.
    fn player(&self) -> Option<ReferenceKey>;

    /// Whether the player has just spoken to somebody, which some answers need. Things that are not actors, such as an
    /// intercom, count as if the player had.
    fn is_activated(&self, somebody: ReferenceKey) -> bool;
}
