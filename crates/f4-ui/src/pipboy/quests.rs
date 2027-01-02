//! Quests in the Pip-Boy: [`Group::Quests`](super::data::Group::Quests) of the tree, and the page that shows it.
//!
//! - [`source`]: each quest with its objectives, as the player knows them now.
//! - [`page`]: hands them to the movie, and lets the player follow a quest.
//!
//! Small quests have no entry of their own. Their objectives are all in one, "Miscellaneous".

pub mod page;
pub mod source;
#[cfg(test)]
mod tests;

use f4_forms::{FormId, Forms, quest::Quest};

/// The [`kind`](Quest::kind) of small quests.
const SMALL: u8 = 6;

/// An objective that the player knows of.
///
/// A quest can begin again. Then the same objective is there twice, as the old one keeps its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ObjectiveKey {
    /// The quest.
    pub quest: FormId,
    /// Which time it is that the quest goes on.
    pub instance: u32,
    /// The number of the objective in the quest.
    pub number: u16,
}

/// What became of an objective.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Objective {
    /// Which one it is.
    pub key: ObjectiveKey,
    /// How far it is.
    pub progress: Progress,
    /// Whether the player was told of it.
    pub is_displayed: bool,
}

/// How far an objective is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Progress {
    /// It can still be done.
    Open,
    /// It is done.
    Done,
    /// It cannot be done any more.
    Failed,
}

/// How a quest is now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Course {
    /// Which time it is that the quest goes on.
    pub instance: u32,
    /// Whether it goes on.
    pub is_running: bool,
    /// Whether it is over for good, also by failing.
    pub is_completed: bool,
    /// Whether the player follows it, so that markers show the way.
    pub is_followed: bool,
}

/// What the player knows of quests, as far as the Pip-Boy shows it.
///
/// Whoever has the quests implements this. Texts have names and values in the place of their tags.
pub trait Journal {
    /// All records.
    fn forms(&self) -> &Forms;

    /// All objectives of the journal, in its order.
    fn objectives(&self) -> Vec<Objective>;

    /// How a quest is now.
    fn course(&self, quest: FormId) -> Course;

    /// The name of a quest.
    fn title(&self, quest: FormId, instance: u32) -> String;

    /// The entry of the journal that says how far a quest is.
    fn story(&self, quest: FormId, instance: u32) -> String;

    /// The text of an objective.
    fn task(&self, objective: ObjectiveKey) -> String;

    /// Where the objective leads to, if it does now: the first thing of each target that is shown, in the order of the
    /// record.
    fn targets(&self, objective: ObjectiveKey) -> Vec<FormId>;

    /// Whether something is in the same room as the player. Nothing is while they are outside.
    fn shares_room(&self, reference: FormId) -> bool;

    /// What a marker for something stands at, if there is a way to it: on the local map for what
    /// [shares the room](Self::shares_room) with the player, and on that of the world for everything else.
    fn marker(&self, reference: FormId, is_local: bool) -> Option<FormId>;

    /// What happened since the last frame, in its order.
    fn quest_news(&self) -> &[News];
}

/// What the player decides about quests.
pub trait Follow: Journal {
    /// Follows a quest from now on, or not any more.
    fn follow(&mut self, quest: FormId, is_followed: bool);
}

/// Something that happened to a quest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    /// The journal has another objective, or something became of one that it has.
    Objective(ObjectiveKey),
    /// A quest has markers now because of this objective, or has none any more.
    Targets(ObjectiveKey),
    /// The journal was too long, and the objectives of a quest were taken out.
    Dropped {
        /// The quest.
        quest: FormId,
        /// Which time it was that the quest went on.
        instance: u32,
    },
    /// The player follows a quest now, or does not any more.
    Followed(FormId),
    /// A quest was completed or has failed.
    Completed(FormId),
    /// The journal says something else about how far a quest is.
    Story(FormId),
}

fn is_small(quest: &Quest) -> bool {
    quest.kind == SMALL
}
