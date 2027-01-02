//! Walking straight ahead on a mesh.

use f4_forms::navmesh::EdgeKind;
use glam::{Vec2, Vec3};

use crate::{
    angle::{self, Arc, Side},
    doors::Doorkeeper,
    meshes::{EdgeAt, Location, Meshes},
    plane,
    walker::{Moves, Surface, Walker},
};

/// How far somebody steps into the next mesh, as part of the way to the middle of its triangle. An arc is also this
/// close to its circle.
const STEP_INSIDE: f32 = 0.01;
/// After this many triangles, a ray counts as lost.
const MOST_STEPS: usize = 1000;

/// An edge that a ray wants to cross.
#[derive(Clone, Copy, Debug)]
pub struct Crossing {
    /// The place on the edge, with the triangle before it.
    pub from: Location,
    /// The edge, as one of that triangle.
    pub from_edge: EdgeAt,
    /// The same edge from the other side.
    pub to: EdgeAt,
    /// How one gets to the other side, if that is not simply the next triangle.
    pub kind: Option<EdgeKind>,
}

/// Goes straight from a place on a mesh to a position. Gives the place there, or nothing if the way is not open.
pub(crate) fn cast(
    meshes: &Meshes,
    start: Location,
    goal: Vec3,
    can_cross: impl FnMut(&Crossing) -> bool,
) -> Option<Location> {
    reach(meshes, start, goal, can_cross).ok()
}

/// Goes straight from a place on a mesh to a position. Gives the place there, or as an error the one where the way ends.
///
/// Where an edge leads to another mesh that does not quite fit, the way goes on from the closest point over there.
pub(crate) fn reach(
    meshes: &Meshes,
    start: Location,
    goal: Vec3,
    mut can_cross: impl FnMut(&Crossing) -> bool,
) -> Result<Location, Location> {
    let (mut from, mut to) = (start.position, goal);
    let mut at = start.at;
    for step in 0.. {
        let Some((edge, position)) = exit(meshes.corners(at), from, to) else { break };
        let edge = EdgeAt { at, edge };
        let kind = meshes.edge_kind(edge);
        let before = Location { at, position };
        let Some(behind) = meshes.other_side(edge).filter(|_| step + 1 < MOST_STEPS) else { return Err(before) };
        let crossing = Crossing { from: before, from_edge: edge, to: behind, kind };
        if !can_cross(&crossing) {
            return Err(before);
        }
        at = crossing.to.at;
        if kind.is_some() {
            let [start, end] = meshes.ends(crossing.to);
            let part = plane::part_at_line([start, end], [from, to]).unwrap_or(0.5).clamp(0.0, 1.0);
            from = start + (end - start) * part;
            from += (meshes.center(at) - from) * STEP_INSIDE;
            let (edge, rest) = (end - start, to - from);
            // The goal is not beyond this edge, so this is where the way ends.
            let is_beyond = rest.y * edge.x - rest.x * edge.y > 0.0;
            if !is_beyond {
                to = from;
            }
        }
    }
    let height = plane::height_at(meshes.corners(at), to).unwrap_or(to.z);
    Ok(Location { at, position: to.with_z(height) })
}

/// The edge through which a ray leaves a triangle, and where. It leaves none that the goal is in.
pub(crate) fn exit(corners: [Vec3; 3], start: Vec3, goal: Vec3) -> Option<(usize, Vec3)> {
    if plane::height_over(corners, goal).is_some() {
        return None;
    }
    for edge in 0..3 {
        let [from, to, opposite] = [0, 1, 2].map(|next| corners[(edge + next) % 3]);
        let normal = Vec3::new(to.y - from.y, from.x - to.x, 0.0);
        let is_behind = |point: Vec3| normal.y * (point - from).y + normal.x * (point - from).x <= 0.0;
        if is_behind(opposite) != is_behind(goal)
            && let Some(position) = plane::crossing([start, goal], [from, to])
        {
            return Some((edge, position));
        }
    }
    // The ray misses the triangle by a little. Its closest corner has two edges, and the one on this side counts.
    let distances = corners.map(|corner| plane::distance_from_segment(corner, [start, goal]));
    let closest = (0..3).fold(0, |best, corner| if distances[corner] < distances[best] { corner } else { best });
    let (ray, to_corner) = (goal - start, corners[closest] - start);
    let is_right = to_corner.x * ray.y - to_corner.y * ray.x >= 0.0;
    Some((if is_right { (closest + 2) % 3 } else { closest }, corners[closest]))
}

/// What a walker can cross while it goes straight ahead.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ground<'a> {
    pub(crate) meshes: &'a Meshes,
    pub(crate) walker: &'a Walker,
    pub(crate) doorkeeper: Doorkeeper<'a>,
}

impl Ground<'_> {
    fn can_cross(&self, crossing: &Crossing) -> bool {
        let surface = self.meshes.surface(crossing.to.at);
        let is_ground = !surface.intersects(Surface::WATER | Surface::FLOATING_ONLY);
        crossing.kind != Some(EdgeKind::LedgeUp)
            && self.walker.moves.can_be_on(surface)
            && (self.walker.moves.contains(Moves::WALK) || !is_ground)
            && self.doorkeeper.toll(crossing.to.at).is_some()
    }

    /// Goes straight to a position, if that is possible.
    pub(crate) fn walk(&self, start: Location, goal: Vec3) -> Option<Location> {
        cast(self.meshes, start, goal, |crossing| self.can_cross(crossing))
    }

    /// The same, with what the way costs: its length, but [preferred](Surface::PREFERRED) parts count by this factor.
    pub(crate) fn walk_with_cost(&self, start: Location, goal: Vec3, preferred: f32) -> Option<(Location, f32)> {
        /// The stretch since the surface last changed, and the cost of those before it.
        struct Stretch {
            start: Vec3,
            is_preferred: bool,
            cost: f32,
        }
        // Ways that cost less than nothing would never end.
        let preferred = preferred.max(0.0);
        let is_preferred = |at| self.meshes.surface(at).contains(Surface::PREFERRED);
        let cost_to = |stretch: &Stretch, end: Vec3| {
            stretch.cost + if stretch.is_preferred { preferred } else { 1.0 } * (end - stretch.start).length()
        };
        let mut stretch = Stretch { start: start.position, is_preferred: is_preferred(start.at), cost: 0.0 };
        let end = cast(self.meshes, start, goal, |crossing| {
            let can_cross = self.can_cross(crossing);
            let is_preferred = is_preferred(crossing.to.at);
            if can_cross && is_preferred != stretch.is_preferred {
                let start = crossing.from.position;
                stretch = Stretch { start, is_preferred, cost: cost_to(&stretch, start) };
            }
            can_cross
        })?;
        Some((end, cost_to(&stretch, end.position)))
    }

    /// Whether there is room to both sides of a straight way, but for one that is skipped. Those who start or end there
    /// need less in front and behind.
    pub(crate) fn has_room_beside(
        &self,
        start: Location,
        goal: Vec3,
        [is_start, is_goal]: [bool; 2],
        skipped: Option<Side>,
    ) -> bool {
        /// The walker can be a little narrower than it is.
        const TIGHT: f32 = 0.95;
        let (walker, settings) = (self.walker, self.doorkeeper.settings);
        let way = goal - start.position;
        let (length, direction) = (way.length(), f4_core::maths::direction(way));
        let mut step = walker.radius * TIGHT;
        let reach = if walker.radius > length { length * TIGHT } else { step };
        let forward = direction * reach * 0.5;
        let left = plane::left_of(direction);
        let mut count = 1;
        // Without a width to look for, the original would never be done.
        if walker.is_large(settings) && settings.obstacle_width > 0.0 {
            let steps = (step / settings.obstacle_width).ceil();
            step /= steps;
            count = steps as u32;
        }
        let mut offset = 0.0;
        (0..count).all(|_| {
            offset += step;
            [(Side::Left, left), (Side::Right, -left)].into_iter().all(|(side, to_side)| {
                let beside = to_side * offset;
                let first = if is_start { beside + forward } else { beside };
                let last = if is_goal { beside - forward } else { beside };
                skipped == Some(side)
                    || self
                        .walk(start, first + start.position)
                        .and_then(|place| self.walk(place, last + goal))
                        .is_some()
            })
        })
    }

    /// Goes around a part of a circle.
    pub(crate) fn walk_arc(&self, start: Location, center: Vec3, radius: f32, arc: &Arc) -> Option<Location> {
        walk_arc(start, center, radius, arc, |start, goal| self.walk(start, goal))
    }
}

/// Goes around a part of a circle in short straight steps. `walk` does one of them.
pub(crate) fn walk_arc(
    start: Location,
    mut center: Vec3,
    radius: f32,
    arc: &Arc,
    walk: impl Fn(Location, Vec3) -> Option<Location>,
) -> Option<Location> {
    /// The angle of one step.
    const STEP: f32 = 15.0 * (std::f32::consts::PI / 180.0);
    /// How many of them are a full circle.
    const MOST: usize = 24;
    let step = Vec2::from_angle(match arc.turn {
        Side::Left => STEP,
        Side::Right => -STEP,
    });
    let (mut place, mut angle) = (start, angle::sum(arc.start, step));
    let mut count = 0;
    while arc.contains(angle) && count < MOST {
        let goal = center + angle::along(angle, radius);
        place = walk(place, goal)?;
        // Where a step leads to another mesh and ends somewhere else, the circle moves with it.
        let moved = goal - place.position;
        if moved.y * moved.y + moved.x * moved.x > STEP_INSIDE * STEP_INSIDE {
            center += moved;
        }
        angle = angle::sum(angle, step);
        count += 1;
    }
    if count == MOST { None } else { walk(place, center + angle::along(arc.end, radius)) }
}
