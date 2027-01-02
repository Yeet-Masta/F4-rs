//! What quests want from the rest of the game.

use f4_forms::{Any, FormId, Link, faction::Faction};

use super::{AliasId, ObjectiveState};

/// Something that quests want to happen, in the order in which the original does it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Request {
    /// Load what the aliases of a quest stand for and keep it in memory, then call
    /// [`Quests::loaded`](super::Quests::loaded).
    Load(FormId),
    /// Its lines that are said only once can be said again.
    ForgetLines(FormId),
    /// Scripts are told that the quest is there: `OnQuestInit`.
    Initialized(FormId),
    /// It has begun, and its scenes that begin with it do too.
    Started(FormId),
    /// It has ended, and so do its scenes.
    Stopped(FormId),
    /// It could not begin, as an alias stayed empty.
    CouldNotStart(FormId),
    /// An event was dealt with.
    EventDone {
        /// The number that [`Quests::tell`](super::Quests::tell) gave it.
        event: u32,
        /// Whether a quest began.
        began: bool,
    },
    /// It came to a stage. The script of this entry runs, then [`Quests::entry_done`](super::Quests::entry_done) is
    /// called.
    Entry {
        /// The quest.
        quest: FormId,
        /// The number of the stage.
        stage: u16,
        /// Which of the stage's entries.
        entry: u8,
    },
    /// It came to another stage: for who shows it.
    StageChanged(FormId),
    /// The player finished it: for who counts that.
    Completed(FormId),
    /// The player was told that it began: for who counts that.
    Announced(FormId),
    /// It was finished or failed, or is as if it had never begun.
    StatusChanged(FormId),
    /// The player follows it or no longer does.
    ActiveChanged(FormId),
    /// An objective is now something else.
    ObjectiveChanged {
        /// The quest.
        quest: FormId,
        /// The number of the objective.
        objective: u16,
        /// What it was.
        from: ObjectiveState,
        /// What it is.
        to: ObjectiveState,
    },
    /// Show something to the player.
    Show {
        /// What.
        notice: Notice,
        /// Of this quest.
        quest: FormId,
    },
    /// The player gets the experience of a quest: the value of this global variable, or none.
    Reward {
        /// The quest.
        quest: FormId,
        /// The variable.
        experience: Option<FormId>,
    },
    /// A reference that an alias stands for from now on stays in memory, also if the player is far away.
    Keep {
        /// The quest that needs it.
        quest: FormId,
        /// The reference.
        reference: FormId,
    },
    /// The quest no longer needs it.
    LetGo {
        /// The quest.
        quest: FormId,
        /// The reference.
        reference: FormId,
    },
    /// What an alias gives to whom it stands for, or takes from them.
    Role {
        /// The alias.
        alias: AliasId,
        /// The reference.
        reference: FormId,
        /// What happens.
        change: RoleChange,
    },
    /// Scenes with this alias look again for whom they need.
    SceneActorChanged(AliasId),
    /// Names that come from texts of this quest may be different.
    NamesChanged(FormId),
}

/// What the player sees about a quest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Notice {
    /// It began.
    Started,
    /// It is finished.
    Completed,
    /// It failed.
    Failed,
    /// There is an objective, by its number.
    Objective(u16),
    /// It is done.
    ObjectiveCompleted(u16),
    /// It failed.
    ObjectiveFailed(u16),
}

/// What an alias does to a reference.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RoleChange {
    /// The alias stands for it now. Its packages, labels and links count from here on.
    Begins,
    /// They join a faction with the lowest rank.
    Joins(Link<Faction>),
    /// They get a spell.
    Learns(Link<Any>),
    /// They think about what to do next.
    Reconsiders,
    /// It gets the items of the alias.
    GetsItems,
    /// It gets a name: that of the alias, or its own with texts of the quest in it.
    GetsName,
    /// They leave a faction.
    Leaves(Link<Faction>),
    /// They lose a spell.
    Forgets(Link<Any>),
    /// It loses the name from the alias.
    LosesName,
    /// The alias no longer stands for it.
    Ends,
}
