//! What counts as a crime, who remembers it, and what it costs.
//!
//! [`Law`] has all that the game remembers about crimes. What it needs to know about people comes through [`People`],
//! and what others have to do about a crime goes out as a list of [`Consequence`]s.

pub mod alarm;
pub mod bounties;
pub mod fines;
pub mod grudges;
pub mod law;
pub mod list;
pub mod offenses;
pub mod ownership;
pub mod people;
pub mod persuasion;
pub mod reaction;
pub mod saved;

use f4_forms::{Any, Link, faction::Faction};
use f4_world::{ActorKey, ReferenceKey, ownership::Who};

pub use {
    bounties::Bounties,
    fines::Fines,
    grudges::Grudges,
    law::{Consequence, Law},
    list::{CrimeKey, Crimes},
    offenses::Offenses,
    people::People,
};

/// What somebody did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CrimeKind {
    /// Took something that is not theirs.
    Steal,
    /// Was caught with a hand in somebody's pocket.
    Pickpocket,
    /// Went where they may not be.
    Trespass,
    /// Attacked somebody who did not want to fight.
    Attack,
    /// Killed somebody like that.
    Murder,
    /// Got out of jail.
    Escape,
}

impl CrimeKind {
    /// All of them, in the order of their numbers in saves.
    pub const ALL: [Self; 6] =
        [Self::Steal, Self::Pickpocket, Self::Trespass, Self::Attack, Self::Murder, Self::Escape];

    /// Whether somebody was hurt. Factions keep two bounties, one for these crimes and one for all others.
    pub fn is_violent(self) -> bool {
        matches!(self, Self::Attack | Self::Murder)
    }
}

/// A crime that somebody may remember.
#[derive(Clone, Debug, PartialEq)]
pub struct Crime {
    /// What it was.
    pub kind: CrimeKind,
    /// A number that no other crime of this game has.
    pub number: u32,
    /// Who did it. It can be nobody that is known, for a murder.
    pub criminal: Option<ActorKey>,
    /// Who suffered from it, or what was stolen or entered.
    pub target: Option<ReferenceKey>,
    /// What was taken, and how many of it.
    pub loot: Option<(Link<Any>, u32)>,
    /// Whom it belonged to, if somebody said so.
    pub owner: Option<Who>,
    /// What the loot is worth, in caps.
    pub value: u32,
    /// What the loot weighs.
    pub weight: f32,
    /// Who knows of it.
    pub witnesses: Vec<ActorKey>,
    /// The faction that wants the fine.
    pub faction: Option<Link<Faction>>,
    /// The fine, in caps.
    pub fine: u32,
    /// When it happened, in seconds as the AI counts them.
    pub time: f32,
    /// The day on which it happened, counted from the start of the game.
    pub day: u32,
    /// Whether everything that follows at once was done. Until then nobody reacts to it.
    pub is_settled: bool,
    /// Whether somebody called for help because of it.
    pub is_reported: bool,
    /// Whether a guard comes because of it.
    pub guards_respond: bool,
    /// Whether it is too late to get away with it by killing all witnesses.
    pub is_known_for_good: bool,
    /// Whether a faction that heard of it took it over from another one.
    pub is_taken_over: bool,
    /// How many witnesses said something about it.
    pub comments: u16,
}

impl Crime {
    /// Something that just happened. Its [number](Self::number) comes from [`Crimes::add`].
    pub fn new(kind: CrimeKind, criminal: Option<ActorKey>, target: Option<ReferenceKey>, now: Now) -> Self {
        Self {
            kind,
            number: 0,
            criminal,
            target,
            loot: None,
            owner: None,
            value: 1,
            weight: 0.0,
            witnesses: Vec::new(),
            faction: None,
            fine: 0,
            time: now.seconds,
            day: now.day,
            is_settled: false,
            is_reported: false,
            guards_respond: false,
            is_known_for_good: false,
            is_taken_over: false,
            comments: 0,
        }
    }

    /// Lets somebody know of it.
    pub fn tell(&mut self, witness: ActorKey) {
        if !self.witnesses.contains(&witness) {
            self.witnesses.push(witness);
        }
    }
}

/// The time, in the ways that crimes are counted in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Now {
    /// Seconds as the AI counts them, without those in which the game is paused.
    pub seconds: f32,
    /// Days since the start of the game, with the part of this day that is over.
    pub days: f32,
    /// Whole days since the start of the game.
    pub day: u32,
    /// The date.
    pub date: Date,
}

impl Now {
    /// Hours since the start of the game.
    pub fn hours(&self) -> f32 {
        self.days * 24.0
    }
}

/// A day in the calendar. Later days are greater.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[expect(missing_docs, reason = "the names say it")]
pub struct Date {
    pub year: u32,
    pub month: u32,
    /// Days that are added go beyond the end of the month, as in the original.
    pub day: u32,
}
