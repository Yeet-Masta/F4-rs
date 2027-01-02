//! Doors that somebody has to open on their way.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

use f4_forms::{Any, Link};
use glam::Vec3;

use crate::{
    Action, Footing, MeshKey, Meshes, Passage, PathPoint,
    walk::angles::{between, direction},
};

/// What a door does at the moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DoorState {
    /// It is open.
    Open,
    /// It begins to be open.
    Opening,
    /// It is closed.
    Closed,
    /// It begins to be closed.
    Closing,
}

/// Answers what somebody asks about doors close to them.
pub trait Doors {
    /// The closed door on the mesh below a point that is closest to it, if it is closer than this, and where on the mesh it
    /// stands. [`closest_closed`] finds it.
    fn closest_closed(&self, footing: Footing, point: Vec3, within: f32) -> Option<(Link<Any>, Vec3)>;

    /// What a door does now.
    fn state(&self, door: Link<Any>) -> DoorState;

    /// How a door stands in the world, if it is there.
    fn angles(&self, door: Link<Any>) -> Option<Vec3>;

    /// The other side of a door that leads to another place.
    fn other_side(&self, door: Link<Any>) -> Option<Link<Any>>;

    /// Whether the one who asks can open a door.
    fn passage(&self, door: Link<Any>) -> Passage;

    /// How high the mesh is at a position, if there is one that is close to that.
    fn ground(&self, position: Vec3) -> Option<f32>;
}

/// The closed door on a mesh whose place is closest to a point and closer than this, and that place: the middle of the
/// triangle on which the door stands.
///
/// # Panics
///
/// If the mesh is no longer loaded.
pub fn closest_closed(meshes: &Meshes, mesh: MeshKey, point: Vec3, within: f32) -> Option<(Link<Any>, Vec3)> {
    /// How far below the middle of the triangle somebody can be.
    const BELOW: f32 = 64.0;
    let count = meshes.mesh(mesh).triangles.len();
    let triangles = (0..count).filter_map(|triangle| meshes.triangle_at(mesh, u16::try_from(triangle).ok()?));
    let mut best = None;
    let mut least = within * within;
    for at in triangles {
        let Some(&door) = meshes.doors_on(at).first() else { continue };
        let place = meshes.center(at);
        let way = point - place;
        let distance = way.truncate().length_squared();
        if distance < least && way.z < meshes.triangle(at).height && way.z > -BELOW {
            (best, least) = (Some((door, place)), distance);
        }
    }
    best
}

/// Whether the way from one point to another leads through a door, and not along the wall beside it.
pub(super) fn leads_through(doors: &dyn Doors, door: Link<Any>, [from, to]: [Vec3; 2]) -> bool {
    doors.angles(door).is_some_and(|angles| {
        let angle = between(unit(to - from), unit(direction(angles)));
        (angle - FRAC_PI_2).abs() > FRAC_PI_4
    })
}

/// The unit vector, or 0 for what has no length or an infinite one.
pub(super) fn unit(vector: Vec3) -> Vec3 {
    let length = vector.length();
    if length == 0.0 || length == f32::INFINITY { Vec3::ZERO } else { vector / length }
}

/// The points of a path that are still ahead, each with its distance along the path.
pub type Ahead<'a> = [(&'a PathPoint, f32)];

/// The first closed door on the way within a distance.
pub(super) fn first_closed(doors: &dyn Doors, ahead: &Ahead<'_>, within: f32) -> Option<Link<Any>> {
    let mut found: Option<Link<Any>> = None;
    let mut before: Option<Vec3> = None;
    for &(point, distance) in ahead {
        let here = point.position;
        let is_through = |door: Link<Any>| before.is_some_and(|before| leads_through(doors, door, [before, here]));
        // A door that is beside the last point counts only if the way to this one leads through it.
        found = found.filter(|&door| is_through(door));
        if found.is_some() || distance > within || matches!(point.action, Some(Action::Door(_))) {
            break;
        }
        if point.footing == Footing::Unknown {
            continue;
        }
        if let Some((door, place)) = doors.closest_closed(point.footing, here, within) {
            let is_passed = before.is_some_and(|before| (place - before).dot(place - here) < 0.0);
            if is_passed && is_through(door) {
                return Some(door);
            }
            found = (!is_passed).then_some(door);
        }
        before = Some(here);
    }
    found
}

/// Whether the next door to another place on the way is this one.
pub(super) fn goes_through(ahead: &Ahead<'_>, door: Link<Any>) -> bool {
    let next = ahead.iter().find_map(|(point, _)| match point.action {
        Some(Action::Door(door)) => Some(door),
        Some(Action::Jump) | None => None,
    });
    next == Some(door)
}

/// Where somebody lands who is in the air after a distance: the point behind a jump.
pub(super) fn landing<'a>(ahead: &Ahead<'a>, distance: f32) -> Option<&'a PathPoint> {
    let mut is_jump = false;
    for &(point, there) in ahead {
        if there > distance {
            return is_jump.then_some(point);
        }
        // Who lands does not jump from there, as the original sees it.
        is_jump = !is_jump && point.action == Some(Action::Jump);
    }
    None
}
