//! When cells become as they were at first.
//!
//! Some days after the player was there last, a cell is reset: what was taken is there again, containers are filled,
//! doors are locked, and people who died may be there again. For cells that belong to an area with enemies, it is the
//! area that counts.

use std::collections::HashMap;

use f4_core::settings::settings;
use f4_forms::{
    FormId, FormType, Forms, Link,
    activator::{Flora, Terminal},
    furnishing::{Container, Door},
    landscape::Tree,
    person::{Person, PersonStats},
    world_location::WorldLocation,
    zone::EncounterZone,
};

use f4_save::{ObjectChanges, ReferenceChanges};

use super::{contents::PlacedThing, grid::Place};
use crate::{Reference, ReferenceKey, References, lock::Lock, placing::can_be_locked};

settings! {
    /// After how many hours cells are reset.
    pub struct ResetHours {
        /// Hours since the player was there last.
        after_visit: i32 = Game("iHoursToRespawnCell", 72),
        /// The same for a location where all enemies are dead.
        after_clearing: i32 = Game("iHoursToRespawnCellCleared", 144),
    }
}

/// When the player was somewhere, in hours of the game since its beginning.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ZoneTimes {
    /// When they came last.
    pub entered: u32,
    /// When they left last. [`AT_ONCE`] if a script wants a reset.
    pub left: u32,
    /// When it was reset last.
    pub reset: u32,
}

/// Instead of the time when the player left: reset it as soon as they come.
pub const AT_ONCE: u32 = u32::MAX;

/// What has to be known about the time to decide about a reset.
#[derive(Clone, Copy)]
pub struct Clock<'a> {
    /// Full hours of the game since its beginning.
    pub hours: u32,
    /// Whether all enemies of a location are dead.
    pub is_cleared: &'a dyn Fn(Link<WorldLocation>) -> bool,
    /// How much longer all of this takes, and how much for locations where all enemies are dead. These are the globals
    /// that the default objects `HoursToRespawnCellMult_DO` and `HoursToRespawnCellClearedMult_DO` name, if there are
    /// any.
    pub factors: Option<[f32; 2]>,
}

impl ResetHours {
    /// Whether a place is reset that the player left at some time. What they never left counts as reset.
    pub fn is_over(&self, now: u32, left: u32, is_cleared: bool, factors: Option<[f32; 2]>) -> bool {
        const NEVER: u32 = 0;
        if left == NEVER || left == AT_ONCE {
            return true;
        }
        // A negative number means a very long time, as in the original.
        let hours = if is_cleared { self.after_clearing } else { self.after_visit } as u32;
        let hours = factors.map_or(hours, |[visit, clearing]| {
            let hours = hours as f32 * if is_cleared { clearing } else { visit };
            // A processor gives this for what is too large. The original only uses the lower half.
            if hours.abs() < i64::MAX as f32 { hours as i64 as u32 } else { 0 }
        });
        now > left && now - left > hours
    }
}

/// The areas with enemies where the player was.
#[derive(Clone, Debug, Default)]
pub struct Zones {
    times: HashMap<FormId, ZoneTimes>,
    /// The areas of locations, by the numbers of these.
    of_locations: HashMap<FormId, Link<EncounterZone>>,
    /// The one where the player is.
    here: Option<Link<EncounterZone>>,
}

impl Zones {
    /// The areas of these forms, where the player never was.
    pub(super) fn new(forms: &Forms) -> Self {
        let of_locations = forms.encounter_zones.iter().filter(|zone| !zone.is_deleted());
        let of_locations = of_locations.filter_map(|zone| Some((zone.data.location?.id, Link::new(zone.id))));
        Self { of_locations: of_locations.collect(), ..Self::default() }
    }

    /// The area with enemies and the location that a cell belongs to.
    pub(super) fn around(
        &self,
        place: Place,
        forms: &Forms,
    ) -> (Option<Link<EncounterZone>>, Option<Link<WorldLocation>>) {
        let (cell, world) = match place {
            Place::Room(room) => (Some(room), None),
            Place::Square(world, at) => {
                let world = forms.get(world);
                (world.and_then(|world| world.data.cells.get(&at).copied()), world)
            }
        };
        let cell = cell.and_then(|cell| forms.get(cell));
        let [of_cell, of_world] =
            [cell.and_then(|cell| cell.data.location), world.and_then(|world| world.data.location)];
        let zone = cell
            .and_then(|cell| cell.data.encounter_zone)
            .or_else(|| self.of_location(of_cell?, forms))
            .or_else(|| world?.data.encounter_zone)
            .or_else(|| self.of_location(of_world?, forms));
        let of_zone = zone.and_then(|zone| forms.get(zone)?.data.location).map(|location| Link::new(location.id));
        (zone, of_zone.or(of_cell).or(of_world))
    }

    /// The area of a location or of a greater one around it.
    fn of_location(&self, mut location: Link<WorldLocation>, forms: &Forms) -> Option<Link<EncounterZone>> {
        /// No location is in so many others. Broken plugins can have circles.
        const MOST: usize = 32;
        for _ in 0..MOST {
            if let Some(zone) = self.of_locations.get(&location.id) {
                return Some(*zone);
            }
            location = forms.get(location)?.data.parent?;
        }
        None
    }

    /// When the player was in an area, if they ever were.
    pub fn times(&self, zone: Link<EncounterZone>) -> Option<&ZoneTimes> {
        self.times.get(&zone.id)
    }

    /// The area where the player is.
    pub fn here(&self) -> Option<Link<EncounterZone>> {
        self.here
    }

    /// When the player was in each area where they ever were, in no order that means something.
    pub(crate) fn all_times(&self) -> impl Iterator<Item = (Link<EncounterZone>, &ZoneTimes)> {
        self.times.iter().map(|(&zone, times)| (Link::new(zone), times))
    }

    /// Notes when the player was in an area, as a save has it.
    pub(crate) fn set_times(&mut self, zone: Link<EncounterZone>, times: ZoneTimes) {
        self.times.insert(zone.id, times);
    }

    /// Lets an area be reset as soon as the player comes back.
    pub fn reset_at_once(&mut self, zone: Link<EncounterZone>) {
        self.times.entry(zone.id).or_default().left = AT_ONCE;
    }

    /// Notes where the player is now.
    pub fn enter(&mut self, zone: Option<Link<EncounterZone>>, hours: &ResetHours, forms: &Forms, clock: Clock<'_>) {
        if self.here == zone {
            return;
        }
        if let Some(old) = self.here.and_then(|old| self.times.get_mut(&old.id)) {
            old.left = clock.hours;
        }
        self.here = zone;
        if let Some(zone) = zone {
            self.note_entered(zone, hours, forms, clock);
        }
    }

    /// Notes that something of an area is there again.
    pub(super) fn note_entered(
        &mut self,
        zone: Link<EncounterZone>,
        hours: &ResetHours,
        forms: &Forms,
        clock: Clock<'_>,
    ) {
        let times = self.times.entry(zone.id).or_default();
        times.entered = clock.hours;
        if hours.is_over(clock.hours, times.left, is_cleared(zone, forms, clock), clock.factors) {
            times.reset = clock.hours;
        }
    }

    /// Whether the time of an area is over.
    pub fn is_over(&self, zone: Link<EncounterZone>, hours: &ResetHours, forms: &Forms, clock: Clock<'_>) -> bool {
        const NEVER_RESETS: u8 = 1;
        /// The area that the game itself makes, for places that belong to none.
        const NO_ZONE: FormId = FormId(0x1e);
        if zone.id == NO_ZONE {
            return true;
        }
        if forms.get(zone).is_some_and(|zone| zone.data.flags & NEVER_RESETS != 0) {
            return false;
        }
        let Some(times) = self.times(zone) else { return true };
        hours.is_over(clock.hours, times.left, is_cleared(zone, forms, clock), clock.factors)
    }
}

fn is_cleared(zone: Link<EncounterZone>, forms: &Forms, clock: Clock<'_>) -> bool {
    let location = forms.get(zone).and_then(|zone| zone.data.location);
    location.is_some_and(|location| (clock.is_cleared)(Link::new(location.id)))
}

/// What is reset in a cell that the player comes back to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reset {
    /// Everything that is as at first. Scripts are told.
    pub references: Vec<ReferenceKey>,
    /// Those of them that have to be filled again.
    pub containers: Vec<ReferenceKey>,
    /// People and creatures. Who of them comes back to life, or is taken away, depends on when they died.
    pub people: Vec<ReferenceKey>,
}

/// Which references of a cell are reset.
pub(super) struct Rule<'a> {
    zones: &'a Zones,
    hours: &'a ResetHours,
    forms: &'a Forms,
    clock: Clock<'a>,
    zone: Option<Link<EncounterZone>>,
    is_reset: bool,
    /// A script wants it. Then what the game made goes away.
    pub(super) is_at_once: bool,
}

impl<'a> Rule<'a> {
    /// The rule for a cell in this area that the player left at some time.
    pub(super) fn new(
        zones: &'a Zones,
        hours: &'a ResetHours,
        forms: &'a Forms,
        clock: Clock<'a>,
        (zone, location): (Option<Link<EncounterZone>>, Option<Link<WorldLocation>>),
        left: u32,
    ) -> Self {
        let times = zone.and_then(|zone| zones.times(zone));
        let is_at_once = left == AT_ONCE || times.is_some_and(|times| times.left == AT_ONCE);
        let is_reset = is_at_once
            || match zone {
                // The area was reset since then.
                Some(zone) => zones.is_over(zone, hours, forms, clock) && times.is_some_and(|times| left < times.reset),
                None => hours.is_over(clock.hours, left, location.is_some_and(clock.is_cleared), clock.factors),
            };
        Self { zones, hours, forms, clock, zone, is_reset, is_at_once }
    }

    /// Whether a reference is reset, which may say itself to which area it belongs.
    pub(super) fn applies(&self, reference: &Reference, own_zone: Option<Link<EncounterZone>>) -> bool {
        let is_reset = match own_zone {
            Some(own) if Some(own) != self.zone => self.zones.is_over(own, self.hours, self.forms, self.clock),
            _ => self.is_reset,
        };
        is_reset && respawns(reference, self.forms)
    }
}

/// Whether a reference is ever reset.
pub fn respawns(reference: &Reference, forms: &Forms) -> bool {
    /// The flag of a record of something that is never reset.
    const NEVER_RESPAWNS: u32 = 1 << 30;
    if is_created(reference.id()) {
        return false;
    }
    match Kind::of(reference, forms) {
        Kind::Container => reference
            .base
            .and_then(|base| forms.containers.get(base.id))
            .is_some_and(|container| container.data.flags & Container::RESPAWNS != 0),
        Kind::Person => reference
            .base
            .and_then(|base| forms.people.get(base.id))
            .is_some_and(|person| person.data.stats.flags & PersonStats::RESPAWNS != 0),
        Kind::Door | Kind::OpenDoor | Kind::Terminal | Kind::Plant | Kind::Other => {
            reference.flags & NEVER_RESPAWNS == 0
        }
    }
}

/// What a reset does to a reference depends on this.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Container,
    Door,
    /// A door that opens by itself, which has no lock.
    OpenDoor,
    Terminal,
    /// Something that one can harvest.
    Plant,
    Person,
    Other,
}

impl Kind {
    pub(crate) fn of(reference: &Reference, forms: &Forms) -> Self {
        match reference.base.and_then(|base| forms.type_of(base.id)) {
            Some(Container::TAG) => Self::Container,
            Some(Door::TAG) => {
                let door = reference.base.and_then(|base| forms.doors.get(base.id));
                if door.is_none_or(can_be_locked) { Self::Door } else { Self::OpenDoor }
            }
            Some(Terminal::TAG) => Self::Terminal,
            Some(Flora::TAG | Tree::TAG) => Self::Plant,
            Some(Person::TAG) => Self::Person,
            _ => Self::Other,
        }
    }
}

/// Whether the game made something, and no plugin.
pub(crate) fn is_created(id: FormId) -> bool {
    id.0 >> 24 == 0xff
}

/// Resets something that stays where it is: containers, doors and terminals get the lock of their record again, and
/// plants can be harvested. A door that leads somewhere keeps its lock, which the other side has as well.
pub(super) fn reset_fixed(
    kind: Kind,
    leads_somewhere: bool,
    record: Option<&PlacedThing>,
    reference: &mut Reference,
    lock: &mut Option<Lock>,
) {
    let changes = match kind {
        Kind::Container | Kind::Terminal => ObjectChanges::LOCK | ObjectChanges::OPEN,
        Kind::Door if leads_somewhere => ObjectChanges::OPEN,
        Kind::OpenDoor => ObjectChanges::OPEN,
        Kind::Door => ObjectChanges::LOCK | ObjectChanges::OPEN,
        Kind::Plant => ObjectChanges::EMPTY | ObjectChanges::OPEN,
        Kind::Person | Kind::Other => return,
    };
    if changes.contains(ObjectChanges::LOCK) {
        *lock = record.and_then(PlacedThing::lock).map(Lock::from);
    }
    reference.changes.remove(ReferenceChanges::from_bits_retain(changes.bits()));
}

/// Does the same to something that is in the world.
pub(crate) fn reset_in_world(key: ReferenceKey, kind: Kind, record: Option<&PlacedThing>, references: &mut References) {
    let leads_somewhere = references.extra.doors.contains_key(key);
    let mut lock = references.extra.locks.remove(key);
    if let Some(reference) = references.get_mut(key) {
        reset_fixed(kind, leads_somewhere, record, reference, &mut lock);
    }
    if let Some(lock) = lock {
        references.extra.locks.insert(key, lock);
    }
}
