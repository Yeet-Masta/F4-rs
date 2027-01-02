//! The ground around a fighter: whether there is room for them, where there would be, and how far a straight line goes.

use f4_core::{
    maths::{self, Sphere},
    settings::settings,
};
use f4_forms::navmesh::EdgeKind;
use f4_navigation::{Crossing, EdgeAt, Location, Meshes, Moves, Reach, Surface, TriangleAt};
use glam::Vec3;

use super::directions::along_heading;
use crate::{combat::shapes::Segment, detection::cones};

/// What a fighter asks about the ground.
pub trait Floor {
    /// The meshes that are loaded.
    fn meshes(&self) -> &Meshes;
    /// The triangle within reach that somebody stands on who is at a position.
    fn triangle_at(&self, position: Vec3, reach: &Reach) -> Option<TriangleAt>;
    /// How high the water is at a place.
    fn water_height(&self, place: Vec3) -> f32;
}

/// The other side of an edge, if an actor can simply walk over it: it is no ledge, and they can be on the triangle there.
///
/// # Panics
///
/// If a mesh is no longer loaded.
pub fn behind_edge(meshes: &Meshes, edge: EdgeAt, moves: Moves) -> Option<EdgeAt> {
    if is_ledge(meshes.edge_kind(edge)) {
        return None;
    }
    meshes.other_side(edge).filter(|behind| moves.can_be_on(meshes.surface(behind.triangle())))
}

fn is_ledge(kind: Option<EdgeKind>) -> bool {
    matches!(kind, Some(EdgeKind::LedgeUp | EdgeKind::LedgeDown))
}

/// How one gets over the edges on a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// By walking only.
    Walk,
    /// By walking, or by jumping down.
    WalkOrDrop,
}

impl Line {
    /// Whether the line goes over an edge.
    pub(super) fn allows(self, crossing: &Crossing) -> bool {
        match self {
            Self::Walk => !is_ledge(crossing.kind),
            Self::WalkOrDrop => crossing.kind != Some(EdgeKind::LedgeUp),
        }
    }

    /// Goes straight from a place on a mesh to a goal. Gives the place there, or as an error where the line ends.
    ///
    /// On water, the place is as high as the goal, but not above the water nor below the ground.
    ///
    /// # Errors
    ///
    /// If something is in the way.
    ///
    /// # Panics
    ///
    /// If a mesh is no longer loaded.
    pub fn go(self, floor: &impl Floor, start: Location, goal: Vec3) -> Result<Location, Location> {
        go(floor, start, goal, |crossing| self.allows(crossing))
    }
}

/// Goes straight to a goal over all edges that somebody can cross.
pub(super) fn go(
    floor: &impl Floor,
    start: Location,
    goal: Vec3,
    can_cross: impl FnMut(&Crossing) -> bool,
) -> Result<Location, Location> {
    let meshes = floor.meshes();
    let found = meshes.go_straight(start, goal, can_cross);
    let put_right = |Location { at, position }: Location, is_at_goal: bool| {
        let height = if meshes.surface(at).contains(Surface::WATER) {
            position.z.max(goal.z.min(floor.water_height(position)))
        } else if is_at_goal {
            position.z
        } else {
            meshes.height_at(at, position).unwrap_or(position.z)
        };
        Location { at, position: position.with_z(height) }
    };
    found.map(|there| put_right(there, true)).map_err(|end| put_right(end, false))
}

/// How near the ground somebody has to be to count as standing in a place, for [`has_room`] and [`RoomSettings::find`].
pub fn standing(moves: Moves) -> Reach {
    Reach { down: 0.0, moves: Some(moves), ..Reach::USUAL }
}

/// Whether an actor has so much room around a place: no edge that they cannot walk over is nearer than `radius`.
///
/// # Panics
///
/// If a mesh is no longer loaded.
pub fn has_room(meshes: &Meshes, place: Location, radius: f32, moves: Moves) -> bool {
    let mut around = Around::new(meshes, place);
    let reach = radius * radius;
    while let Some((edge, distance)) = around.next_edge() {
        if distance < reach {
            match behind_edge(meshes, edge, moves) {
                Some(behind) => around.add(behind),
                None => return false,
            }
        }
    }
    true
}

/// Visits the edges around a place, triangle by triangle.
struct Around<'a> {
    meshes: &'a Meshes,
    place: Vec3,
    /// The triangles, each with the edge over which one came there.
    triangles: Vec<(TriangleAt, Option<EdgeAt>)>,
    /// Which triangle and which edge of it is next.
    next: (usize, usize),
}

impl<'a> Around<'a> {
    fn new(meshes: &'a Meshes, place: Location) -> Self {
        Self { meshes, place: place.position, triangles: vec![(place.at, None)], next: (0, 0) }
    }

    /// Goes on over an edge, unless the triangle behind it is among them.
    fn add(&mut self, behind: EdgeAt) {
        if !self.triangles.iter().any(|(at, _)| *at == behind.triangle()) {
            self.triangles.push((behind.triangle(), Some(behind)));
        }
    }

    /// The next edge, and the square of its distance from the place as on a map.
    fn next_edge(&mut self) -> Option<(EdgeAt, f32)> {
        loop {
            let (triangle, edge) = self.next;
            let &(at, entry) = self.triangles.get(triangle)?;
            self.next = if edge == 2 { (triangle + 1, 0) } else { (triangle, edge + 1) };
            let edge = at.edges()[edge];
            if entry != Some(edge) {
                return Some((edge, self.segment(edge).map_distance_squared_to(self.place)));
            }
        }
    }

    fn segment(&self, edge: EdgeAt) -> Segment {
        let [start, end] = self.meshes.ends(edge);
        Segment::between(start, end)
    }
}

settings! {
    /// How one gets away from walls.
    pub struct RoomSettings {
        /// So much farther away than they have to.
        margin: f32 = Game("fCombatPathingFindValidNavmeshLocationOffset", 0.01),
        /// How much farther than their radius somebody can be moved at most.
        most: f32 = Game("fCombatPathingFindValidNavmeshLocationBuffer", 16.0),
    }
}

/// An edge that one cannot cross, and how near it is: the square of the distance.
type Wall = (Segment, f32);

/// The vector to the left of a line, one unit long.
fn left_of(line: &Segment) -> Vec3 {
    let vector = line.vector();
    maths::direction(Vec3::new(-vector.y, vector.x, 0.0))
}

impl RoomSettings {
    /// The nearest place where an actor has so much room around them, if there is one: the same, or another one on the
    /// ground or in water.
    ///
    /// This moves them away from one wall after the other, the nearest first, and always in about the same direction. So
    /// nobody goes back and forth between two walls.
    ///
    /// # Panics
    ///
    /// If a mesh is no longer loaded.
    pub fn find(&self, floor: &impl Floor, place: Location, radius: f32, moves: Moves) -> Option<Location> {
        let mut walls = walls_around(floor.meshes(), place, radius, moves);
        if walls.is_empty() {
            return Some(place);
        }
        let mut position = place.position;
        let mut course = Course { heading: None, freedom: std::f32::consts::PI };
        while let Some(nearest) = nearest_of(&walls) {
            let (wall, distance_squared) = walls.swap_remove(nearest);
            let step = Step { wall, distance: radius - distance_squared.sqrt() + self.margin };
            let moved = self.step_away(&step, position, place.position, radius, &course)?;
            position = moved.position;
            let mut least = f32::MAX;
            for (wall, distance_squared) in &mut walls {
                *distance_squared = wall.map_distance_squared_to(position);
                least = least.min(*distance_squared);
            }
            if walls.is_empty() || least >= radius * radius {
                break;
            }
            if course.heading != Some(moved.heading) {
                course = course.after(moved.heading, moved.turn);
                if course.freedom <= 0.0 {
                    return None;
                }
            }
        }
        let at = floor.triangle_at(position, &standing(moves))?;
        if floor.meshes().surface(at).contains(Surface::WATER) {
            return Some(Location { at, position });
        }
        let height = floor.meshes().height_at(at, position)?;
        Some(Location { at, position: position.with_z(height) })
    }

    /// Goes away from a wall, if possible without a turn that is too sharp.
    fn step_away(&self, step: &Step, position: Vec3, start: Vec3, radius: f32, course: &Course) -> Option<Moved> {
        let Step { wall, distance } = step;
        let part = wall.map_place_of(position);
        let offset = (position - (wall.start() + wall.vector() * part)).with_z(0.0);
        let away =
            if offset.truncate() == glam::Vec2::ZERO { left_of(wall) } else { offset / offset.truncate().length() };
        let heading = maths::heading(away).unwrap_or(0.0);
        let turn = course.heading.map_or(0.0, |before| cones::turn(before, heading));
        let most = course.freedom * 0.5;
        if turn.abs() <= most {
            return Some(Moved { position: position + away * *distance, heading, turn });
        }

        // Instead, as sharp as is allowed, until the wall is far enough away.
        let before = course.heading?;
        let way = along_heading(if turn > 0.0 { most + before } else { before - most }) * (self.most + radius);
        let way = Segment::between(position, position + way);
        let is_beside = part > 0.0 && part < 1.0;
        let outward = if is_beside { away } else { left_of(wall) };
        let reach = self.margin + radius;
        let parallel = Segment::along(wall.start() + outward * reach, wall.vector());
        let crossing = way.map_crossing(&parallel).or_else(|| {
            let end = if way.vector().dot(wall.vector()) > 0.0 { wall.end() } else { wall.start() };
            way.map_through_ball(&Sphere { center: end, radius: reach }).map(|part| part.to)
        })?;
        let position = way.start() + way.vector() * crossing;
        let farthest = self.most + radius;
        // The heading stays as it was, so the next wall is judged by that.
        ((position - start).length_squared() <= farthest * farthest).then_some(Moved {
            position,
            heading: before,
            turn,
        })
    }
}

/// A wall, and how far one has to go away from it.
struct Step {
    wall: Segment,
    distance: f32,
}

/// What a step away from a wall leads to.
struct Moved {
    position: Vec3,
    /// The compass heading that counts for the next step.
    heading: f32,
    /// How far one had to turn for this one.
    turn: f32,
}

/// Where one has gone so far to get away from walls.
#[derive(Clone, Copy)]
struct Course {
    /// The compass heading, after the first step.
    heading: Option<f32>,
    /// The whole angle in which the next step can be.
    freedom: f32,
}

impl Course {
    /// The course after a step with a heading, for which one had to turn.
    fn after(self, heading: f32, turn: f32) -> Self {
        /// What is lost at least with each step.
        const LOSS: f32 = 0.0001;

        match self.heading {
            // From now on, the middle between both counts. In the original, one a little to the left of north gets lost.
            Some(before) => {
                let middle = Some(before + turn * 0.5).filter(|middle| *middle >= 0.0);
                Self { heading: middle, freedom: self.freedom - turn.abs() - LOSS }
            }
            None => Self { heading: Some(heading), freedom: std::f32::consts::PI },
        }
    }
}

fn nearest_of(walls: &[Wall]) -> Option<usize> {
    (0..walls.len()).reduce(|best, other| if walls[other].1 < walls[best].1 { other } else { best })
}

/// The edges near a place that an actor cannot cross. If one is nearer than `radius`, those up to twice as far away are
/// among them, and none otherwise.
fn walls_around(meshes: &Meshes, place: Location, radius: f32, moves: Moves) -> Vec<Wall> {
    let (near, far) = (radius * radius, radius * 2.0 * (radius * 2.0));
    let (mut walls, mut farther) = (Vec::new(), Vec::new());
    let mut around = Around::new(meshes, place);
    while let Some((edge, distance)) = around.next_edge() {
        if distance < near {
            match behind_edge(meshes, edge, moves) {
                Some(behind) => around.add(behind),
                None => walls.push((around.segment(edge), distance)),
            }
        } else if distance < far {
            farther.push((edge, distance));
        }
    }
    if walls.is_empty() {
        return walls;
    }

    let mut around = Around { triangles: Vec::new(), next: (0, 0), ..around };
    for (edge, distance) in farther {
        match behind_edge(meshes, edge, moves) {
            // Here the same triangle can come twice.
            Some(behind) => around.triangles.push((behind.triangle(), Some(behind))),
            None => walls.push((around.segment(edge), distance)),
        }
    }
    while let Some((edge, distance)) = around.next_edge() {
        if distance < far {
            match behind_edge(meshes, edge, moves) {
                Some(behind) => around.add(behind),
                None => walls.push((around.segment(edge), distance)),
            }
        }
    }
    walls
}
