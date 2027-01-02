//! What the player tells a companion, in words.

use f4_core::name::Name;
use f4_forms::Forms;

use super::Text;

macro_rules! commands {
    ($($(#[doc = $doc:literal])* $name:ident)*) => {
        /// What the player can tell somebody to do.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Command {
            $($(#[doc = $doc])* $name,)*
        }

        impl Command {
            /// All of them, in the order of their numbers in the game, which begin with 1.
            pub const ALL: &[Self] = &[$(Self::$name,)*];
        }
    };
}
commands! {
    /// To listen.
    Call
    /// To follow the player.
    Follow
    /// To go somewhere.
    Move
    /// To attack somebody.
    Attack
    /// To look at something, or to use it.
    Inspect
    /// To get something.
    Retrieve
    /// To stay where they are.
    Stay
    /// To do as they like.
    Release
    /// To be healed.
    Heal
    /// To work at something in a settlement.
    Assign
    /// To ride.
    Ride
    /// To get into something, such as power armor.
    Enter
}

/// What a thing is for a companion who could do something with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Use {
    /// Nothing special. That goes for people and for doors to other places, too.
    #[default]
    Other,
    /// A door to another side of the same place.
    Door {
        /// Whether it is open.
        is_open: bool,
    },
    /// Furniture.
    Furniture {
        /// Whether there is a place left for the companion.
        has_place: bool,
        /// For what it is.
        purpose: Purpose,
    },
}

/// For what furniture is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Purpose {
    /// Anything else, such as leaning against it.
    #[default]
    Other,
    /// To sleep.
    Bed,
    /// To sit.
    Seat,
    /// A terminal.
    Terminal,
}

macro_rules! words {
    ($($(#[doc = $doc:literal])* $field:ident = $setting:literal, $default:literal;)*) => {
        /// The words of a prompt that do not come from the thing itself. Each is a game setting, for translations.
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub struct Words {
            $(#[doc = concat!("`", $setting, "`")] $(#[doc = $doc])* pub $field: Text,)*
        }

        impl Default for Words {
            fn default() -> Self {
                Self { $($field: $default.into(),)* }
            }
        }

        impl Words {
            /// The settings with their texts without plugins.
            pub const SETTINGS: &[[&str; 2]] = &[$([$setting, $default],)*];

            /// The words of the plugins.
            pub fn of(forms: &Forms) -> Self {
                let text = |setting, default: &str| forms.settings.text(Name::new(setting)).unwrap_or(default).into();
                Self { $($field: text($setting, $default),)* }
            }
        }
    };
}
words! {
    /// The name of water, and on the next line what one does with it.
    drink = "sHUDDrink", "WATER\nDRINK";
    /// What one does with pockets. Whatever has this on the button is a crime.
    pickpocket = "sPickpocket", "Pickpocket";
    /// What one does with mines. The name of the setting is spelled like this.
    disarm = "sDisram", "Disarm";
    attack = "sHUDCommandAttack", "Attack";
    call = "sHUDCommandCall", "Command";
    follow = "sHUDCommandFollow", "Follow";
    inspect = "sHUDCommandInspect", "Inspect";
    go = "sHUDCommandMove", "Go";
    retrieve = "sHUDCommandRetrieve", "Get";
    stay = "sHUDCommandStay", "Stay";
    heal = "sHUDCommandHeal", "Stimpak";
    assign = "sHUDCommandAssign", "Assign";
    ride = "sHUDCommandRide", "Ride";
    enter = "sHUDCommandEnter", "Enter";
    unlock = "sUnlock", "Unlock";
    activate = "sUse", "Use";
    sit = "sSit", "Sit";
    open = "sOpen", "Open";
    close = "sClose", "Close";
    steal = "sSteal", "Steal";
    repair = "sRepair", "REPAIR";
}

/// What one wants to know of a thing that a companion could do something with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Errand {
    /// What it is for them.
    pub used_as: Use,
    /// Whether it can have things in it.
    pub has_container: bool,
    /// Whether it is locked, and nothing that belongs to them.
    pub is_locked: bool,
    /// Whether using it is a crime.
    pub is_crime: bool,
    /// Whether it is healed with a repair kit, of which the player has one.
    pub is_repaired: bool,
}

impl Command {
    /// The one with this number. 0 is for none.
    pub fn from_number(number: u32) -> Option<Self> {
        Self::ALL.get(usize::try_from(number).ok()?.checked_sub(1)?).copied()
    }

    /// What the button says for it. Some need something that they are about.
    pub fn text(self, about: Option<&Errand>, words: &Words) -> Option<Text> {
        let word = match self {
            Self::Attack => &words.attack,
            Self::Call => &words.call,
            Self::Follow => &words.follow,
            Self::Move => &words.go,
            Self::Stay => &words.stay,
            Self::Assign => &words.assign,
            Self::Ride => &words.ride,
            Self::Enter => &words.enter,
            Self::Heal if about.is_some_and(|about| about.is_repaired) => &words.repair,
            Self::Heal => &words.heal,
            Self::Inspect => about?.to_inspect(words),
            Self::Retrieve => about?.to_retrieve(words),
            Self::Release => return None,
        };
        Some(word.clone())
    }
}

impl Errand {
    fn to_inspect<'a>(self, words: &'a Words) -> &'a Text {
        match self.used_as {
            Use::Door { .. } | Use::Furniture { has_place: true, purpose: Purpose::Terminal } if self.is_locked => {
                &words.unlock
            }
            Use::Door { is_open: true } => &words.close,
            Use::Door { is_open: false } => &words.open,
            Use::Furniture { has_place: true, purpose: Purpose::Terminal } => &words.activate,
            Use::Furniture { has_place: true, purpose: Purpose::Seat } => &words.sit,
            Use::Furniture { .. } | Use::Other => &words.inspect,
        }
    }

    fn to_retrieve<'a>(self, words: &'a Words) -> &'a Text {
        match (self.has_container, self.is_crime) {
            (true, _) => &words.inspect,
            (false, true) => &words.steal,
            (false, false) => &words.retrieve,
        }
    }
}
