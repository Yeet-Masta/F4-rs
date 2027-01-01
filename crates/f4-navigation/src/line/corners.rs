//! The search for the corners that the way goes around.

use f4_core::maths::Sphere;
use glam::{Vec2, Vec3};

use super::{Legs, Part, room};
use crate::{
    angle::{self, Arc, Side},
    circle::{self, Tangent},
    meshes::{EdgeAt, Location, Meshes},
    open::{Found, Node, Open, Step},
    plane,
    ray::Ground,
    search::Search,
    walker::{Moves, Surface},
};

/// Factor for the estimate of what the rest of the way costs.
const ESTIMATE: f32 = 0.1;

/// What a place that the way can go around, or to, is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// A corner of the route's edges, on this side of it.
    Corner(Side),
    Start,
    Goal,
    /// Helps somebody who starts at a wall to get along it.
    BesideStart,
    /// Helps somebody who starts at a wall to get away from it, or one who starts inside an obstacle.
    OutOfStart,
    /// Helps somebody whose goal is at a wall to get there along it.
    BesideGoal,
    /// Helps somebody whose goal is at a wall to get there from where there is room, or one whose goal is inside an
    /// obstacle.
    IntoGoal,
    /// A place to avoid, or a thing in the way. Nobody goes through one that is blocked.
    Obstacle {
        is_blocked: bool,
    },
}

pub(super) struct Corner {
    pub(super) kind: Kind,
    pub(super) circle: Sphere,
    /// The obstacle that this place leads out of, or into.
    pub(super) around: Option<usize>,
}

/// A straight piece of the way from one corner to the next.
#[derive(Clone, Copy, Debug)]
pub(super) struct Leg {
    /// Where it leaves the circle around the corner before it.
    pub(super) exit: Location,
    pub(super) exit_angle: Vec2,
    /// Where it gets to the circle around the corner after it.
    pub(super) entry: Location,
    pub(super) entry_angle: Vec2,
    /// On which side the corner after it is.
    pub(super) side: Side,
}

/// The ways to all corners that are known so far.
type Ways = Open<(usize, Side), usize, Leg>;

/// The places that a way through a part of a route can go around.
pub(super) struct Corners<'a> {
    pub(super) search: &'a Search<'a>,
    ground: &'a Ground<'a>,
    pub(super) part: &'a Part,
    height_difference: f32,
    /// The place on the ground at which the way begins.
    start: Location,
    /// First the start, then the goal, and then all others.
    pub(super) corners: Vec<Corner>,
}

const START: usize = 0;
const GOAL: usize = 1;

impl<'a> Corners<'a> {
    pub(super) fn new(search: &'a Search<'a>, ground: &'a Ground<'a>, part: &'a Part, height_difference: f32) -> Self {
        let point = |kind, center| Corner { kind, circle: Sphere { center, radius: 0.0 }, around: None };
        let corners = vec![point(Kind::Start, part.start.position), point(Kind::Goal, part.end.position)];
        let start = on_ground(search.meshes, part.start);
        let mut all = Self { search, ground, part, height_difference, start, corners };
        let radius = search.walker.radius;
        let [left, right] = sides(search.meshes, &part.edges);
        for (side, centers) in [(Side::Left, left), (Side::Right, right)] {
            let corner = |center| Corner { kind: Kind::Corner(side), circle: Sphere { center, radius }, around: None };
            all.corners.extend(centers.into_iter().map(corner));
        }
        all.add_obstacles();
        all.add_helpers(part.start, [Kind::OutOfStart, Kind::BesideStart]);
        all.add_helpers(part.end, [Kind::IntoGoal, Kind::BesideGoal]);
        all
    }

    /// Adds places that lead away from a wall, and along it, if one is closer than the walker's radius.
    fn add_helpers(&mut self, place: Location, [away, beside]: [Kind; 2]) {
        /// How many places there are on the way from a wall, and the radius of each.
        const PLACES: u8 = 3;
        const STEP: f32 = 1.0 / PLACES as f32;
        const SMALL: f32 = 1.0;
        /// How far those beside the wall are from it, as part of the distance that the walker has.
        const DISTANCE: f32 = 0.01;
        /// So much more than the radius is needed to get past a corner.
        const PAST: f32 = 1.01;
        let (meshes, walker) = (self.search.meshes, self.search.walker);
        let ground = on_ground(meshes, place);
        let body = Sphere { center: ground.position, radius: walker.radius };
        let edges = room::open_edges(meshes, ground, body.radius, walker.moves);
        let Some(&(_, closest)) = edges.first() else { return };
        if let Some(direction) = room::way_out(meshes, &edges, &body) {
            self.corners.extend((1..=PLACES).map(|number| {
                let distance = f32::from(number) * body.radius * STEP;
                let center = body.center + angle::along(direction, distance);
                Corner { kind: away, circle: Sphere { center, radius: SMALL }, around: None }
            }));
        }
        let from_wall = place.position - closest;
        let past = plane::left_of(from_wall) * body.radius * PAST;
        self.corners.extend([closest + past, closest - past].map(|center| {
            let center = center + from_wall * DISTANCE;
            Corner { kind: beside, circle: Sphere { center, radius: body.radius }, around: None }
        }));
    }

    /// Edges of the route through which the walker does not fit, or which are in a place that is blocked.
    pub(super) fn narrow_edges(&self) -> impl Iterator<Item = EdgeAt> {
        let width = self.search.walker.radius * 2.0;
        self.part.edges.iter().copied().filter(move |&edge| {
            let [start, end] = self.search.meshes.ends(edge);
            (start - end).length_squared() < width * width || self.is_in_obstacle(edge)
        })
    }

    /// Finds the way to the goal, and whether it gets there. Otherwise it goes to the corner closest to the goal.
    pub(super) fn find(&self) -> (Legs<'_>, bool) {
        let rest = (self.part.end.position - self.part.start.position).length();
        // All of them have one queue here, without late ones.
        let mut open = Open::new(f32::INFINITY);
        open.start((START, Side::Left), START, rest);
        let found = open.find(
            |&corner| corner == GOAL,
            |open, current, steps| {
                let node = open.node(current);
                for next in self.next(node.place) {
                    let way = self.corners[next].circle.center - self.part.end.position;
                    let rest = way.length() * ESTIMATE;
                    steps.extend(self.legs(open, node, next).into_iter().map(|(leg, cost)| Step {
                        key: (next, leg.side),
                        place: next,
                        link: leg,
                        cost,
                        rest,
                    }));
                }
            },
        );
        let Some(Found { places, links, is_complete }) = found else { return (Legs::new(), false) };
        let corner = |place: usize| (place != START).then(|| &self.corners[place].circle);
        (places.into_iter().map(corner).zip(links).collect(), is_complete)
    }

    /// The corners to which a way can go on, in the order in which the original tries them.
    fn next(&self, corner: usize) -> Vec<usize> {
        let from = self.corners[corner].kind;
        let first_side = if from == Kind::Corner(Side::Left) { Side::Left } else { Side::Right };
        let rank = |place: usize| match self.corners[place].kind {
            _ if self.corners[place].around.is_some() => Some(6),
            Kind::Goal => Some(0),
            Kind::Corner(side) => Some(if side == first_side { 1 } else { 2 }),
            Kind::OutOfStart | Kind::BesideStart => (from == Kind::Start).then_some(3),
            Kind::Obstacle { .. } => Some(4),
            Kind::IntoGoal | Kind::BesideGoal => Some(5),
            Kind::Start => None,
        };
        let places = (0..self.corners.len()).filter(|&place| place != corner);
        let mut ranked: Vec<_> = places.filter_map(|place| Some((rank(place)?, place))).collect();
        ranked.sort_unstable();
        ranked.into_iter().map(|(_, place)| place).collect()
    }

    /// The ways from a corner to another that are open, with what each costs from the start.
    fn legs(&self, open: &Ways, node: &Node<usize, Leg>, next: usize) -> Vec<(Leg, f32)> {
        let (from, to) = (&self.corners[node.place], &self.corners[next]);
        let walker = self.search.walker;
        let can_rise = walker.moves.intersects(Moves::FLY | Moves::FLOAT);
        if !can_rise && !self.is_height_possible(from, to) {
            return Vec::new();
        }
        let (side, entry_angle) = match &node.before {
            Some((_, leg)) => (leg.side, leg.entry_angle),
            None => (Side::Left, Vec2::Y),
        };
        // Somebody who goes straight between places without corners does not turn there. The direction is made up.
        let is_direct =
            matches!(from.kind, Kind::Start | Kind::OutOfStart) && matches!(to.kind, Kind::Goal | Kind::IntoGoal);
        let straight = Tangent { exit: Vec2::Y, entry: Vec2::Y, side: Side::Left };
        let tangents = (!is_direct).then(|| circle::tangents(&from.circle, &to.circle, side));
        let tangents = is_direct.then_some(straight).into_iter().chain(tangents.into_iter().flatten());
        tangents
            // Somebody who goes around a corner turns less than half a circle there.
            .filter(|tangent| {
                let quarter = angle::quarter(angle::difference(tangent.exit, entry_angle));
                !matches!(from.kind, Kind::Corner(_))
                    || match side {
                        Side::Left => quarter <= 1,
                        Side::Right => quarter >= 2,
                    }
            })
            .filter_map(|tangent| {
                let leg = Leg {
                    exit: self.start,
                    exit_angle: tangent.exit,
                    entry: self.start,
                    entry_angle: tangent.entry,
                    side: tangent.side,
                };
                self.check(open, node, leg, next)
            })
            .collect()
    }

    /// Whether the ground does not rise or fall too much. In water, everything is possible.
    fn is_height_possible(&self, from: &Corner, to: &Corner) -> bool {
        /// How steep a way can be.
        const STEEPEST: f32 = 2.0;
        if self.is_in_water() {
            return true;
        }
        let way = to.circle.center - from.circle.center;
        let step = if to.kind == Kind::Goal { self.height_difference } else { self.search.settings.step_height };
        let level = (way.y * way.y + way.x * way.x) * STEEPEST * STEEPEST;
        (step * step).max(level) >= way.z * way.z
    }

    fn is_in_water(&self) -> bool {
        self.search.meshes.surface(self.part.first).contains(Surface::WATER)
    }

    /// Whether a place on the mesh is not too far above or below the corner.
    fn is_close(&self, corner: &Corner, place: Location) -> bool {
        const FARTHEST: f32 = 180.0;
        self.is_in_water() || (place.position.z - corner.circle.center.z).abs() < FARTHEST
    }

    /// Whether the walker fits through an arc around a corner and the straight piece after it. Adds the places and the
    /// cost.
    fn check(&self, open: &Ways, node: &Node<usize, Leg>, mut leg: Leg, next: usize) -> Option<(Leg, f32)> {
        let (from, to) = (&self.corners[node.place], &self.corners[next]);
        let arc = node.before.as_ref().map(|(_, before)| {
            (before.entry, Arc { start: before.entry_angle, end: leg.exit_angle, turn: before.side })
        });
        let Sphere { center, radius } = from.circle;
        let mut cost = node.cost;
        if let Some((_, arc)) = &arc {
            cost += arc.length() * radius;
        }
        let key = (next, leg.side);
        // The way costs at least this much, and it takes time to look whether it is open.
        if open.is_useless(&key, cost) {
            return None;
        }
        if let Some((start, arc)) = &arc {
            leg.exit = self.ground.walk_arc(*start, center, radius, arc)?;
            if !self.is_close(from, leg.exit) {
                return None;
            }
        }
        let goal = to.circle.center + angle::along(leg.entry_angle, to.circle.radius);
        // Along a wall, there is no room on one side.
        let is_at_wall =
            matches!((from.kind, to.kind), (Kind::Start, Kind::BesideStart) | (Kind::BesideGoal, Kind::Goal));
        let skipped = is_at_wall.then_some(leg.side);
        let ends = [from.kind == Kind::Start, to.kind == Kind::Goal];
        let (entry, length) = self.ground.walk_with_cost(leg.exit, goal, self.search.settings.preferred_in_line)?;
        leg.entry = entry;
        if !self.is_close(to, entry) {
            return None;
        }
        let detour = self.detour([node.place, next], [leg.exit.position, leg.entry.position])?;
        cost += length + detour;
        // To look for room takes the most time by far.
        let has_room = !open.is_useless(&key, cost)
            && self.ground.has_room_beside(leg.exit, goal, ends, skipped)
            && arc.is_none_or(|(start, arc)| self.has_room_for_arc(start, center, radius, &arc));
        has_room.then_some((leg, cost))
    }

    /// Whether the walker fits around a corner, with the side that is closer to it and with the other one.
    fn has_room_for_arc(&self, start: Location, center: Vec3, radius: f32, arc: &Arc) -> bool {
        /// Smaller arcs are only a point.
        const SMALLEST: f32 = 1.0;
        let width = self.search.walker.radius;
        let radii = match arc.turn {
            Side::Left => [radius - width, width + radius],
            Side::Right => [width + radius, radius - width],
        };
        radii.into_iter().all(|radius| {
            let place = self.ground.walk(start, center + angle::along(arc.start, radius));
            place.is_some_and(|place| radius < SMALLEST || self.ground.walk_arc(place, center, radius, arc).is_some())
        })
    }
}

/// The place on a triangle that is above or below another one.
fn on_ground(meshes: &Meshes, place: Location) -> Location {
    let height = plane::height_at(meshes.corners(place.at), place.position).unwrap_or(place.position.z);
    Location { position: place.position.with_z(height), ..place }
}

/// The corners to the left and to the right of a way through edges. Those that several edges share come once.
fn sides(meshes: &Meshes, edges: &[EdgeAt]) -> [Vec<Vec3>; 2] {
    let vertices = |edge: EdgeAt| {
        let corners = meshes.triangle(edge.at).vertices;
        [corners[edge.edge], corners[(edge.edge + 1) % 3]].map(|vertex| (edge.at.mesh, vertex))
    };
    let mut left = Vec::new();
    let mut right = Vec::new();
    for (number, &edge) in edges.iter().enumerate() {
        let [first, second] = vertices(edge);
        let (Some(&last_left), Some(&last_right)) = (left.last(), right.last()) else {
            right.push(first);
            left.push(second);
            continue;
        };
        if first == last_left {
            right.push(second);
        } else if first == last_right {
            left.push(second);
        } else if second == last_left {
            right.push(first);
        } else if second == last_right {
            left.push(first);
        } else if let Some(other) = meshes.other_side(edges[number - 1]) {
            // The edge before this one leads to another mesh, which has its own numbers for corners.
            let [new_first, new_second] = vertices(other).map(|(_, vertex)| (edge.at.mesh, vertex));
            if first == new_first {
                right.push(second);
            } else if first == new_second {
                left.push(second);
            } else if second == new_first {
                right.push(first);
            } else if second == new_second {
                left.push(first);
            }
        }
    }
    [left, right].map(|side| {
        let position = |(mesh, vertex): (_, u16)| Vec3::from(meshes.mesh(mesh).vertices[usize::from(vertex)]);
        side.into_iter().map(position).collect()
    })
}
