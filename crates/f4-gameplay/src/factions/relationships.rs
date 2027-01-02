//! What single people are to each other.

use std::collections::HashMap;

use f4_core::settings::settings;
use f4_forms::{FormId, Forms, relationship::Relationship};

use super::Attitude;

/// How well two people like each other, from best to worst.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[expect(missing_docs, reason = "the names say it")]
pub enum Level {
    Lover,
    Ally,
    Confidant,
    Friend,
    /// Everybody whom nothing else is said about.
    #[default]
    Acquaintance,
    Rival,
    Foe,
    Enemy,
    Archnemesis,
}

impl Level {
    /// All of them, in the order of their numbers in records.
    pub const ALL: [Self; 9] = [
        Self::Lover,
        Self::Ally,
        Self::Confidant,
        Self::Friend,
        Self::Acquaintance,
        Self::Rival,
        Self::Foe,
        Self::Enemy,
        Self::Archnemesis,
    ];

    /// The number that scripts and conditions have for it: from 4 for lovers to -4.
    pub fn rank(self) -> i32 {
        4 - self as i32
    }

    /// The level with this [rank](Self::rank). Scripts can give any number; those that mean nothing are for
    /// acquaintances.
    pub fn from_rank(rank: i32) -> Self {
        Self::ALL.into_iter().find(|level| level.rank() == rank).unwrap_or_default()
    }
}

settings! {
    /// What the levels are worth when somebody decides whom to fight for.
    pub struct Values {
        /// Of [`Level::Lover`].
        lover: i32 = Game("iRelationshipLoverValue", 400),
        /// Of [`Level::Ally`].
        ally: i32 = Game("iRelationshipAllyValue", 300),
        /// Of [`Level::Confidant`]. Whoever is worth as much is an ally in a fight.
        confidant: i32 = Game("iRelationshipConfidantValue", 200),
        /// Of [`Level::Friend`].
        friend: i32 = Game("iRelationshipFriendValue", 100),
        /// Of [`Level::Acquaintance`]. Whoever is worth more is a friend in a fight.
        acquaintance: i32 = Game("iRelationshipAcquaintanceValue", 0),
        /// Of [`Level::Rival`].
        rival: i32 = Game("iRelationshipRivalValue", -100),
        /// Of [`Level::Foe`]. Whoever is worth less is an enemy in a fight.
        foe: i32 = Game("iRelationshipFoeValue", -200),
        /// Of [`Level::Enemy`].
        enemy: i32 = Game("iRelationshipEnemyValue", -300),
        /// Of [`Level::Archnemesis`].
        archnemesis: i32 = Game("iRelationshipArchnemesisValue", -400),
    }

    /// How much one may take from people without asking, in caps, by what they are to the player.
    pub struct Favors {
        /// For [`Level::Lover`].
        lover: i32 = Game("iFavorLoverValue", 400),
        /// For [`Level::Ally`].
        ally: i32 = Game("iFavorAllyValue", 300),
        /// For [`Level::Confidant`].
        confidant: i32 = Game("iFavorConfidantValue", 200),
        /// For [`Level::Friend`].
        friend: i32 = Game("iFavorFriendValue", 100),
        /// For [`Level::Acquaintance`].
        acquaintance: i32 = Game("iFavorAcquaintanceValue", 0),
        /// For [`Level::Rival`].
        rival: i32 = Game("iFavorRivalValue", 0),
        /// For [`Level::Foe`].
        foe: i32 = Game("iFavorFoeValue", 0),
        /// For [`Level::Enemy`].
        enemy: i32 = Game("iFavorEnemyValue", 0),
        /// For [`Level::Archnemesis`].
        archnemesis: i32 = Game("iFavorArchnemesisValue", 0),
    }
}

impl Values {
    /// What a level is worth.
    pub fn value(&self, level: Level) -> i32 {
        match level {
            Level::Lover => self.lover,
            Level::Ally => self.ally,
            Level::Confidant => self.confidant,
            Level::Friend => self.friend,
            Level::Acquaintance => self.acquaintance,
            Level::Rival => self.rival,
            Level::Foe => self.foe,
            Level::Enemy => self.enemy,
            Level::Archnemesis => self.archnemesis,
        }
    }

    /// What somebody does in a fight about somebody else who is worth so much to them.
    pub(super) fn attitude(&self, value: i32) -> Attitude {
        if value >= self.confidant {
            Attitude::Ally
        } else if value > self.acquaintance {
            Attitude::Friend
        } else if value < self.foe {
            Attitude::Enemy
        } else {
            Attitude::Neutral
        }
    }
}

impl Favors {
    /// What one may take from somebody of this level.
    pub fn value(&self, level: Level) -> i32 {
        match level {
            Level::Lover => self.lover,
            Level::Ally => self.ally,
            Level::Confidant => self.confidant,
            Level::Friend => self.friend,
            Level::Acquaintance => self.acquaintance,
            Level::Rival => self.rival,
            Level::Foe => self.foe,
            Level::Enemy => self.enemy,
            Level::Archnemesis => self.archnemesis,
        }
    }
}

/// What people are to each other now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Relationships {
    /// By the bases of both, of which the lower number is first.
    levels: HashMap<[FormId; 2], Level>,
}

impl Relationships {
    /// What the plugins say. If there are two records for the same people, the later one counts.
    pub fn from_records(forms: &Forms) -> Self {
        let mut relationships = Self::default();
        for Relationship { people, level, .. } in forms.relationships.iter().map(|form| &form.data) {
            let [Some(first), Some(second)] = people else { continue };
            let level = usize::try_from(*level).ok().and_then(|level| Level::ALL.get(level));
            relationships.set_level([first.id, second.id], level.copied().unwrap_or_default());
        }
        relationships
    }

    /// What two people are to each other, by their bases. It does not matter who is first.
    pub fn level(&self, people: [FormId; 2]) -> Level {
        self.levels.get(&in_order(people)).copied().unwrap_or_default()
    }

    /// Changes what two people are to each other.
    pub fn set_level(&mut self, people: [FormId; 2], level: Level) {
        if level == Level::default() {
            self.levels.remove(&in_order(people));
        } else {
            self.levels.insert(in_order(people), level);
        }
    }
}

fn in_order([first, second]: [FormId; 2]) -> [FormId; 2] {
    if first < second { [first, second] } else { [second, first] }
}
