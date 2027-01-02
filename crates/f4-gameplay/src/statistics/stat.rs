//! Which statistics there are.

/// A group of statistics. The values are the numbers that saves have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Category {
    /// What fits nowhere else.
    General = 0,
    /// Quests and their objectives.
    Quest = 1,
    /// Who was killed, and how.
    Combat = 2,
    /// What was made, and what for.
    Crafting = 3,
    /// What is forbidden.
    Crime = 4,
    /// The settlement. No menu shows these, and nothing in the program changes them.
    Settlement = 5,
    /// What no menu shows, such as the best scores of games on holotapes.
    Hidden = 7,
}

impl Category {
    /// The groups that the Pip-Boy shows, in its order.
    pub const SHOWN: [Self; 5] = [Self::General, Self::Quest, Self::Combat, Self::Crafting, Self::Crime];

    /// The number that saves have for it.
    pub const fn number(self) -> u8 {
        self as u8
    }
}

/// Declares [`Stat`]: in groups, each with the name that scripts and saves use.
macro_rules! statistics {
    ($($category:ident { $($stat:ident = $name:literal $($flag:ident)?,)* })*) => {
        /// A statistic that the game itself has. They are in the order of the Pip-Boy and of saves.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[expect(missing_docs, reason = "the names say it")]
        pub enum Stat {
            $($($stat,)*)*
        }

        impl Stat {
            /// All of them, in their order.
            pub const ALL: &[Self] = &[$($(Self::$stat,)*)*];

            /// The name that scripts, conditions and saves use. It is never translated.
            pub const fn name(self) -> &'static str {
                match self {
                    $($(Self::$stat => $name,)*)*
                }
            }

            /// The group that it is in.
            pub const fn category(self) -> Category {
                match self {
                    $($(Self::$stat => Category::$category,)*)*
                }
            }

            /// The name of the game setting with the title that players see. Those that are
            /// [hidden](Category::Hidden) need none.
            pub const fn title_setting(self) -> Option<&'static str> {
                if matches!(self, Self::SupplyLinesCreated) {
                    // The original has this name with a letter missing, and so do its plugins.
                    return Some("sMiscStatSuppyLinesCreated");
                }
                match self {
                    $($(Self::$stat => match Category::$category {
                        Category::Hidden => None,
                        _ => Some(concat!("sMiscStat", stringify!($stat))),
                    },)*)*
                }
            }

            /// Whether the Pip-Boy shows it only if it is not 0, as for factions that the player may never meet.
            pub const fn is_secret_at_first(self) -> bool {
                match self {
                    $($(Self::$stat => statistics!(@flag $($flag)?),)*)*
                }
            }
        }
    };
    (@flag) => { false };
    (@flag secret_at_first) => { true };
}

statistics! {
    General {
        LocationsDiscovered = "Locations Discovered",
        DungeonsCleared = "Dungeons Cleared",
        DaysPassed = "Days Passed",
        HoursSlept = "Hours Slept",
        HoursWaiting = "Hours Waiting",
        CapsFound = "Caps Found",
        MostCapsCarried = "Most Caps Carried",
        JunkCollected = "Junk Collected",
        ChestsLooted = "Chests Looted",
        SkillBooksRead = "Skill Books Read",
        FoodEaten = "Food Eaten",
        StimpaksTaken = "Stimpaks Taken",
        RadXTaken = "Rad-X Taken",
        RadAwayTaken = "RadAway Taken",
        ChemsTaken = "Chems Taken",
        FusionCoresConsumed = "Fusion Cores Consumed",
        TimesAddicted = "Times Addicted",
        MinesDisarmed = "Mines Disarmed",
        PantsExploded = "Pants Exploded",
        CorpsesEaten = "Corpses Eaten",
        SpeechSuccesses = "Speech Successes",
        BobbleheadsCollected = "Bobbleheads Collected",
        SandmanKills = "Sandman Kills",
        ParalyzingPunches = "Paralyzing Punches",
        RobotsDisabled = "Robots Disabled",
        MysteriousStrangerVisits = "Mysterious Stranger Visits",
        InvestmentsMade = "Investments Made",
        AnimalsFriended = "Animals Friended",
        WastelandWhispers = "Wasteland Whispers",
        Intimidations = "Intimidations",
        CoresEjected = "Cores Ejected",
        BrightIdeas = "Bright Ideas",
        SurvivalLevelUps = "Survival Level-Ups",
        DaysSurvived = "Days Survived",
    }
    Hidden {
        FatmanDeaths = "Fatman Deaths",
        GameDifficulty = "Game Difficulty",
        SurvivalDenied = "Survival Denied",
    }
    Quest {
        QuestsCompleted = "Quests Completed",
        MiscObjectivesCompleted = "Misc Objectives Completed",
        MainQuestsCompleted = "Main Quests Completed",
        SideQuestsCompleted = "Side Quests Completed",
        BoSQuestsCompleted = "Brotherhood of Steel Quests Completed" secret_at_first,
        InstQuestsCompleted = "Institute Quests Completed" secret_at_first,
        MMQuestsCompleted = "Minutemen Quests Completed" secret_at_first,
        RRQuestsCompleted = "Railroad Quests Completed" secret_at_first,
        DLC01QuestsCompleted = "DLC01 Quests Completed" secret_at_first,
    }
    Combat {
        PeopleKilled = "People Killed",
        AnimalsKilled = "Animals Killed",
        CreaturesKilled = "Creatures Killed",
        RobotsKilled = "Robots Killed",
        SynthsKilled = "Synths Killed",
        TurretsKilled = "Turrets Killed",
        LegendaryEnemiesKilled = "Legendary Enemies Killed",
        CriticalStrikes = "Critical Strikes",
        SneakAttacks = "Sneak Attacks",
        Backstabs = "Backstabs",
        WeaponsDisarmed = "Weapons Disarmed",
        GrandSlams = "Grand Slams",
        FitsOfRage = "Fits of Rage",
        MoneyShots = "Money Shots",
        GrimReaperSprints = "Grim Reaper Sprints",
        FourLeafClovers = "Four Leaf Clovers",
        Ricochets = "Ricochets",
    }
    Crafting {
        WeaponsImproved = "Weapons Improved",
        ArmorImproved = "Armor Improved",
        PlantsHarvested = "Plants Harvested",
        ChemsCrafted = "Chems Crafted",
        FoodCooked = "Food Cooked",
        WorkshopsUnlocked = "Workshops Unlocked",
        ItemsScrapped = "Items Scrapped",
        ObjectsBuilt = "Objects Built",
        SupplyLinesCreated = "Supply Lines Created",
    }
    Crime {
        LocksPicked = "Locks Picked",
        ComputersHacked = "Computers Hacked",
        PocketsPicked = "Pockets Picked",
        ItemsStolen = "Items Stolen",
        Assaults = "Assaults",
        Murders = "Murders",
        Trespasses = "Trespasses",
    }
    Settlement {
        People = "People",
        Buildings = "Buildings",
        Power = "Power",
        Food = "Food",
        Water = "Water",
        Happiness = "Happiness",
    }
    Hidden {
        MinigameRedMenace = "HSRedMenace",
        MinigameAtomicCommand = "HSAtomicCommand",
        MinigameZetaInvaders = "HSZetaInvaders",
        MinigamePipfall = "HSPipfall",
        MinigameJangles = "HSJangles",
        MinigameGrognak = "HSGrognak",
        MinigameAutomatron = "HSAutomatron",
        PlayedFutureRetroHolotape = "PlayedFutureRetroHolotape",
        RobotsImproved = "Robots Improved",
        LocationsDiscoveredDLC03 = "DLC03 Locations Discovered",
        CreaturesKilledDLC03 = "Creatures Killed DLC03",
        ItemsCraftedDLC03 = "Items Crafted DLC03",
        NukaColaFlavorsCreated = "Nuka Cola Flavors Created",
        CreaturesKilledNukaWorld = "Nuka World Creatures Killed",
    }
}
