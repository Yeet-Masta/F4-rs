//! Whose things are.

use f4_formats::plugin::Tag;
use f4_forms::{
    Any, FormId, FormType, Forms, Link,
    activator::{Activator, Furniture, Terminal},
    cell::{self, Cell},
    furnishing::{Door, IdleMarker},
    global::Global,
    zone::EncounterZone,
};
use f4_save::ReferenceChanges;

use crate::{ReferenceKey, References};

/// What a reference or a cell says itself about whose it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ownership {
    /// Who owns it.
    pub owner: Option<Owner>,
    /// The rank in the faction that owns it from which one may use it.
    pub rank: Option<i32>,
    /// A number that has to be 1 for the owner to have it. No record of a reference has one.
    pub global: Option<Link<Global>>,
}

/// The owner of something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Owner {
    /// Who it is.
    pub who: Who,
    /// Whether it is no crime to use it.
    pub is_no_crime: bool,
}

/// Who can own something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    /// A faction, or everybody with the same base, who mostly is a single person.
    Base(Link<Any>),
    /// A single actor in the world. The original gives their base where it asks for the owner.
    Actor(FormId),
}

/// What is around a reference, and can have an owner too.
#[derive(Clone, Copy, Debug, Default)]
pub struct Around<'a> {
    /// The area with enemies that the reference belongs to.
    pub zone: Option<&'a EncounterZone>,
    /// What the cell says about itself.
    pub cell: Option<&'a Ownership>,
    /// The area with enemies that the cell belongs to, which can be another one.
    pub cell_zone: Option<&'a EncounterZone>,
}

impl Ownership {
    /// What a cell's record says.
    pub fn of_cell(cell: &Cell) -> Self {
        Self::from_record(cell.owner.as_ref(), cell.owner_rank)
    }

    /// What a record says.
    pub(crate) fn from_record(owner: Option<&cell::Ownership>, rank: Option<i32>) -> Self {
        let owner = owner.and_then(|owner| {
            let actor = Some(FormId(owner.reference)).filter(|&actor| actor != FormId(0)).map(Who::Actor);
            let who = actor.or(owner.owner.map(Who::Base))?;
            Some(Owner { who, is_no_crime: owner.is_no_crime })
        });
        Self { owner, rank, global: None }
    }

    fn who(&self) -> Option<Who> {
        self.owner.map(|owner| owner.who)
    }
}

impl References {
    /// Who owns something: it says so itself, or else the door that it leads to, the area with enemies or the cell.
    ///
    /// Actors only belong to whom they say themselves. Doors, furniture and what else one only uses do not belong to
    /// the owner of their place.
    pub fn owner(&self, key: ReferenceKey, around: Around<'_>, forms: &Forms) -> Option<Who> {
        const ONLY_USED: [Tag; 5] = [Activator::TAG, Door::TAG, Furniture::TAG, IdleMarker::TAG, Terminal::TAG];

        let own = |key| self.extra.ownerships.get(key).and_then(Ownership::who);
        let owner = own(key);
        if owner.is_some() || self.actor(key).is_some() {
            return owner;
        }
        if let Some(owner) = self.other_door(key).and_then(own) {
            return Some(owner);
        }
        let base = self.get(key)?.base.and_then(|base| forms.type_of(base.id));
        if base.is_some_and(|base| ONLY_USED.contains(&base)) {
            return None;
        }
        let of_zone = |zone: Option<&EncounterZone>| zone.and_then(|zone| zone.owner).map(Who::Base);
        of_zone(around.zone).or_else(|| around.cell.and_then(Ownership::who)).or_else(|| of_zone(around.cell_zone))
    }

    /// The rank that one needs in the faction that owns something. It is looked for in the same places as the
    /// [owner](Self::owner), but not always found in the same one.
    pub fn owner_rank(&self, key: ReferenceKey, around: Around<'_>) -> i32 {
        const NONE: i32 = -1;
        let own = |key| self.extra.ownerships.get(key)?.rank;
        own(key)
            .or_else(|| self.other_door(key).and_then(own))
            .or_else(|| around.zone.map(|zone| zone.owner_rank.into()).filter(|&rank| rank != NONE))
            .or_else(|| around.cell.and_then(|cell| cell.rank))
            .unwrap_or(0)
    }

    /// The number that has to be 1 for the owner to have something.
    pub fn owner_global(&self, key: ReferenceKey, around: Around<'_>) -> Option<Link<Global>> {
        let own = |key| self.extra.ownerships.get(key)?.global;
        own(key).or_else(|| self.other_door(key).and_then(own)).or_else(|| around.cell.and_then(|cell| cell.global))
    }

    /// Gives something to somebody, or to nobody. Of two doors, only this one has an owner then.
    ///
    /// Using it is a crime from now on. Its rank and its global stay.
    pub fn set_owner(&mut self, key: ReferenceKey, owner: Option<Who>) {
        let owner = owner.map(|who| Owner { who, is_no_crime: false });
        for (key, owner) in [(Some(key), owner), (self.other_door(key), None)] {
            let Some((key, reference)) = key.and_then(|key| Some((key, self.get_mut(key)?))) else {
                continue;
            };
            reference.changes |= ReferenceChanges::OWNER;
            if let Some(ownership) = self.extra.ownerships.get_mut(key) {
                ownership.owner = owner;
            } else if owner.is_some() {
                self.extra.ownerships.insert(key, Ownership { owner, ..Ownership::default() });
            }
        }
    }
}
