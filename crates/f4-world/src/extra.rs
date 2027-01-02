//! What only some references have.
//!
//! The original keeps this in a list for each reference, cell and item, with 214 kinds of entries. Here each kind that
//! belongs to the world has a field or a table of its own. What only one part of the game uses, such as what an
//! actor is doing, is in that part, in a table with the same keys.

use f4_forms::{
    Any, FormId, Link,
    instance::Assembly,
    keyword::LocationRefType,
    placed::{PowerLink, Radio},
    world_location::WorldLocation,
    zone::EncounterZone,
};
use slotmap::{Key, SecondaryMap};

use crate::{
    ActorKey, ReferenceKey, actor::Actor, door::Door, enabling::Enabling, item::Item, links::Links, lock::Lock,
    ownership::Ownership,
};

/// What only some references have, by kind. Most references are in none of the tables.
#[derive(Clone, Debug, Default)]
pub struct Extra {
    /// Whose things are.
    pub ownerships: SecondaryMap<ReferenceKey, Ownership>,
    /// The locks of doors and containers.
    pub locks: SecondaryMap<ReferenceKey, Lock>,
    /// Where doors lead to.
    pub doors: SecondaryMap<ReferenceKey, Door>,
    /// Items that differ from others of their base.
    pub items: SecondaryMap<ReferenceKey, Item>,
    /// What things with parts are made of.
    pub assemblies: SecondaryMap<ReferenceKey, Assembly>,
    /// How good loose parts are.
    pub part_ranks: SecondaryMap<ReferenceKey, u32>,
    /// What things are for in the location that they are in.
    pub roles: SecondaryMap<ReferenceKey, Role>,
    /// What the map shows.
    pub map_markers: SecondaryMap<ReferenceKey, MapMarker>,
    /// What things are fixed to.
    pub attached_to: SecondaryMap<ReferenceKey, Link<Any>>,
    /// How far things reach that do not reach as far as their base says, such as light.
    pub radii: SecondaryMap<ReferenceKey, f32>,
    /// What things in a settlement share power with.
    pub power_links: SecondaryMap<ReferenceKey, Vec<PowerLink>>,
    /// What things send as radio stations.
    pub stations: SecondaryMap<ReferenceKey, Radio>,
    /// From which container items come that the game put into the world.
    pub spawn_containers: SecondaryMap<ReferenceKey, Link<Any>>,
    /// What says how it sounds where markers for sounds are.
    pub acoustic_parents: SecondaryMap<ReferenceKey, Link<Any>>,
    /// Actors that differ from others with their base.
    pub actors: SecondaryMap<ActorKey, Actor>,
    /// Which references are linked to which.
    pub links: Links,
    /// Which references are only there with which.
    pub enabling: Enabling,
}

/// What a reference is for in its location.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Role {
    /// The location that it belongs to, wherever it is.
    pub location: Option<Link<WorldLocation>>,
    /// The area with enemies that it belongs to, wherever it is.
    pub encounter_zone: Option<Link<EncounterZone>>,
    /// What it is, such as the boss.
    pub kinds: Vec<Link<LocationRefType>>,
}

/// What the map shows of a marker. Its name and its picture are in its record.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MapMarker {
    /// Bits such as [`IS_VISIBLE`](Self::IS_VISIBLE). What the others mean is not known.
    pub flags: u8,
}

impl MapMarker {
    /// The map shows it.
    pub const IS_VISIBLE: u8 = 1;
    /// One can travel there. Only one that the map shows can have this.
    pub const CAN_TRAVEL: u8 = 1 << 1;
    /// The map only shows it if the player asks for all.
    pub const IS_HIDDEN: u8 = 1 << 2;

    /// What a record says.
    pub(crate) fn from_record(flags: u8) -> Self {
        Self { flags: if flags & Self::IS_VISIBLE == 0 { flags & !Self::CAN_TRAVEL } else { flags } }
    }
}

impl Extra {
    /// Forgets everything about a reference.
    pub(crate) fn remove(&mut self, key: ReferenceKey, id: FormId) {
        // All of them, so that a new one cannot be forgotten.
        let Self {
            ownerships,
            locks,
            doors,
            items,
            assemblies,
            part_ranks,
            roles,
            map_markers,
            attached_to,
            radii,
            power_links,
            stations,
            spawn_containers,
            acoustic_parents,
            actors,
            links,
            enabling,
        } = self;
        ownerships.remove(key);
        locks.remove(key);
        doors.remove(key);
        items.remove(key);
        assemblies.remove(key);
        part_ranks.remove(key);
        roles.remove(key);
        map_markers.remove(key);
        attached_to.remove(key);
        radii.remove(key);
        power_links.remove(key);
        stations.remove(key);
        spawn_containers.remove(key);
        acoustic_parents.remove(key);
        actors.remove(key.data().into());
        links.remove(key, id);
        enabling.remove(key, id);
    }
}
