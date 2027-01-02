//! The doors of the local map.

use f4_forms::{Form, FormId, Link, furnishing::Door};
use f4_world::{ReferenceKey, places::regions, world::Worldspace};

use super::{Guide, Known, way::Stand};

/// The marker for prisons of older games is made like a door, but nobody can use it.
const PRISON_MARKER: FormId = FormId(4);
/// The flag of something that is not there any more.
const DELETED: u32 = 1 << 5;

/// The doors around the player that lead somewhere else, for each cell from its last thing to its first.
pub fn around(guide: &impl Guide) -> Vec<ReferenceKey> {
    let known = guide.known();
    let things = guide.contents_around().into_iter().flat_map(|cell| cell.iter().rev().copied());
    things.filter(|&key| known.leads_somewhere(key)).collect()
}

/// The game setting `sDefaultCellName`, for places without a name.
const WILDERNESS: &str = "Wilderness";

/// What a door says about where it leads to: its own text, or the name of the place behind it.
pub fn name(door: ReferenceKey, guide: &impl Guide) -> &str {
    let known = guide.known();
    let message = guide.record(door).and_then(|record| known.forms.get(record.teleport_name?));
    let own = message.and_then(|message| message.data.title.as_deref()).filter(|name| !name.is_empty());
    own.unwrap_or_else(|| known.references.other_door(door).map_or("", |other| known.place_name(other)))
}

/// Whether a marker stands at a door.
pub(super) fn is_door(stand: Stand, guide: &impl Guide) -> bool {
    matches!(stand, Stand::At(key) if guide.known().door(key).is_some())
}

impl<'a> Known<'a> {
    /// What kind of door something is, if it is one.
    fn door(&self, key: ReferenceKey) -> Option<&'a Form<Door>> {
        let base = self.references.get(key)?.base?;
        self.forms.get(Link::new(base.id))
    }

    fn leads_somewhere(&self, key: ReferenceKey) -> bool {
        let Some(thing) = self.references.get(key) else { return false };
        let Some(door) = self.door(key).filter(|door| door.id != PRISON_MARKER) else { return false };
        let is_there = !thing.is_disabled() && thing.flags & DELETED == 0;
        is_there && (self.references.extra.doors.contains_key(key) || !door.data.destinations.is_empty())
    }

    /// The name that players see for the place where something is.
    fn place_name(&self, key: ReferenceKey) -> &'a str {
        let Some(thing) = self.references.get(key) else { return "" };
        let Some(cell) = thing.cell.and_then(|cell| self.forms.get(cell)) else { return "" };
        if cell.data.is_room() {
            return cell.data.title.as_deref().unwrap_or_default();
        }
        let Some(world) = cell.data.world else { return "" };
        let point = thing.position.truncate();
        let square = Worldspace::new(world, self.forms).and_then(|world| world.cell_at(point));
        let name = regions::map_name(world, square, point, self.forms);
        if name.is_empty() { WILDERNESS } else { name }
    }
}
