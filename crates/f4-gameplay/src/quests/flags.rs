//! What the bits in the records of quests mean.

use bitflags::bitflags;

bitflags! {
    /// How a quest goes. Records have most of these bits, and the others change while the game runs.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct QuestFlags: u16 {
        /// It goes on. In a record: it begins with the game.
        const ENABLED = 1;
        /// The player has finished it.
        const COMPLETED = 1 << 1;
        /// Its animations are added to what people do when they greet.
        const ADDS_IDLE_TO_HELLO = 1 << 2;
        /// It can come to the same stage several times.
        const REPEATS_STAGES = 1 << 3;
        /// It began with the game.
        const STARTS_ENABLED = 1 << 4;
        /// The player was told that it began.
        const ANNOUNCED = 1 << 5;
        /// The player can no longer finish it.
        const FAILED = 1 << 6;
        /// It is beginning or ending, and waits for the scripts of a stage.
        const WAITS_FOR_STAGE = 1 << 7;
        /// It does not begin again once it has ended.
        const RUNS_ONCE = 1 << 8;
        /// Its lines are not for translators.
        const NOT_EXPORTED = 1 << 9;
        /// The editor complains if an alias stays empty.
        const WARNS_ABOUT_ALIASES = 1 << 10;
        /// The player follows it: its markers are shown.
        const ACTIVE = 1 << 11;
        /// Several aliases have the same conditions.
        const REPEATS_CONDITIONS = 1 << 12;
        /// Its texts are still needed when it has ended.
        const KEEPS_TEXTS = 1 << 13;
        /// Its lines are not kept in memory.
        const DORMANT = 1 << 14;
        /// It has lines or scenes.
        const HAS_DIALOGUE = 1 << 15;
    }

    /// What a stage is for.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct StageFlags: u8 {
        /// The quest has been there.
        const DONE = 1;
        /// The quest comes to it when it begins.
        const START = 1 << 1;
        /// The quest comes to it when it ends.
        const END = 1 << 2;
        /// The texts are still needed when the quest has ended.
        const KEEPS_TEXTS = 1 << 3;
    }

    /// What an entry of a stage does.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct EntryFlags: u8 {
        /// The quest is finished.
        const COMPLETES = 1;
        /// The quest can no longer be finished.
        const FAILS = 1 << 1;
    }

    /// How an objective is shown.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct ObjectiveFlags: u32 {
        /// It is enough to do this one or the one before it.
        const OR_PREVIOUS = 1;
    }

    /// How an alias is filled, and what it does to whom it stands for.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct AliasFlags: u32 {
        /// Aliases of other quests do not choose the same, unless they have [`Self::TAKES_RESERVED`].
        const RESERVES = 1;
        /// The quest also begins if this stays empty.
        const OPTIONAL = 1 << 1;
        /// The player cannot drop or sell it.
        const QUEST_OBJECT = 1 << 2;
        /// It can stand for what another alias of the quest stands for.
        const TAKES_USED = 1 << 3;
        /// It can stand for somebody dead.
        const TAKES_DEAD = 1 << 4;
        /// Only what is loaded is looked at.
        const ONLY_LOADED = 1 << 5;
        /// They cannot be killed.
        const ESSENTIAL = 1 << 6;
        /// It can stand for what is switched off.
        const TAKES_DISABLED = 1 << 7;
        /// Texts of the quest remember the name.
        const STORES_NAME = 1 << 8;
        /// It can stand for what an alias of another quest reserves.
        const TAKES_RESERVED = 1 << 9;
        /// Only the player can kill them.
        const PROTECTED = 1 << 10;
        /// Another alias fills it. The game sets this.
        const FILLED_BY_ANOTHER = 1 << 11;
        /// It can stand for what is destroyed.
        const TAKES_DESTROYED = 1 << 12;
        /// Of several, the one closest to the player is chosen.
        const CLOSEST_TO_PLAYER = 1 << 13;
        /// Its name can have tags of the quest in it.
        const USES_STORED_TEXT = 1 << 14;
        /// What is made for it is switched off at first.
        const INITIALLY_DISABLED = 1 << 15;
        /// It can stand for a place that is cleared.
        const TAKES_CLEARED = 1 << 16;
        /// The name ends with the alias.
        const TAKES_NAME_BACK = 1 << 17;
        /// It only stands for actors.
        const ONLY_ACTORS = 1 << 18;
        /// What was made for it vanishes once nobody needs it.
        const TRANSIENT = 1 << 19;
        /// It follows the alias of another quest also later.
        const FOLLOWS_EXTERNAL = 1 << 20;
        /// Nobody can steal it from a pocket.
        const NO_PICKPOCKET = 1 << 21;
        /// The original does not say what for.
        const DATA_ALIAS = 1 << 22;
        /// Scenes also begin without it.
        const OPTIONAL_IN_SCENES = 1 << 24;
    }

    /// How a node of the story chooses among what is below it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct NodeFlags: u32 {
        /// In any order, and not one after the other.
        const RANDOM = 1;
        /// All quests have their turn before one comes again.
        const ALL_BEFORE_REPEATING = 1 << 16;
        /// The event can begin quests of other nodes too.
        const SHARES_EVENT = 1 << 17;
        /// Several quests can begin at once.
        const COUNTS_QUESTS = 1 << 18;
    }
}
