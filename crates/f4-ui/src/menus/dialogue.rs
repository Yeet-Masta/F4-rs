//! Talking: what the player can say, and with whom they talk.
//!
//! [`Conversation`] decides in each frame whom the player talks with, when the menu opens and closes, and when the player
//! can choose. [`DialogueMenu`] is what one sees of it: four answers in the four directions, in colors that say how hard it
//! is to persuade somebody.

mod conversation;
mod host;
mod menu;
#[cfg(test)]
mod tests;

pub use conversation::{Conversation, Cue, Kept, Patience, Person, Scene, Surroundings, Talk, WORKBENCHES};
pub use host::{Answer, ChallengeTints, Host, Looking};
pub use menu::{DialogueMenu, answer_changed, camera_changed, kind, look_at_speaker, show_answers};

/// The four answers, in the order in which movies number them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Choice {
    /// Yes, or something friendly.
    Positive,
    /// No, or something unfriendly.
    Negative,
    /// Neither.
    Neutral,
    /// A question.
    Question,
}

impl Choice {
    /// All of them.
    pub const ALL: [Self; 4] = [Self::Positive, Self::Negative, Self::Neutral, Self::Question];

    /// The one with a number.
    pub fn of_number(number: u32) -> Option<Self> {
        Self::ALL.get(usize::try_from(number).ok()?).copied()
    }
}
