//! What is remembered about references whose cell is not loaded.

use std::sync::Arc;

use f4_formats::plugin::Record;
use f4_forms::{
    Any, Link,
    instance::Assembly,
    placed::{LinkedObject, PowerLink, Radio},
    zone::EncounterZone,
};
use f4_save::ReferenceChanges;
use slotmap::{Key, SecondaryMap};

use super::{
    contents::PlacedThing,
    grid::Place,
    reset::{Kind, reset_fixed},
};
use crate::{
    Reference, ReferenceKey, References,
    actor::Actor,
    door::Door,
    enabling::EnableParent,
    extra::{Extra, MapMarker, Role},
    item::Item,
    lock::Lock,
    ownership::Ownership,
    references::NumberTaken,
};

/// A reference that is different than its record says, or has none.
#[derive(Clone, Debug)]
pub struct Kept {
    /// What it was when it left the world.
    pub reference: Reference,
    /// The cell that it comes back with.
    pub place: Place,
    /// Its record, with the cell that it is from.
    pub origin: Option<Origin>,
    extra: KeptExtra,
}

/// The record of a reference.
#[derive(Clone, Debug)]
pub struct Origin {
    /// The record.
    pub thing: Arc<PlacedThing>,
    /// The cell that has it in the plugins.
    pub place: Place,
}

/// What [`Extra`] had about it.
#[derive(Clone, Debug)]
struct KeptExtra {
    ownership: Option<Ownership>,
    lock: Option<Lock>,
    door: Option<Door>,
    item: Option<Item>,
    assembly: Option<Assembly>,
    part_rank: Option<u32>,
    role: Option<Role>,
    map_marker: Option<MapMarker>,
    attached_to: Option<Link<Any>>,
    radius: Option<f32>,
    power_links: Option<Vec<PowerLink>>,
    station: Option<Radio>,
    spawn_container: Option<Link<Any>>,
    acoustic_parent: Option<Link<Any>>,
    actor: Option<Actor>,
    linked: Vec<LinkedObject>,
    enable_parent: Option<EnableParent>,
}

impl KeptExtra {
    fn take(extra: &mut Extra, key: ReferenceKey) -> Self {
        // All of them, so that a new one cannot be forgotten.
        let Extra {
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
        } = extra;
        Self {
            ownership: ownerships.remove(key),
            lock: locks.remove(key),
            door: doors.remove(key),
            item: items.remove(key),
            assembly: assemblies.remove(key),
            part_rank: part_ranks.remove(key),
            role: roles.remove(key),
            map_marker: map_markers.remove(key),
            attached_to: attached_to.remove(key),
            radius: radii.remove(key),
            power_links: power_links.remove(key),
            station: stations.remove(key),
            spawn_container: spawn_containers.remove(key),
            acoustic_parent: acoustic_parents.remove(key),
            actor: actors.remove(key.data().into()),
            linked: links.of(key).to_vec(),
            enable_parent: enabling.parent(key),
        }
    }

    fn put_back(self, references: &mut References, key: ReferenceKey) {
        let Self {
            ownership,
            lock,
            door,
            item,
            assembly,
            part_rank,
            role,
            map_marker,
            attached_to,
            radius,
            power_links,
            station,
            spawn_container,
            acoustic_parent,
            actor,
            linked,
            enable_parent,
        } = self;
        let actor_key = references.actor(key);
        let id = references.get(key).map(Reference::id);
        let extra = &mut references.extra;
        put(&mut extra.ownerships, key, ownership);
        put(&mut extra.locks, key, lock);
        put(&mut extra.doors, key, door);
        put(&mut extra.items, key, item);
        put(&mut extra.assemblies, key, assembly);
        put(&mut extra.part_ranks, key, part_rank);
        put(&mut extra.roles, key, role);
        put(&mut extra.map_markers, key, map_marker);
        put(&mut extra.attached_to, key, attached_to);
        put(&mut extra.radii, key, radius);
        put(&mut extra.power_links, key, power_links);
        put(&mut extra.stations, key, station);
        put(&mut extra.spawn_containers, key, spawn_container);
        put(&mut extra.acoustic_parents, key, acoustic_parent);
        if let Some(key) = actor_key {
            put(&mut extra.actors, key, actor);
        }
        if let Some(id) = id {
            extra.links.add_all(key, id, &linked);
        }
        references.follow_enable_parent(key, enable_parent);
    }
}

fn put<K: Key, T>(table: &mut SecondaryMap<K, T>, key: K, value: Option<T>) {
    if let Some(value) = value {
        table.insert(key, value);
    }
}

impl Kept {
    /// Takes a reference out of the world and remembers all about it.
    pub(super) fn take(
        references: &mut References,
        key: ReferenceKey,
        place: Place,
        origin: Option<Origin>,
    ) -> Option<Self> {
        references.get(key)?;
        let extra = KeptExtra::take(&mut references.extra, key);
        Some(Self { reference: references.remove(key)?, place, origin, extra })
    }

    /// Puts it into the world again.
    pub(crate) fn put_back(self, references: &mut References) -> Result<(ReferenceKey, Option<Origin>), NumberTaken> {
        let Self { reference, origin, extra, place: _ } = self;
        let (is_disabled, changes) = (reference.is_disabled(), reference.changes);
        let key = references.add(reference)?;
        extra.put_back(references, key);
        if let Some(reference) = references.get_mut(key) {
            // What it is only there with decides, unless it was brought here or taken away itself.
            if changes.contains(ReferenceChanges::FORM_FLAGS) {
                reference.set_disabled(is_disabled);
            }
            reference.changes = changes;
        }
        references.update_enabled_with(key);
        Ok((key, origin))
    }

    /// Whether somebody took it away. Then it does not come back with its cell.
    pub fn is_deleted(&self) -> bool {
        self.reference.flags & Record::DELETED != 0
    }

    /// The area with enemies that it says itself that it belongs to.
    pub(super) fn own_zone(&self) -> Option<Link<EncounterZone>> {
        self.extra.role.as_ref()?.encounter_zone
    }

    /// Resets something that stays where it is, such as a container.
    pub(super) fn reset(&mut self, kind: Kind) {
        let leads_somewhere = self.extra.door.is_some();
        let record = self.origin.as_ref().map(|origin| &*origin.thing);
        reset_fixed(kind, leads_somewhere, record, &mut self.reference, &mut self.extra.lock);
    }
}
