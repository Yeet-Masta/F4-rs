//! What became of the special objects of locations, whose cells need not be loaded.

use std::collections::HashMap;

use f4_forms::{
    FormId,
    zone_state::{RespawnFactors, RespawnSettings, ZoneState},
};

use super::Atlas;
use crate::{ActorKey, Reference, References};

/// What the game remembers of an object with a role in a location.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fate {
    /// Whether it was killed. It may have [come back](Witness::is_dead) since.
    pub is_dead: bool,
    /// Whether it is not there for now.
    pub is_disabled: bool,
    /// Whether it was destroyed.
    pub is_destroyed: bool,
    /// When the player was near it last, in hours since the beginning of the game, 0, or
    /// [`ZoneState::WAS_RESET`].
    pub last_seen: u32,
}

/// What the game remembers of all such objects.
#[derive(Clone, Debug, Default)]
pub struct Fates {
    fates: HashMap<FormId, Fate>,
}

impl Fates {
    /// What the game remembers of an object, if something happened to it.
    pub fn get(&self, object: FormId) -> Option<Fate> {
        self.fates.get(&object).copied()
    }

    /// Forgets an object that the game made and does not need any more.
    pub(super) fn forget(&mut self, object: FormId) {
        self.fates.remove(&object);
    }

    /// Whether an object is not there for now: as what it is [only there with](Atlas), as the game remembers it, or
    /// as the plugins say.
    pub fn is_disabled(&self, object: FormId, atlas: &Atlas, references: &References) -> bool {
        // The original leaves out parents that do not exist.
        let parent = atlas.enable_parent(object);
        let parent = parent.and_then(|(parent, is_opposite)| {
            let parent: &Reference = references.get(references.key(parent.id)?)?;
            Some(parent.is_disabled() != is_opposite)
        });
        parent
            .or_else(|| self.get(object).map(|fate| fate.is_disabled))
            .unwrap_or_else(|| atlas.disabled.contains(&object))
    }

    /// Remembers that an object is there, or not for now.
    pub fn set_disabled(&mut self, object: FormId, is_disabled: bool) {
        self.fates.entry(object).or_default().is_disabled = is_disabled;
    }

    /// Remembers that somebody was killed, or lives again.
    pub fn set_dead(&mut self, object: FormId, is_dead: bool, atlas: &Atlas, references: &References) {
        self.known(object, atlas, references).is_dead = is_dead;
    }

    /// Remembers that an object was destroyed, or is whole again.
    pub fn set_destroyed(&mut self, object: FormId, is_destroyed: bool, atlas: &Atlas, references: &References) {
        self.known(object, atlas, references).is_destroyed = is_destroyed;
    }

    /// Remembers when the player was near an object.
    pub fn set_last_seen(&mut self, object: FormId, hour: u32, atlas: &Atlas, references: &References) {
        if self.get(object).unwrap_or_default().last_seen != hour {
            self.known(object, atlas, references).last_seen = hour;
        }
    }

    /// What is remembered of an object, to change it. Whether it is there has to be right from the start.
    fn known(&mut self, object: FormId, atlas: &Atlas, references: &References) -> &mut Fate {
        let is_disabled = self.is_disabled(object, atlas, references);
        self.fates.entry(object).or_insert(Fate { is_disabled, ..Fate::default() })
    }
}

/// Knows of objects that need not be loaded whether they are there and alive at a time.
#[derive(Clone, Copy, Debug)]
pub struct Witness<'a, F> {
    /// What the game remembers.
    pub fates: &'a Fates,
    /// What the plugins say.
    pub atlas: &'a Atlas,
    /// What is in the world.
    pub references: &'a References,
    /// When people come back.
    pub respawn: &'a RespawnSettings,
    /// What changes that.
    pub factors: Option<RespawnFactors>,
    /// The time, in hours since the beginning of the game.
    pub now: u32,
    /// Says of a dead actor in the world whether they would come back now.
    pub comes_back: F,
}

impl<F: Fn(ActorKey) -> bool> Witness<'_, F> {
    /// Whether an object is not there for now.
    pub fn is_disabled(&self, object: FormId) -> bool {
        self.fates.is_disabled(object, self.atlas, self.references)
    }

    /// Whether somebody is dead and did not come back.
    pub fn is_dead(&self, object: FormId) -> bool {
        let Some(fate) = self.fates.get(object).filter(|fate| fate.is_dead) else { return false };
        match self.references.key(object) {
            // Things in the world are never dead.
            Some(key) => self.references.actor(key).is_some_and(|actor| !(self.comes_back)(actor)),
            None => {
                fate.last_seen == ZoneState::WAS_RESET
                    || !self.respawn.is_over(self.now, fate.last_seen, true, self.factors)
            }
        }
    }
}

/// How many objects were asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    /// All of them.
    pub all: u32,
    /// Those that are dead.
    pub dead: u32,
}
