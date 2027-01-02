//! When the small list appears, and for what.

use crate::menus::container::Mode;

/// For what there is a list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A container, or somebody dead.
    #[default]
    Loot,
    /// A companion.
    Companion,
    /// A frame of power armor of the player, or of nobody.
    PowerArmor,
    /// Furniture that has things in it.
    Furniture,
    /// The workshop of a settlement.
    Workshop,
    /// A bench to make things at.
    Workbench,
    /// A container of somebody else.
    Theft,
    /// A frame of power armor of somebody else.
    ArmorTheft,
}

/// What decides about the [`Kind`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Container {
    /// Nothing special.
    #[default]
    Other,
    /// Somebody.
    Person {
        /// Whether they go with the player.
        is_companion: bool,
    },
    /// A frame of power armor, as its label says: `PowerArmorFurnitureKeyword`.
    PowerArmor,
    /// A bench.
    Workbench,
    /// Other furniture.
    Furniture,
    /// The workshop of a settlement.
    Workshop,
}

impl Kind {
    /// All of them, in the order of their numbers in the game.
    pub const ALL: [Self; 8] = [
        Self::Loot,
        Self::Companion,
        Self::PowerArmor,
        Self::Furniture,
        Self::Workshop,
        Self::Workbench,
        Self::Theft,
        Self::ArmorTheft,
    ];

    /// For what a list of this container is. It is the player's own if they may use it, and `is_no_crime` says that its
    /// owner does not mind.
    pub fn of(container: Container, is_own: bool, is_no_crime: bool) -> Self {
        match container {
            Container::Workshop => Self::Workshop,
            Container::PowerArmor if is_own => Self::PowerArmor,
            Container::PowerArmor => Self::ArmorTheft,
            Container::Workbench => Self::Workbench,
            Container::Furniture => Self::Furniture,
            Container::Person { is_companion: true } => Self::Companion,
            Container::Other if !is_own && !is_no_crime => Self::Theft,
            Container::Person { is_companion: false } | Container::Other => Self::Loot,
        }
    }

    /// Whether whoever has the things minds.
    pub fn is_theft(self) -> bool {
        matches!(self, Self::Theft | Self::ArmorTheft)
    }

    /// Whether one sees only the buttons, and not what is in it.
    pub fn has_no_list(self) -> bool {
        matches!(self, Self::Workshop | Self::Workbench)
    }

    /// What the first button does, as a key for translations.
    pub fn button(self) -> &'static str {
        match self {
            Self::Loot => "$TAKE",
            Self::Companion => "$TALK",
            Self::PowerArmor | Self::Furniture => "$ENTER",
            Self::Workshop => "$WORKSHOP",
            Self::Workbench => "$CRAFT",
            Self::Theft | Self::ArmorTheft => "$STEAL",
        }
    }

    /// For what the second button opens the menu of the container. Other containers are used in the ordinary way.
    pub fn menu(self) -> Option<Mode> {
        match self {
            Self::Loot => None,
            Self::Companion => Some(Mode::Companion),
            Self::PowerArmor => Some(Mode::PowerArmor),
            Self::Furniture => Some(Mode::Loot),
            Self::Workshop | Self::Workbench => Some(Mode::Workbench),
            Self::Theft => Some(Mode::Steal),
            Self::ArmorTheft => Some(Mode::StealPowerArmor),
        }
    }
}

/// What one looks at, as far as it decides whether there is a list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Candidate {
    /// What it is.
    pub what: What,
    /// Whether it can have things in it.
    pub has_container: bool,
    /// Whether it is a frame of power armor that somebody else uses.
    pub is_worn_by_others: bool,
    /// Whether using it is switched off.
    pub is_blocked: bool,
    /// Whether it is a workbench for power armor, for which that does not matter.
    pub is_armor_bench: bool,
    /// Whether it is destroyed.
    pub is_destroyed: bool,
    /// Whether only other things can use it.
    pub is_only_for_parents: bool,
    /// Whether the player is near enough to use it.
    pub is_near: bool,
}

/// What kinds of things are only sometimes containers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum What {
    /// Always.
    #[default]
    Other,
    /// A container.
    Container {
        /// Whether it is locked.
        is_locked: bool,
    },
    /// Somebody.
    Person {
        /// Whether they are dead.
        is_dead: bool,
        /// Whether a label forbids it: `CompanionDisableMenuTrade_DO`.
        refuses: bool,
    },
    /// A terminal.
    Terminal,
}

impl What {
    fn can_be_opened(self) -> bool {
        match self {
            Self::Other => true,
            Self::Container { is_locked } => !is_locked,
            Self::Person { is_dead, refuses } => is_dead && !refuses,
            Self::Terminal => false,
        }
    }
}

/// What the player and the game do, as far as it decides whether there is a list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Situation {
    /// Whether the mode of the HUD goes with prompts.
    pub fits_mode: bool,
    /// Whether the player aims along their weapon, or shoots like that.
    pub is_aiming: bool,
    /// Whether the player carries something in front of them.
    pub is_carrying: bool,
    /// Whether the player tells a companion what to do.
    pub is_commanding: bool,
    /// Whether the player looks at the Pip-Boy.
    pub is_in_pipboy: bool,
    /// Whether one of the menus that hide the list is open.
    pub is_menu_open: bool,
    /// Whether one of them is about to open.
    pub is_menu_coming: bool,
    /// How many [choices](super::super::rollover::sight::Choice) there are, if a menu or buttons show them.
    pub choices: Option<usize>,
}

impl Situation {
    /// Whether the list shows what is in this.
    pub fn allows(&self, candidate: &Candidate) -> bool {
        /// So many buttons fit beside those of the list: the one that is there anyway, and another one.
        const FITTING: usize = 2;

        let is_busy = self.is_aiming || self.is_carrying || self.is_commanding && !candidate.is_near;
        let is_hidden = self.is_in_pipboy || self.is_menu_open || !self.fits_mode || self.is_menu_coming;
        let is_unusable = candidate.is_worn_by_others
            || candidate.is_blocked && !candidate.is_armor_bench
            || candidate.is_destroyed
            || candidate.is_only_for_parents;
        candidate.has_container
            && !is_busy
            && !is_hidden
            && !is_unusable
            && self.choices.is_none_or(|count| count == FITTING)
            && candidate.what.can_be_opened()
    }
}
