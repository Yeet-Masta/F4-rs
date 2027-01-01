//! What the player does that statistics count, and what raises which.

use f4_core::name::Name;
use f4_forms::{
    Any, Forms, Link, activator::Furniture, equipment::WeaponKind, keyword::Keyword, magic::Ingestible,
    quest::Objective, world::World,
};
use f4_script::Request;

use super::{Stat, Statistics};

/// Something that the player did, or that happened to them. Whoever tells this checks that it was the player.
///
/// Keywords are all that something has, also those that a changed item has instead of the usual ones, and the one that
/// the game gives to everything of a kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event<'a> {
    /// They found a place on the map.
    LocationDiscovered {
        /// The world that its marker is in, or nothing for one inside.
        world: Option<Link<World>>,
    },
    /// They cleared a location.
    LocationCleared,
    /// It is another day.
    DaysPassed {
        /// How many days later it is.
        days: i32,
        /// Whether the game is played in survival mode.
        is_survival: bool,
    },
    /// They slept for an hour.
    HourSlept,
    /// They waited for an hour.
    HourWaited,
    /// They got caps or gave some away.
    CapsChanged {
        /// How many they had.
        before: i32,
        /// How many they have by this change.
        after: i32,
        /// How many they carry when this is told.
        carried: i32,
    },
    /// They picked up junk.
    JunkFound {
        /// How many pieces.
        count: i32,
    },
    /// They looked into a container for the first time that [is a chest](Labels::is_chest).
    ChestLooted,
    /// They read a book or a magazine.
    BookRead {
        /// Its keywords.
        keywords: &'a [Link<Keyword>],
    },
    /// They ate, drank or took something.
    Consumed {
        /// What it was.
        item: Link<Ingestible>,
        /// Its keywords.
        keywords: &'a [Link<Keyword>],
    },
    /// They ate an ingredient that is food.
    IngredientEaten,
    /// Their power armor used up a fusion core.
    FusionCoreConsumed,
    /// They threw the fusion core out of their power armor.
    FusionCoreEjected,
    /// They became addicted to something.
    Addicted,
    /// They disarmed a mine.
    MineDisarmed,
    /// They killed somebody with an explosive that they put into their pockets.
    PocketExploded,
    /// They ate somebody.
    CorpseEaten,
    /// They persuaded somebody.
    SpeechSucceeded,
    /// They found a bobblehead.
    BobbleheadCollected,
    /// They killed somebody who slept, with the perk for it.
    SandmanKill,
    /// They were killed by a mini nuke.
    KilledByFatman,
    /// They invested into a shop.
    InvestmentMade,
    /// They are of a higher level.
    LevelIncreased {
        /// Whether the game is played in survival mode.
        is_survival: bool,
    },
    /// They completed a quest.
    QuestCompleted {
        /// The [kind](f4_forms::quest::Quest::kind) of the quest.
        kind: u8,
    },
    /// An objective is completed that was shown, and was not before.
    ObjectiveCompleted {
        /// The objective.
        objective: &'a Objective,
        /// The [kind](f4_forms::quest::Quest::kind) of its quest.
        kind: u8,
    },
    /// They killed somebody.
    Kill(Victim<'a>),
    /// They hit critically.
    CriticalHit {
        /// Whether nobody had seen them.
        is_sneaking: bool,
        /// The kind of weapon, if they had one.
        weapon: Option<WeaponKind>,
    },
    /// They knocked a weapon out of somebody's hands.
    Disarmed,
    /// A ricochet hit somebody, by the perk for it.
    Ricochet,
    /// The mysterious stranger came.
    MysteriousStranger,
    /// They made something.
    ItemCrafted {
        /// Where they made it.
        workbench: Option<&'a Furniture>,
        /// The keywords of what they made.
        product: &'a [Link<Keyword>],
    },
    /// They harvested a plant.
    Harvested,
    /// They scrapped something in a settlement.
    ItemScrapped,
    /// They built something in a settlement.
    ItemPlaced,
    /// They picked a lock.
    LockPicked,
    /// They stole from somebody's pockets.
    Pickpocketed {
        /// Whether it was the first thing that they took this time.
        is_first: bool,
    },
    /// They hacked a terminal.
    TerminalHacked,
    /// They stole something that was not in somebody's pockets.
    ItemsStolen {
        /// How many.
        count: i32,
    },
    /// They committed the crime of assault.
    Assault,
    /// They committed the crime of murder.
    Murder,
    /// They trespassed.
    Trespass,
}

/// Somebody whom the player killed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Victim<'a> {
    /// The keywords of their race.
    pub race: &'a [Link<Keyword>],
    /// Their own keywords.
    pub keywords: &'a [Link<Keyword>],
    /// Whether they were legendary.
    pub is_legendary: bool,
    /// Whether a Nuka-Cola still works on the player, which is the spell of the default object `NukaColaSpell_DO`.
    pub player_drank_nuka_cola: bool,
}

/// The forms that say what something counts as. They are default objects, which plugins can change.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Labels {
    /// What a container has that is a chest, by `LootableChestKeyword_DO`.
    pub chest: Option<Link<Keyword>>,
    /// What magazines have, by `FeaturedItem_DO`.
    pub featured_item: Option<Link<Keyword>>,
    /// What food has, by `FOIK`.
    pub food: Option<Link<Keyword>>,
    /// What chems have, by `CHIK`.
    pub chem: Option<Link<Keyword>>,
    /// What all kinds of stimpaks have, by `KeywordStimpakObject_DO`.
    pub stimpak: Option<Link<Keyword>>,
    /// The only item that counts as RadAway, by `RadAwayObject_DO`.
    pub rad_away: Option<Link<Ingestible>>,
    /// The only item that counts as Rad-X, by `RadXObject_DO`.
    pub rad_x: Option<Link<Ingestible>>,
    /// What races of people have, by `ActorTypeHuman_DO`.
    pub human: Option<Link<Keyword>>,
    /// What races of synths have, by `ActorTypeSynth_DO`.
    pub synth: Option<Link<Keyword>>,
    /// What races of animals have, by `ANML`.
    pub animal: Option<Link<Keyword>>,
    /// What races of robots have, by `BEEP`.
    pub robot: Option<Link<Keyword>>,
    /// What races of turrets have, by `ActorTypeTurret_DO`.
    pub turret: Option<Link<Keyword>>,
    /// What the creatures of Far Harbor have, by `ActorTypeCreatureDLC03_DO`.
    pub far_harbor_creature: Option<Link<Keyword>>,
    /// What the creatures of Nuka-World have, by `ActorTypeCreatureNukaWorld_DO`.
    pub nuka_world_creature: Option<Link<Keyword>>,
    /// What workbenches for food have, by `WorkbenchCookingKeyword_DO`.
    pub cooking_station: Option<Link<Keyword>>,
    /// What workbenches for chems have, by `WorkbenchChemlabKeyword_DO`.
    pub chemistry_station: Option<Link<Keyword>>,
    /// What items have that are made in Far Harbor, by `CraftedItemDLC03_DO`.
    pub far_harbor_item: Option<Link<Keyword>>,
    /// What mixed flavors of Nuka-Cola have, by `NukaColaRecipe_DO`.
    pub nuka_cola_flavor: Option<Link<Keyword>>,
    /// The world of Far Harbor, by `WorldSpaceDLC03_DO`.
    pub far_harbor: Option<Link<World>>,
}

/// The kinds of quests, as in their records. Only miscellaneous ones do not count as quests.
mod quest_kind {
    pub const MAIN: u8 = 1;
    pub const BROTHERHOOD: u8 = 2;
    pub const INSTITUTE: u8 = 3;
    pub const MINUTEMEN: u8 = 4;
    pub const RAILROAD: u8 = 5;
    pub const MISCELLANEOUS: u8 = 6;
    pub const SIDE: u8 = 7;
    pub const AUTOMATRON: u8 = 8;
}

/// The kinds of workbenches that count, as in the records of furniture.
mod workbench_kind {
    pub const WEAPONS: u8 = 2;
    /// For food and for chems.
    pub const COOKING: u8 = 5;
    pub const ARMOR: u8 = 7;
    pub const ROBOTS: u8 = 9;
}

/// The flag of an objective that statistics leave out.
const IS_NOT_COUNTED: u32 = 2;

impl Labels {
    /// Finds them among all forms.
    pub fn find(forms: &Forms) -> Self {
        /// The form that a default object is, by its name.
        fn named<T>(forms: &Forms, name: &str) -> Option<Link<T>> {
            typed(forms.default_objects.get(forms.named(Name::new(name))?)?.data.form)
        }
        /// The form that the list of default objects has for four letters.
        fn listed<T>(forms: &Forms, letters: [u8; 4]) -> Option<Link<T>> {
            typed(forms.default_object_lists.iter().next()?.data.forms.get(&letters).copied().flatten())
        }
        fn typed<T>(link: Option<Link<Any>>) -> Option<Link<T>> {
            link.map(|link| Link::new(link.id))
        }

        Self {
            chest: named(forms, "LootableChestKeyword_DO"),
            featured_item: named(forms, "FeaturedItem_DO"),
            food: listed(forms, *b"FOIK"),
            chem: listed(forms, *b"CHIK"),
            stimpak: named(forms, "KeywordStimpakObject_DO"),
            rad_away: named(forms, "RadAwayObject_DO"),
            rad_x: named(forms, "RadXObject_DO"),
            human: named(forms, "ActorTypeHuman_DO"),
            synth: named(forms, "ActorTypeSynth_DO"),
            animal: listed(forms, *b"ANML"),
            robot: listed(forms, *b"BEEP"),
            turret: named(forms, "ActorTypeTurret_DO"),
            far_harbor_creature: named(forms, "ActorTypeCreatureDLC03_DO"),
            nuka_world_creature: named(forms, "ActorTypeCreatureNukaWorld_DO"),
            cooking_station: named(forms, "WorkbenchCookingKeyword_DO"),
            chemistry_station: named(forms, "WorkbenchChemlabKeyword_DO"),
            far_harbor_item: named(forms, "CraftedItemDLC03_DO"),
            nuka_cola_flavor: named(forms, "NukaColaRecipe_DO"),
            far_harbor: named(forms, "WorldSpaceDLC03_DO"),
        }
    }

    /// Whether a container with these keywords is a chest whose looting counts.
    ///
    /// Each counts once. Whoever tells [`Event::ChestLooted`] remembers that, as a flag of the reference in saves.
    pub fn is_chest(&self, keywords: &[Link<Keyword>]) -> bool {
        has(keywords, self.chest)
    }

    /// What something counts as that the player ate, drank or took.
    fn consumed(&self, item: Link<Ingestible>, keywords: &[Link<Keyword>]) -> impl Iterator<Item = Stat> + use<> {
        let kind = if has(keywords, self.food) {
            Some(Stat::FoodEaten)
        } else if has(keywords, self.chem) {
            Some(Stat::ChemsTaken)
        } else {
            None
        };
        let medicine = if has(keywords, self.stimpak) {
            Some(Stat::StimpaksTaken)
        } else if self.rad_away == Some(item) {
            Some(Stat::RadAwayTaken)
        } else if self.rad_x == Some(item) {
            Some(Stat::RadXTaken)
        } else {
            None
        };
        [kind, medicine].into_iter().flatten()
    }

    /// What the death of somebody counts as. It is more than one thing if their race has several of the keywords.
    fn killed(&self, victim: Victim<'_>) -> Vec<Stat> {
        let mut stats: Vec<_> = victim.race.iter().filter_map(|&keyword| self.kind_of_victim(keyword)).collect();
        if stats.is_empty() {
            stats.push(Stat::CreaturesKilled);
        }
        if has(victim.keywords, self.far_harbor_creature) {
            stats.push(Stat::CreaturesKilledDLC03);
        }
        if victim.player_drank_nuka_cola && has(victim.keywords, self.nuka_world_creature) {
            stats.push(Stat::CreaturesKilledNukaWorld);
        }
        if victim.is_legendary {
            stats.push(Stat::LegendaryEnemiesKilled);
        }
        stats
    }

    /// What the death of somebody of a race with this keyword counts as, if the keyword says it.
    fn kind_of_victim(&self, keyword: Link<Keyword>) -> Option<Stat> {
        let kinds = [
            (self.synth, Stat::SynthsKilled),
            (self.human, Stat::PeopleKilled),
            (self.animal, Stat::AnimalsKilled),
            (self.robot, Stat::RobotsKilled),
            (self.turret, Stat::TurretsKilled),
        ];
        kinds.into_iter().find(|&(label, _)| label == Some(keyword)).map(|(_, stat)| stat)
    }

    /// What something counts as that the player made, by where it was made and by what it is.
    fn crafted(&self, workbench: Option<&Furniture>, product: &[Link<Keyword>]) -> impl Iterator<Item = Stat> + use<> {
        let product = if has(product, self.far_harbor_item) {
            Some(Stat::ItemsCraftedDLC03)
        } else if has(product, self.nuka_cola_flavor) {
            Some(Stat::NukaColaFlavorsCreated)
        } else {
            None
        };
        workbench.and_then(|workbench| self.made_at(workbench)).into_iter().chain(product)
    }

    /// What everything counts as that is made at a workbench.
    fn made_at(&self, workbench: &Furniture) -> Option<Stat> {
        let keywords = &workbench.activator.keywords.0;
        match workbench.workbench {
            workbench_kind::WEAPONS => Some(Stat::WeaponsImproved),
            workbench_kind::COOKING if has(keywords, self.cooking_station) => Some(Stat::FoodCooked),
            workbench_kind::COOKING if has(keywords, self.chemistry_station) => Some(Stat::ChemsCrafted),
            workbench_kind::ARMOR => Some(Stat::ArmorImproved),
            workbench_kind::ROBOTS => Some(Stat::RobotsImproved),
            _ => None,
        }
    }
}

/// Whether a label is among `keywords`. One that no plugin defines never is.
fn has(keywords: &[Link<Keyword>], label: Option<Link<Keyword>>) -> bool {
    label.is_some_and(|label| keywords.contains(&label))
}

/// What a completed quest of this kind counts as.
fn quest(kind: u8) -> impl Iterator<Item = Stat> {
    let line = match kind {
        quest_kind::MAIN => Some(Stat::MainQuestsCompleted),
        quest_kind::BROTHERHOOD => Some(Stat::BoSQuestsCompleted),
        quest_kind::INSTITUTE => Some(Stat::InstQuestsCompleted),
        quest_kind::MINUTEMEN => Some(Stat::MMQuestsCompleted),
        quest_kind::RAILROAD => Some(Stat::RRQuestsCompleted),
        quest_kind::SIDE => Some(Stat::SideQuestsCompleted),
        quest_kind::AUTOMATRON => Some(Stat::DLC01QuestsCompleted),
        _ => None,
    };
    line.into_iter().chain((kind != quest_kind::MISCELLANEOUS).then_some(Stat::QuestsCompleted))
}

/// What a critical hit counts as.
fn critical_hit(is_sneaking: bool, weapon: Option<WeaponKind>) -> impl Iterator<Item = Stat> {
    let sneak_attack = is_sneaking.then_some(Stat::SneakAttacks);
    let backstab = (is_sneaking && weapon.is_some_and(can_backstab)).then_some(Stat::Backstabs);
    [Some(Stat::CriticalStrikes), sneak_attack, backstab].into_iter().flatten()
}

/// Whether a critical hit from hiding with it is a backstab: fists and all weapons for one hand.
fn can_backstab(weapon: WeaponKind) -> bool {
    use WeaponKind::{
        Bow, Dagger, Grenade, Gun, HandToHand, Mace, Mine, OneHandAxe, OneHandSword, Staff, TwoHandAxe, TwoHandSword,
    };
    match weapon {
        HandToHand | OneHandSword | Dagger | OneHandAxe | Mace => true,
        TwoHandSword | TwoHandAxe | Bow | Staff | Gun | Grenade | Mine => false,
    }
}

impl Statistics {
    /// Counts something that the player did. Scripts that wait for one of the numbers hear of it through `requests`.
    ///
    /// What is not here is counted by scripts of the game, which call `Game.IncrementStat`.
    pub fn count(&mut self, event: Event<'_>, labels: &Labels, requests: &mut Vec<Request>) {
        let mut add = |stat, amount| self.change(stat, amount, requests);
        match event {
            Event::LocationDiscovered { world } => {
                if world.is_some() && world == labels.far_harbor {
                    add(Stat::LocationsDiscoveredDLC03, 1);
                }
                add(Stat::LocationsDiscovered, 1);
            }
            Event::LocationCleared => add(Stat::DungeonsCleared, 1),
            Event::DaysPassed { days, is_survival } => {
                add(Stat::DaysPassed, days);
                if is_survival {
                    add(Stat::DaysSurvived, days);
                }
            }
            Event::HourSlept => add(Stat::HoursSlept, 1),
            Event::HourWaited => add(Stat::HoursWaiting, 1),
            Event::CapsChanged { before, after, carried } => {
                self.raise_most_caps(carried, requests);
                if after > before {
                    self.change(Stat::CapsFound, after.wrapping_sub(before), requests);
                }
            }
            Event::JunkFound { count } => add(Stat::JunkCollected, count),
            Event::ChestLooted => add(Stat::ChestsLooted, 1),
            Event::BookRead { keywords } => {
                if has(keywords, labels.featured_item) {
                    add(Stat::SkillBooksRead, 1);
                }
            }
            Event::Consumed { item, keywords } => labels.consumed(item, keywords).for_each(|stat| add(stat, 1)),
            Event::IngredientEaten => add(Stat::FoodEaten, 1),
            Event::FusionCoreConsumed => add(Stat::FusionCoresConsumed, 1),
            Event::FusionCoreEjected => add(Stat::CoresEjected, 1),
            Event::Addicted => add(Stat::TimesAddicted, 1),
            Event::MineDisarmed => add(Stat::MinesDisarmed, 1),
            Event::PocketExploded => add(Stat::PantsExploded, 1),
            Event::CorpseEaten => add(Stat::CorpsesEaten, 1),
            Event::SpeechSucceeded => add(Stat::SpeechSuccesses, 1),
            Event::BobbleheadCollected => add(Stat::BobbleheadsCollected, 1),
            Event::SandmanKill => add(Stat::SandmanKills, 1),
            Event::KilledByFatman => add(Stat::FatmanDeaths, 1),
            Event::InvestmentMade => add(Stat::InvestmentsMade, 1),
            Event::LevelIncreased { is_survival } => {
                if is_survival {
                    add(Stat::SurvivalLevelUps, 1);
                }
            }
            Event::QuestCompleted { kind } => quest(kind).for_each(|stat| add(stat, 1)),
            Event::ObjectiveCompleted { objective, kind } => {
                if kind == quest_kind::MISCELLANEOUS && objective.flags & IS_NOT_COUNTED == 0 {
                    add(Stat::MiscObjectivesCompleted, 1);
                }
            }
            Event::Kill(victim) => labels.killed(victim).into_iter().for_each(|stat| add(stat, 1)),
            Event::CriticalHit { is_sneaking, weapon } => {
                critical_hit(is_sneaking, weapon).for_each(|stat| add(stat, 1));
            }
            Event::Disarmed => add(Stat::WeaponsDisarmed, 1),
            Event::Ricochet => add(Stat::Ricochets, 1),
            Event::MysteriousStranger => add(Stat::MysteriousStrangerVisits, 1),
            Event::ItemCrafted { workbench, product } => {
                labels.crafted(workbench, product).for_each(|stat| add(stat, 1));
            }
            Event::Harvested => add(Stat::PlantsHarvested, 1),
            Event::ItemScrapped => add(Stat::ItemsScrapped, 1),
            Event::ItemPlaced => add(Stat::ObjectsBuilt, 1),
            Event::LockPicked => add(Stat::LocksPicked, 1),
            Event::Pickpocketed { is_first } => {
                if is_first {
                    add(Stat::PocketsPicked, 1);
                }
                add(Stat::ItemsStolen, 1);
            }
            Event::TerminalHacked => add(Stat::ComputersHacked, 1),
            Event::ItemsStolen { count } => add(Stat::ItemsStolen, count),
            Event::Assault => add(Stat::Assaults, 1),
            Event::Murder => add(Stat::Murders, 1),
            Event::Trespass => add(Stat::Trespasses, 1),
        }
    }

    /// Notes how many caps the player carries, if they never had more. The original also does this when it starts.
    pub fn raise_most_caps(&mut self, carried: i32, requests: &mut Vec<Request>) {
        let most = self.get(Stat::MostCapsCarried);
        if carried > most {
            self.change(Stat::MostCapsCarried, carried.wrapping_sub(most), requests);
        }
    }
}
