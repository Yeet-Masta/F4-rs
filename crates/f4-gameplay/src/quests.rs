//! Quests while the game runs: who and what they are about, how far they are, and what the player reads about them.
//!
//! [`Quests`] has the state of all quests. The records stay as they are, and nothing here knows how the rest of the game
//! works: what quests need to know they ask a [`World`], and what they want to happen they write into a list of
//! [`Request`]s.
//!
//! # How a quest begins
//!
//! 1. Somebody wants it to ([`Quests::start`]), or something happened ([`Quests::tell`]) and the story finds quests
//!    that fit.
//! 2. Its aliases are filled. If one of them stays empty that must not, the quest does not begin.
//! 3. What the aliases stand for is loaded ([`Request::Load`], [`Quests::loaded`]). Now they get what the aliases give.
//! 4. It comes to its first stages. Once their scripts are done ([`Request::Entry`], [`Quests::entry_done`]), it has
//!    begun.
//!
//! It ends the same way: with its last stages, and then its aliases are emptied. [`Quests::update`] does the steps that
//! wait, once in each frame.

mod aliases;
pub mod describe;
pub mod event;
mod fill;
pub mod flags;
pub mod journal;
pub mod request;
mod running;
mod stages;
mod state;
mod story;
#[cfg(test)]
mod tests;
pub mod text;
pub mod world;

use std::collections::BTreeMap;

pub use aliases::AliasId;
use describe::StoryLog;
use f4_forms::{Form, FormId, Forms, quest::Quest};
pub use journal::Journal;
pub use request::Request;
use running::Running;
pub use running::Start;
pub use state::{ObjectiveState, PLAYER_ALIAS, State};
use story::Story;
pub use world::{Surroundings, World};

/// The state of all quests.
#[derive(Clone, Debug, Default)]
pub struct Quests {
    states: BTreeMap<FormId, State>,
    /// What the player knows of them.
    pub journal: Journal,
    /// What they want to happen, since somebody last took it.
    pub requests: Vec<Request>,
    /// For each form, how many aliases do not want others to choose it.
    reserved: BTreeMap<FormId, u32>,
    /// Aliases that follow an alias of another quest, by that one.
    followers: BTreeMap<AliasId, Vec<AliasId>>,
    /// Which aliases stand for a reference.
    roles: BTreeMap<FormId, Vec<AliasId>>,
    running: Running,
    story: Story,
    /// Why quests begin or do not, for who looks for an error.
    pub story_log: StoryLog,
}

impl Quests {
    /// All quests as they are when a new game begins. None of them goes on yet: see [`Self::start_all`].
    pub fn new(forms: &Forms) -> Self {
        let states = forms.quests.iter().map(|quest| (quest.id, State::new(&quest.data))).collect();
        Self { states, story: Story::new(forms), ..Self::default() }
    }

    /// How a quest is, if there is one with this number.
    pub fn get(&self, quest: FormId) -> Option<&State> {
        self.states.get(&quest)
    }

    /// A quest with its record, to change it.
    fn both<'f>(&mut self, quest: FormId, forms: &'f Forms) -> Option<(&mut State, &'f Form<Quest>)> {
        Some((self.states.get_mut(&quest)?, forms.quests.get(quest)?))
    }
}

/// A number without its fraction, as the processor makes it: the lowest there is if it is too large, or not a number.
fn truncated(number: f32) -> i32 {
    const LIMIT: f32 = -(i32::MIN as f32);
    if (-LIMIT..LIMIT).contains(&number) { number as i32 } else { i32::MIN }
}
