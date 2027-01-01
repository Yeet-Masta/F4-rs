//! What the player gets experience for.

use f4_core::{
    formulas::{
        difficulty::{Difficulty, DifficultyFactors},
        experience::Rewards,
        locks::{LockExperience, LockLevel},
        persuasion::{Challenge, Persuasion},
    },
    settings::settings,
};

/// Something that the player gets experience for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// Somebody died by the player's hand, or by that of a companion.
    Kill {
        /// What the record of who died says, for its level.
        worth: i16,
        /// The difficulty of the game.
        difficulty: Difficulty,
        /// Whether it was the player, and not a companion.
        by_player: bool,
    },
    /// Picked or forced a lock.
    Lock(LockLevel),
    /// Hacked a terminal. Nothing is for one that is easier than all levels.
    Terminal(Option<LockLevel>),
    /// Persuaded somebody.
    Persuasion(Option<Challenge>),
    /// Found a place on the map.
    Place,
    /// Finished a quest, for which its record has this many points.
    Quest(f32),
    /// Built something in a settlement, whose recipe has this value.
    Building(i32),
    /// Made something from a recipe with this value at this kind of bench.
    Making(Bench, u32),
}

/// Where the player makes something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bench {
    /// Weapons, armor and power armor.
    Mods,
    /// Food, drugs and grenades.
    Cooking,
    /// Robots.
    Robots,
}

settings! {
    /// Experience for finding places.
    pub struct Discovery {
        /// For each new mark on the map.
        place: i32 = Game("iXPRewardDiscoverMapMarker", 10),
    }

    /// Experience for building in settlements.
    pub struct WorkshopBuilding {
        /// For anything.
        base: f32 = Game("fWorkshopExperienceBase", 0.0),
        /// For each cap of its value.
        value_factor: f32 = Game("fWorkshopExperienceMult", 0.5),
        /// The most for one thing.
        most: f32 = Game("fWorkshopExperienceMax", 200.0),
    }

    /// Experience for what is made at benches.
    pub struct Crafting {
        /// For any mod.
        mod_base: f32 = Game("fWorkbenchExperienceBase", 0.0),
        /// For each cap of a mod's value.
        mod_value_factor: f32 = Game("fWorkbenchExperienceMult", 0.5),
        /// The most for a mod.
        mod_most: f32 = Game("fWorkbenchExperienceMax", 200.0),
        /// For anything that is cooked.
        cooking_base: f32 = Game("fCookingExpBase", 0.0),
        /// For each cap of its value.
        cooking_value_factor: f32 = Game("fCookingExpMult", 0.5),
        /// The most for something that is cooked.
        cooking_most: f32 = Game("fCookingExpMax", 200.0),
        /// For any part of a robot.
        robot_base: f32 = Game("fRobotExpBase", 0.0),
        /// For each cap of its value.
        robot_value_factor: f32 = Game("fRobotExpMult", 0.5),
        /// The most for a part of a robot.
        robot_most: f32 = Game("fRobotExpMax", 200.0),
    }
}

impl WorkshopBuilding {
    /// The points for something whose recipe has this `value`.
    fn points(&self, value: i32) -> f32 {
        let points = (value as f32 * self.value_factor + self.base).floor();
        let points = if points >= 0.0 { points } else { 0.0 };
        if points >= self.most { self.most } else { points }
    }
}

impl Crafting {
    /// The points for something whose recipe has this `value`: nothing without one, otherwise at least 1.
    fn points(&self, bench: Bench, value: u32) -> f32 {
        if value == 0 {
            return 0.0;
        }
        let (base, factor, most) = match bench {
            Bench::Mods => (self.mod_base, self.mod_value_factor, self.mod_most),
            Bench::Cooking => (self.cooking_base, self.cooking_value_factor, self.cooking_most),
            Bench::Robots => (self.robot_base, self.robot_value_factor, self.robot_most),
        };
        let points = (value as f32 * factor + base).floor();
        let points = if points < 1.0 { 1.0 } else { points };
        if points >= most { most } else { points }
    }
}

/// The settings that say what each [`Deed`] is worth.
#[derive(Clone, Copy, Debug, Default)]
pub struct Earnings {
    /// For terminals, and what intelligence does for all.
    pub rewards: Rewards,
    /// What the difficulty changes.
    pub difficulty: DifficultyFactors,
    /// For locks.
    pub locks: LockExperience,
    /// For persuading.
    pub persuasion: Persuasion,
    /// For places.
    pub discovery: Discovery,
    /// For settlements.
    pub building: WorkshopBuilding,
    /// For benches.
    pub crafting: Crafting,
}

impl Deed {
    /// The place of the game at which perks change the points of this deed alone, if there is one. The number is
    /// [`PerkChange::place`](f4_forms::perk::PerkChange::place).
    pub fn perk_place(&self) -> Option<u8> {
        match self {
            Self::Kill { by_player, .. } => by_player.then_some(82),
            Self::Place => Some(120),
            Self::Lock(_)
            | Self::Terminal(_)
            | Self::Persuasion(_)
            | Self::Quest(_)
            | Self::Building(_)
            | Self::Making(..) => None,
        }
    }
}

impl Earnings {
    /// The place of the game at which perks change all points, except those that are given [as they are](Self::earned).
    pub const PERK_PLACE: u8 = 22;

    /// What a deed is worth, before perks and intelligence.
    pub fn points(&self, deed: Deed) -> f32 {
        match deed {
            Deed::Kill { worth, difficulty, .. } => self.difficulty.experience(f32::from(worth), difficulty),
            Deed::Lock(level) => self.locks.points(level),
            // Terminals use the factors for the difficulty of the game, by their own difficulty.
            Deed::Terminal(level) => {
                let difficulty = match level {
                    None => Difficulty::Easy,
                    Some(LockLevel::Easy) => Difficulty::Normal,
                    Some(LockLevel::Average) => Difficulty::Hard,
                    Some(LockLevel::Hard | LockLevel::VeryHard) => Difficulty::VeryHard,
                };
                self.difficulty.experience(self.rewards.hacking, difficulty)
            }
            Deed::Persuasion(challenge) => self.persuasion.experience(challenge),
            Deed::Place => self.discovery.place as f32,
            Deed::Quest(points) => points,
            Deed::Building(value) => self.building.points(value),
            Deed::Making(bench, value) => self.crafting.points(bench, value),
        }
    }

    /// What is added to the experience of a player with `intelligence` for a reward of `points`, or nothing if there
    /// are none. The intelligence is the one within the limits of that value. `perks` is asked about the place
    /// [`Self::PERK_PLACE`].
    ///
    /// Scripts can also give points as they are, which skips this.
    pub fn earned(&self, points: f32, intelligence: f32, perks: impl FnOnce(f32) -> f32) -> Option<f32> {
        (points > 0.0).then(|| perks(self.rewards.earned(points, intelligence)))
    }
}
