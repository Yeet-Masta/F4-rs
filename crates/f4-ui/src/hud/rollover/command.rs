//! What the player tells a companion, in words.

use f4_core::name::Name;
use f4_forms::Forms;
use f4_world::CommandKind;

use super::Text;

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

impl Words {
    /// What the button says for a command. Some need something that they are about.
    pub fn of_command(&self, command: CommandKind, about: Option<&Errand>) -> Option<Text> {
        let word = match command {
            CommandKind::Attack => &self.attack,
            CommandKind::Call => &self.call,
            CommandKind::Follow => &self.follow,
            CommandKind::Move => &self.go,
            CommandKind::Stay => &self.stay,
            CommandKind::Assign => &self.assign,
            CommandKind::Ride => &self.ride,
            CommandKind::Enter => &self.enter,
            CommandKind::Heal if about.is_some_and(|about| about.is_repaired) => &self.repair,
            CommandKind::Heal => &self.heal,
            CommandKind::Inspect => about?.to_inspect(self),
            CommandKind::Retrieve => about?.to_retrieve(self),
            CommandKind::Release => return None,
        };
        Some(word.clone())
    }
}

impl Errand {
    fn to_inspect(self, words: &Words) -> &Text {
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

    fn to_retrieve(self, words: &Words) -> &Text {
        match (self.has_container, self.is_crime) {
            (true, _) => &words.inspect,
            (false, true) => &words.steal,
            (false, false) => &words.retrieve,
        }
    }
}
