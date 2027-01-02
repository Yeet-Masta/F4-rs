//! Which door the player would go through.
//!
//! This is a stand-in until a ray finds what the player aims at. It knows only doors that lead somewhere, and no lock
//! stops anybody.

use f4_world::{
    ReferenceKey, References,
    cells::{Cells, Place},
};
use glam::Vec3;

use crate::viewpoint::Viewpoint;

/// The nearest door in front of the player that leads somewhere, if one is near enough.
pub fn in_reach(viewpoint: &Viewpoint, references: &References, cells: &Cells) -> Option<ReferenceKey> {
    /// The ray of the original is 180 long and ends at the door itself. The place of a door is at its foot, and can be on
    /// either side of it.
    const REACH: f32 = 250.0;
    /// The cosine of the widest angle to the side that still counts as in front.
    const IN_FRONT: f32 = 0.5;
    let [ahead, _] = viewpoint.ways();
    let ahead = ahead.truncate().normalize_or_zero();
    let foot = viewpoint.place - Vec3::Z * Viewpoint::HEIGHT;
    let distances = references.extra.doors.keys().filter_map(|key| {
        let door = references.get(key).filter(|door| !door.is_disabled())?;
        let way = door.position - foot;
        let (distance, side) = (way.length(), way.truncate());
        let is_in_front = ahead.dot(side) >= IN_FRONT * side.length();
        (distance <= REACH && is_in_front && is_here(key, cells)).then_some((distance, key))
    });
    distances.min_by(|(one, _), (other, _)| one.total_cmp(other)).map(|(_, key)| key)
}

/// Whether something is in the room or the world where the player is.
fn is_here(key: ReferenceKey, cells: &Cells) -> bool {
    let here = cells.nearby();
    match (cells.place(key), here.room()) {
        (Some(Place::Room(room)), Some(here)) => room == here,
        (Some(Place::Square(world, _)), None) => here.world() == Some(world),
        (None | Some(Place::Room(_) | Place::Square(..)), _) => false,
    }
}
