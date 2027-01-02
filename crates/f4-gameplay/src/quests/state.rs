//! The state of one quest.

use std::collections::BTreeMap;

use f4_forms::{FormId, alias::Alias, quest::Quest};

use super::{
    event::Event,
    flags::{AliasFlags, QuestFlags, StageFlags},
    text::Texts,
    world::PLAYER,
};

/// How a quest is now.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// How it goes.
    pub flags: QuestFlags,
    /// The highest stage that it has come to.
    pub(super) stage: u16,
    /// For each stage of the record, whether the quest has been there.
    pub(super) done: Vec<bool>,
    /// Each objective of the record.
    pub(super) objectives: Vec<ObjectiveState>,
    /// For each target of each objective, to what its markers lead.
    pub(super) targets: Vec<Vec<Vec<FormId>>>,
    /// What each alias of the record stands for, if it is not for a place.
    pub(super) filled: Vec<Vec<FormId>>,
    /// The places that aliases stand for, by the number of the alias.
    pub(super) places: BTreeMap<u32, FormId>,
    /// What it began with.
    pub(super) event: Option<Event>,
    /// Whether it has begun before.
    pub(super) has_run: bool,
    /// Whether what its aliases stand for is being loaded.
    pub(super) is_loading: bool,
    /// What its texts say.
    pub(super) texts: Texts,
}

/// What became of an objective.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ObjectiveState {
    /// The player does not know of it.
    #[default]
    Dormant,
    /// The player should do it.
    Displayed,
    /// It was done without the player knowing of it.
    Completed,
    /// The player did it.
    CompletedDisplayed,
    /// It failed without the player knowing of it.
    Failed,
    /// The player failed.
    FailedDisplayed,
}

impl ObjectiveState {
    /// Whether the player can see it.
    pub fn is_displayed(self) -> bool {
        matches!(self, Self::Displayed | Self::CompletedDisplayed | Self::FailedDisplayed)
    }

    /// Whether nothing is left to do.
    pub fn is_over(self) -> bool {
        !matches!(self, Self::Dormant | Self::Displayed)
    }

    /// The same, but done.
    #[must_use]
    pub fn completed(self) -> Self {
        if self.is_displayed() { Self::CompletedDisplayed } else { Self::Completed }
    }

    /// The same, but failed.
    #[must_use]
    pub fn failed(self) -> Self {
        if self.is_displayed() { Self::FailedDisplayed } else { Self::Failed }
    }
}

impl State {
    /// A quest that has not begun.
    pub(super) fn new(quest: &Quest) -> Self {
        let mut flags = QuestFlags::from_bits_retain(quest.flags);
        if quest.event.is_some() {
            // Only its event can begin it.
            flags.remove(QuestFlags::ENABLED);
        }
        flags.set(QuestFlags::STARTS_ENABLED, flags.contains(QuestFlags::ENABLED));
        if quest.location.is_some() {
            flags.insert(QuestFlags::DORMANT);
        }
        let is_done = |flags| StageFlags::from_bits_retain(flags).contains(StageFlags::DONE);
        Self {
            flags,
            done: quest.stages.iter().map(|stage| is_done(stage.flags)).collect(),
            objectives: vec![ObjectiveState::Dormant; quest.objectives.len()],
            targets: quest.objectives.iter().map(|objective| vec![Vec::new(); objective.targets.len()]).collect(),
            filled: vec![Vec::new(); quest.aliases.len()],
            ..Self::default()
        }
    }

    /// Whether it goes on.
    pub fn is_enabled(&self) -> bool {
        self.flags.contains(QuestFlags::ENABLED)
    }

    /// Whether it begins or ends, and waits for the scripts of its stages.
    pub(super) fn waits_for_stage(&self) -> bool {
        self.flags.contains(QuestFlags::WAITS_FOR_STAGE)
    }

    /// The highest stage that it has come to.
    pub fn stage(&self) -> u16 {
        self.stage
    }

    /// Whether it has been at a stage.
    pub fn is_stage_done(&self, quest: &Quest, stage: u16) -> bool {
        stage_place(quest, stage).is_some_and(|place| self.done[place])
    }

    /// What became of an objective, if the quest has one with this number.
    pub fn objective(&self, quest: &Quest, objective: u16) -> Option<ObjectiveState> {
        objective_place(quest, objective).map(|place| self.objectives[place])
    }

    /// To what the markers of an objective lead, target by target.
    pub fn targets(&self, quest: &Quest, objective: u16) -> &[Vec<FormId>] {
        objective_place(quest, objective).map_or(&[], |place| &self.targets[place])
    }

    /// What it began with, if that was something that happened.
    pub fn event(&self) -> Option<&Event> {
        self.event.as_ref()
    }

    /// What an alias stands for, or the first one if it stands for several.
    pub fn reference(&self, quest: &Quest, alias: u32) -> Option<FormId> {
        if alias == PLAYER_ALIAS {
            return Some(PLAYER);
        }
        self.references(quest, alias).first().copied()
    }

    /// Everything that an alias stands for, if it is not for a place.
    pub fn references(&self, quest: &Quest, alias: u32) -> &[FormId] {
        alias_place(quest, alias).map_or(&[], |place| &self.filled[place])
    }

    /// The place that an alias stands for.
    pub fn place(&self, alias: u32) -> Option<FormId> {
        self.places.get(&alias).copied()
    }

    /// Whether one of the aliases stands for this reference.
    pub fn has(&self, reference: FormId) -> bool {
        self.filled.iter().flatten().any(|&filled| filled == reference)
    }

    /// Whether any alias stands for something.
    pub(super) fn is_filled(&self) -> bool {
        !self.places.is_empty() || self.filled.iter().any(|filled| !filled.is_empty())
    }
}

/// The number that stands for the player where records name an alias.
pub const PLAYER_ALIAS: u32 = u32::MAX - 1;

/// Where in the record an alias is.
pub(super) fn alias_place(quest: &Quest, alias: u32) -> Option<usize> {
    quest.aliases.iter().position(|found| found.number == alias)
}

/// Where in the record a stage is.
pub(super) fn stage_place(quest: &Quest, stage: u16) -> Option<usize> {
    quest.stages.iter().position(|found| found.number == stage)
}

/// Where in the record an objective is.
pub(super) fn objective_place(quest: &Quest, objective: u16) -> Option<usize> {
    quest.objectives.iter().position(|found| found.number == objective)
}

/// The bits of an alias, with those that follow from the other aliases.
pub(super) fn alias_flags(quest: &Quest, alias: &Alias) -> AliasFlags {
    let mut flags = AliasFlags::from_bits_retain(alias.flags);
    let is_filled_by_another = quest.aliases.iter().any(|other| other.added_to == Some(alias.number));
    flags.set(AliasFlags::FILLED_BY_ANOTHER, is_filled_by_another);
    flags
}
