//! Somebody sends a trespasser away.

use f4_forms::{Any, Link};

/// How far somebody is with sending a trespasser away.
///
/// The game keeps it with the trespasser, so everybody who sends them away goes on with the same one.
#[derive(Clone, Debug, PartialEq)]
pub struct Eviction {
    /// How many seconds it takes until the next warning.
    pub until_warning: f32,
    /// How many warnings there were.
    pub warnings: i32,
    /// Who owns the place: a person or a faction.
    pub owner: Option<Link<Any>>,
    /// The number of the crime that it became, if it did.
    pub crime: Option<u32>,
    /// How many warnings there are before it becomes a crime.
    pub patience: i32,
    /// How many people do it.
    pub people: i32,
}

impl Default for Eviction {
    fn default() -> Self {
        Self { until_warning: 0.0, warnings: 0, owner: None, crime: None, patience: 3, people: 0 }
    }
}

impl Eviction {
    /// More people than this do not send somebody away at the same time.
    const MOST_PEOPLE: i32 = 2;

    /// One that begins now.
    pub fn new(owner: Link<Any>, patience: i32) -> Self {
        Self { owner: Some(owner), patience, ..Self::default() }
    }

    /// Whether another one can join.
    pub fn has_room(&self) -> bool {
        self.people < Self::MOST_PEOPLE
    }
}
