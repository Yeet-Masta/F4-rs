//! Words that players read, each with the setting that plugins and translations change.

use f4_core::name::Name;
use f4_forms::{Forms, Link, item::Key};
use f4_world::lock::Difficulty;

use super::Notice;

/// A word or a sentence, by the game setting that has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Word {
    /// The name of the setting.
    pub setting: &'static str,
    /// The text that it has without plugins.
    pub default: &'static str,
}

macro_rules! words {
    ($($name:ident = $setting:literal, $default:literal;)*) => {
        #[expect(missing_docs, reason = "the texts say it")]
        impl Word {
            $(pub const $name: Self = Self { setting: $setting, default: $default };)*

            /// All of them.
            pub const ALL: &[Self] = &[$(Self::$name),*];
        }
    };
}
words! {
    ACTIVATE = "sActivate", "Activate";
    SEARCH = "sSearch", "Search";
    EMPTY = "sEmpty", "Empty";
    TAKE_ALL = "sTakeAll", "Take All";
    STEAL_FROM = "sStealFrom", "Steal from";
    UNLOCK = "sUnlock", "Unlock";
    OWNED_CONTAINER = "sContainerActivate", "[$OWNER]'s [$CONTAINER]";
    SLEEP = "sFurnitureSleep", "Sleep";
    OWNED = "sOwned", "Owned";
    SIT = "sSit", "Sit";
    USE = "sUse", "Use";
    OPEN = "sOpen", "Open";
    CLOSE = "sClose", "Close";
    STEAL = "sSteal", "Steal";
    HARVEST = "sHarvest", "Harvest";
    TAKE = "sTake", "Take";
    READ = "sRead", "Read";
    EASY = "sLockLevelNameEasy", "Easy";
    AVERAGE = "sLockLevelNameAverage", "Average";
    HARD = "sLockLevelNameHard", "Hard";
    VERY_HARD = "sLockLevelNameVeryHard", "Very Hard";
    NEEDS_KEY = "sLockLevelNameImpossible", "Requires Key";
    INACCESSIBLE = "sLockLevelNameinaccessible", "Inaccessible";
    NEEDS_TERMINAL = "sLockLevelNameTerminal", "Requires Terminal";
    BARRED = "sLockLevelNameBarred", "Barred";
    CHAINED = "sLockLevelNameChained", "Chained";
    OPENED_WITH_KEY = "sOpenWithKey", "Unlocked with %s.";
    NEEDS_THIS_KEY = "sAutoLockPickKeyOnly", "Only %s can unlock.";
    OPENS_ELSEWHERE = "sAutoLockPickNoKey", "This is unlocked elsewhere.";
    CANNOT_BE_OPENED = "sAutoLockPickInaccessible", "This cannot be opened.";
    OPENS_WITH_TERMINAL = "sAutoLockPickTerminal", "This is opened with a terminal.";
    NO_LOCKPICK = "sAutoLockPickNoPicks", "No bobby pins.";
    LOCK_TOO_HARD = "sAutoLockPickGateFail", "Your perception is too low.";
    LOCKED_OUT = "sTerminalLockout", "This terminal has locked you out.";
    TERMINAL_NEEDS_THIS_KEY = "sHackingKeyOnly", "%s needed for terminal.";
    NEEDS_PASSWORD = "sTerminalPasswordRequired", "Password Required";
    TERMINAL_TOO_HARD = "sHackingGateFail", "Your intelligence is too low.";
    IN_USE = "sObjectInUse", "This object is already in use by someone else.";
    NOT_IN_COMBAT = "sCombatCannotActivate", "You cannot use this while in combat.";
    NO_POWER_ARMOR = "sModMenuNoPowerArmorToMod", "No pieces equipped on Power Armor to modify.";
    NO_ARMOR = "sModMenuNoArmorToMod", "You have no armor to modify.";
    NO_WEAPONS = "sModMenuNoWeaponsToMod", "You have no weapons to modify.";
}

impl Word {
    /// The text that players see.
    pub fn text(self, forms: &Forms) -> &str {
        forms.settings.text(Name::new(self.setting)).unwrap_or(self.default)
    }

    /// The word for how hard a lock is.
    pub fn for_lock(difficulty: Difficulty) -> Self {
        match difficulty {
            Difficulty::Easy => Self::EASY,
            Difficulty::Average => Self::AVERAGE,
            Difficulty::Hard => Self::HARD,
            Difficulty::VeryHard => Self::VERY_HARD,
            Difficulty::NeedsKey => Self::NEEDS_KEY,
            Difficulty::Inaccessible => Self::INACCESSIBLE,
            Difficulty::NeedsTerminal => Self::NEEDS_TERMINAL,
            Difficulty::Barred => Self::BARRED,
            Difficulty::Chained => Self::CHAINED,
        }
    }
}

/// The name of a key that players see.
pub(super) fn name_of_key(key: Link<Key>, forms: &Forms) -> &str {
    forms.get(key).and_then(|key| key.data.0.item.title.as_deref()).unwrap_or_default()
}

impl Notice {
    /// The text that the player reads.
    pub fn text(self, forms: &Forms) -> String {
        let (word, key) = match self {
            Self::OpenedWithKey(key) => (Word::OPENED_WITH_KEY, Some(key)),
            Self::NeedsThisKey(key) => (Word::NEEDS_THIS_KEY, Some(key)),
            Self::OpensElsewhere => (Word::OPENS_ELSEWHERE, None),
            Self::CannotBeOpened => (Word::CANNOT_BE_OPENED, None),
            Self::NeedsTerminal => (Word::OPENS_WITH_TERMINAL, None),
            Self::HasNoLockpick => (Word::NO_LOCKPICK, None),
            Self::LockIsTooHard => (Word::LOCK_TOO_HARD, None),
            Self::IsLockedOut => (Word::LOCKED_OUT, None),
            Self::TerminalNeedsThisKey(key) => (Word::TERMINAL_NEEDS_THIS_KEY, Some(key)),
            Self::NeedsPassword => (Word::NEEDS_PASSWORD, None),
            Self::TerminalIsTooHard => (Word::TERMINAL_TOO_HARD, None),
            Self::IsInUse => (Word::IN_USE, None),
            Self::NotInCombat => (Word::NOT_IN_COMBAT, None),
            Self::NoPowerArmorToModify => (Word::NO_POWER_ARMOR, None),
            Self::NoArmorToModify => (Word::NO_ARMOR, None),
            Self::NoWeaponsToModify => (Word::NO_WEAPONS, None),
        };
        let text = word.text(forms);
        key.map_or_else(|| text.to_owned(), |key| text.replacen("%s", name_of_key(key, forms), 1))
    }
}
