//! Names of menus and of what they tell each other.
//!
//! Scripts, movies and mods know all of these, so none can be spelled in another way. Mods add menus with names of their
//! own, which is why the rest of the crate takes any [`Name`](f4_core::name::Name). [`GameMenu`] has those that the game itself looks for.

use f4_core::settings::settings;

use crate::hud::markers::Kind;

/// Makes an enum whose variants have names.
macro_rules! named {
    ($(#[$about:meta])* pub enum $type:ident { $($(#[doc = $doc:literal])* $variant:ident = $name:literal,)* }) => {
        $(#[$about])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $type {
            $($(#[doc = $doc])* $variant,)*
        }

        impl $type {
            /// All of them, in order.
            pub const ALL: &[Self] = &[$(Self::$variant,)*];

            /// Its name, in the spelling of the original.
            pub const fn text(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)*
                }
            }

            /// Its name, as the rest of the game compares it.
            pub fn name(self) -> f4_core::name::Name {
                Self::names()[self as usize]
            }

            /// The one with this name, in any case.
            pub fn find(name: f4_core::name::Name) -> Option<Self> {
                Self::names().iter().position(|other| *other == name).map(|index| Self::ALL[index])
            }

            fn names() -> &'static [f4_core::name::Name] {
                static NAMES: std::sync::LazyLock<Vec<f4_core::name::Name>> = std::sync::LazyLock::new(|| {
                    $type::ALL.iter().map(|one| f4_core::name::Name::new(one.text())).collect()
                });
                &NAMES
            }
        }
    };
}
pub(crate) use named;

named! {
    /// A menu of the game.
    pub enum GameMenu {
        /// Trading.
        Barter = "BarterMenu",
        /// Reading a book or a note.
        Book = "BookMenu",
        /// What the buttons do, above all other menus.
        ButtonBar = "ButtonBarMenu",
        /// The console.
        Console = "Console",
        /// What is shown while a game console shows something of its own.
        ConsoleNative = "ConsoleNativeUIMenu",
        /// What is in a container.
        Container = "ContainerMenu",
        /// Cooking, brewing and smelting.
        Cooking = "CookingMenu",
        /// A menu that does not exist any more, although some code still asks for it.
        Crafting = "CraftingMenu",
        /// The Creation Club.
        CreationClub = "CreationClubMenu",
        /// Who made the game.
        Credits = "CreditsMenu",
        /// The mouse.
        Cursor = "CursorMenu",
        /// Text for who makes the game.
        DebugText = "DebugTextMenu",
        /// The answers that the player can give.
        Dialogue = "DialogueMenu",
        /// The question before something is built at a workbench.
        ExamineConfirm = "ExamineConfirmMenu",
        /// Changing a weapon or armor at a workbench.
        Examine = "ExamineMenu",
        /// What darkens the picture.
        Fader = "FaderMenu",
        /// Favorites.
        Favorites = "FavoritesMenu",
        /// A menu for plain movies.
        Generic = "GenericMenu",
        /// The HUD.
        Hud = "HUDMenu",
        /// A menu of older games. It does not exist any more, although some code still asks for it.
        Inventory = "InventoryMenu",
        /// Choosing perks.
        LevelUp = "LevelUpMenu",
        /// What is shown while the game loads.
        Loading = "LoadingMenu",
        /// Picking a lock.
        Lockpicking = "LockpickingMenu",
        /// The face and body of the player.
        Looks = "LooksMenu",
        /// The main menu.
        Main = "MainMenu",
        /// A menu of older games. It does not exist any more, although some code still asks for it.
        Map = "MapMenu",
        /// A question that needs an answer.
        MessageBox = "MessageBoxMenu",
        /// Something that can be used in several ways.
        MultiActivate = "MultiActivateMenu",
        /// The menu that stops the game.
        Pause = "PauseMenu",
        /// A holotape in the Pip-Boy.
        PipboyHolotape = "PipboyHolotapeMenu",
        /// The Pip-Boy.
        Pipboy = "PipboyMenu",
        /// The Pip-Boy when it is turned on for the first time.
        PipboyOpeningSequence = "PipboyOpeningSequenceMenu",
        /// A video.
        PlayBink = "PlayBinkMenu",
        /// The HUD inside of power armor.
        PowerArmorHud = "PowerArmorHUDMenu",
        /// Changing power armor.
        PowerArmorMod = "PowerArmorModMenu",
        /// A question at the edge of the screen.
        Prompt = "PromptMenu",
        /// A menu of older games. It does not exist any more, although some code still asks for it.
        RaceSex = "RaceSexMenu",
        /// Building robots.
        RobotMod = "RobotModMenu",
        /// The view through a scope.
        Scope = "ScopeMenu",
        /// What one can do while sitting.
        SitWait = "SitWaitMenu",
        /// Sleeping and waiting.
        SleepWait = "SleepWaitMenu",
        /// Choosing the seven attributes.
        Special = "SPECIALMenu",
        /// A menu of older games. It does not exist any more, although some code still asks for it.
        Stats = "StatsMenu",
        /// What a game console shows while the game is installed.
        StreamingInstall = "StreamingInstallMenu",
        /// A holotape in a terminal.
        TerminalHolotape = "TerminalHolotapeMenu",
        /// A terminal.
        Terminal = "TerminalMenu",
        /// The pictures before the main menu.
        TitleSequence = "TitleSequenceMenu",
        /// Help.
        Tutorial = "TutorialMenu",
        /// A menu of older games. It does not exist any more, although some code still asks for it.
        Tween = "TweenMenu",
        /// V.A.T.S.
        Vats = "VATSMenu",
        /// Flying in a vertibird.
        Vertibird = "VertibirdMenu",
        /// Darker edges around some menus.
        Vignette = "VignetteMenu",
        /// Supply lines between settlements.
        WorkshopCaravan = "Workshop_CaravanMenu",
        /// Building a settlement.
        Workshop = "WorkshopMenu",
    }
}

named! {
    /// Something that menus and the rest of the game tell each other by name, and that is no menu.
    pub enum Word {
        /// In the place of a menu: whichever is on top.
        TopMenu = "TopMenu",
        /// In the place of a menu: none.
        NoMenu = "NoMenu",
        /// All menus close.
        ClosingAllMenus = "ClosingAllMenus",
        /// The dialogue menu takes away the answers.
        DialogueHideButtons = "DialogueHideButtons",
        /// The dialogue menu learns whether the camera shows who talks.
        DialogueInDialogueCamera = "DialogueInDialogueCamera",
        /// The dialogue menu learns whether the player looks at who talks.
        DialogueLookingAtSpeaker = "DialogueLookingAtSpeaker",
        /// The dialogue menu gets new answers.
        DialogueSetButtonText = "DialogueSetButtonText",
        /// The dialogue menu shows the answers.
        DialogueShowButtons = "DialogueShowButtons",
        /// The thing that is shown at a workbench.
        ExamineMenuItem3D = "ExamineMenuItem3D",
        /// The flat model that menus are drawn on.
        FlatScreenModel = "FlatScreenModel",
        /// The model that the HUD is drawn on.
        HudScreenModel = "HUDScreenModel",
        /// The model that is behind menus.
        BackgroundScreenModel = "BackgroundScreenModel",
        /// Settings were stored. The original spells it this way.
        JournalSettingsSaved = "JournalSetttingsSaved",
        /// The loading screen shows another place.
        LoadingMenuNewLocation = "LoadingMenuNewLocation",
        /// The lock that is picked.
        LockpickingMenu3D = "LockpickingMenu3D",
        /// The Pip-Boy is about to open.
        OnPipboyOpening = "OnPipboyOpening",
        /// The player did not load a game after all.
        PauseMenuBackOutFromLoadGame = "PauseMenuBackOutFromLoadGame",
        /// A menu has to show everything anew.
        RefreshMenu = "RefreshMenu",
        /// The journal opens.
        ShowJournal = "ShowJournal",
        /// Something about going back in a menu. What it means was not looked at.
        SoundMenuCancel = "SoundMenuCancel",
        /// Something about how terminals are drawn. What it means was not looked at.
        TerminalRenderOverride = "TerminalRenderOverride",
        /// Something about holotapes with a voice. What it means was not looked at.
        VoiceHolotape = "VoiceHolotape",
    }
}

/// A kind of workbench, as the record of the furniture says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Workbench {
    /// For weapons.
    Weapons,
    /// For cooking and brewing.
    Cooking,
    /// For armor.
    Armor,
    /// For power armor.
    PowerArmor,
    /// For robots.
    Robots,
}

/// What a player does who uses a workbench.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BenchUse {
    /// This menu opens, and learns which workbench it is for.
    Opens(GameMenu),
    /// Nothing opens, and this setting has the text that says why.
    Refuses(&'static str),
    /// Chooses one of the robots that are near. After that, [`GameMenu::RobotMod`] opens.
    ChoosesRobot,
}

impl Workbench {
    /// The kind with this number. The others have no menu.
    pub fn from_number(number: u8) -> Option<Self> {
        Some(match number {
            2 => Self::Weapons,
            5 => Self::Cooking,
            7 => Self::Armor,
            8 => Self::PowerArmor,
            9 => Self::Robots,
            _ => return None,
        })
    }

    /// What happens when the player uses it and nobody else does.
    ///
    /// `has_something_to_change` says whether the player has a weapon, a piece of armor, or power armor that can be
    /// changed here. Pieces of power armor can also be on the frame that stands at the workbench.
    pub fn when_used(self, has_something_to_change: bool) -> BenchUse {
        let (menu, refusal) = match self {
            Self::Cooking => return BenchUse::Opens(GameMenu::Cooking),
            Self::Robots => return BenchUse::ChoosesRobot,
            Self::Weapons => (GameMenu::Examine, "sModMenuNoWeaponsToMod"),
            Self::Armor => (GameMenu::Examine, "sModMenuNoArmorToMod"),
            Self::PowerArmor => (GameMenu::PowerArmorMod, "sModMenuNoPowerArmorToMod"),
        };
        if has_something_to_change { BenchUse::Opens(menu) } else { BenchUse::Refuses(refusal) }
    }

    /// The menu to close when the player leaves a workbench, if one is open. Only one of them can be.
    pub fn menu_to_close(is_open: impl Fn(GameMenu) -> bool) -> Option<GameMenu> {
        const MENUS: [GameMenu; 5] =
            [GameMenu::Crafting, GameMenu::Examine, GameMenu::Cooking, GameMenu::PowerArmorMod, GameMenu::RobotMod];
        MENUS.into_iter().find(|menu| is_open(*menu))
    }
}

settings! {
    /// How long news wait before the next ones, in milliseconds.
    pub struct Pauses {
        /// After news of a quest.
        quest: i32 = Game("iQuestWaitTime:Interface", 1000),
        /// After all others.
        other: i32 = Game("iObjectivesWaitTime:Interface", 250),
    }
}

/// Something new that the HUD tells the player with a sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    /// A quest began.
    QuestStarted,
    /// A quest was completed. Its record has this number for the group that it belongs to.
    QuestCompleted(u8),
    /// A quest failed.
    QuestFailed,
    /// Something about what a quest asks for. It has no sound and no heading.
    Objective,
    /// The player found a place. Its marker can be of a kind that the game does not know.
    PlaceFound(Option<Kind>),
}

impl News {
    /// The setting with the text before the name of the quest or place, such as "Completed".
    pub fn heading(self) -> Option<&'static str> {
        match self {
            Self::QuestStarted => Some("sHUDStarted"),
            Self::QuestCompleted(_) => Some("sHUDCompleted"),
            Self::QuestFailed => Some("sHUDFailed"),
            Self::Objective => None,
            Self::PlaceFound(_) => Some("sDiscoveredText"),
        }
    }

    /// The editor ID of its sound or music.
    pub fn sound(self) -> Option<&'static str> {
        match self {
            Self::QuestStarted => Some("UIQuestNew"),
            Self::QuestCompleted(group) => Some(match group {
                1 => "MUSQuestCompleteMainQuest",
                2 => "MUSQuestCompleteBrotherhood",
                3 => "MUSQuestCompleteInstitute",
                4 => "MUSQuestCompleteMinutemen",
                5 => "MUSQuestCompleteRailroad",
                _ => "UIQuestComplete",
            }),
            Self::QuestFailed => Some("UIQuestUpdate"),
            Self::Objective => None,
            Self::PlaceFound(kind) => Some(kind.map_or(Kind::USUAL_SOUND, Kind::discovery_sound)),
        }
    }

    /// For how many milliseconds other news wait.
    pub fn pause(self, pauses: &Pauses) -> i32 {
        match self {
            Self::QuestStarted | Self::QuestCompleted(_) | Self::QuestFailed => pauses.quest,
            Self::Objective | Self::PlaceFound(_) => pauses.other,
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;

    use super::{BenchUse, GameMenu, Kind, News, Workbench};

    #[test]
    fn menus_are_found_by_name() {
        assert_eq!(GameMenu::Special.name(), Name::new("SPECIALMenu"));
        assert_eq!(GameMenu::Workshop.name(), Name::new("workshopmenu"));
    }

    #[test]
    fn workbenches_open_their_menu() {
        let uses = [2, 7, 8, 5, 9].map(|number| Workbench::from_number(number).unwrap().when_used(false));
        let refuses = BenchUse::Refuses;
        assert_eq!(
            uses,
            [
                refuses("sModMenuNoWeaponsToMod"),
                refuses("sModMenuNoArmorToMod"),
                refuses("sModMenuNoPowerArmorToMod"),
                BenchUse::Opens(GameMenu::Cooking),
                BenchUse::ChoosesRobot,
            ]
        );
        assert_eq!(Workbench::PowerArmor.when_used(true), BenchUse::Opens(GameMenu::PowerArmorMod));
        assert_eq!(Workbench::from_number(1), None);
    }

    #[test]
    fn places_sound_like_what_they_are() {
        assert_eq!(News::PlaceFound(Some(Kind::Vault)).sound(), Some("MUSDiscoveryGeneric"));
        assert_eq!(News::PlaceFound(Some(Kind::Cave)).sound(), Some("MUSDiscoveryDungeon"));
        assert_eq!(News::QuestCompleted(0).sound(), Some("UIQuestComplete"));
    }
}
