//! Ways around places to avoid, and what it costs to go through them.

use f4_core::maths::Sphere;
use f4_forms::Link;
use glam::{Vec3, Vec3Swizzles};

use super::corners::{Corner, Corners, Kind};
use crate::{
    HazardKind, TriangleAt,
    angle::{self, Arc, Side},
    circle::{self, Overlap},
    meshes::EdgeAt,
};

/// Shorter vectors have no direction. This is the square of a length.
const SMALL: f32 = 0.01;

impl Corners<'_> {
    /// Adds the circles around places to avoid, and around what stands on the meshes of this part.
    pub(super) fn add_obstacles(&mut self) {
        let search = self.search;
        let (start, goal) = (self.part.start.position, self.part.end.position);
        let is_beside_narrow_edge = self.starts_at_narrow_edge();
        for hazard in search.hazards {
            let kind = Kind::Obstacle { is_blocked: hazard.kind == HazardKind::Blocked };
            let sphere = Sphere { center: hazard.position, radius: hazard.radius };
            let is_covered =
                self.obstacles().any(|(_, other)| other.kind == kind && is_one_inside(&other.circle, &sphere));
            if is_covered {
                continue;
            }
            let mut radius = search.walker.radius + hazard.radius;
            let is_inside = (start - hazard.position).abs().cmplt(Vec3::splat(radius)).all();
            if is_beside_narrow_edge && is_inside {
                radius *= 0.5;
            }
            let number = self.corners.len();
            let circle = Sphere { center: hazard.position, radius };
            self.corners.push(Corner { kind, circle, around: None });
            self.add_way_out(number, [start, goal], Kind::OutOfStart);
            if self.add_way_out(number, [goal, start], Kind::IntoGoal) {
                // Somebody who wants to go into it has to be able to.
                self.corners[number].kind = Kind::Obstacle { is_blocked: false };
            }
        }
        self.add_things_on_meshes();
    }

    /// Adds a place at the edge of an obstacle for somebody who starts or ends in there. Says whether they do.
    fn add_way_out(&mut self, obstacle: usize, [inside, other]: [Vec3; 2], kind: Kind) -> bool {
        const RADIUS: f32 = 1.0;
        let Sphere { center, radius } = self.corners[obstacle].circle;
        let way = inside - center;
        if way.xy().length_squared() >= radius * radius {
            return false;
        }
        // From the middle, it goes toward the other end.
        let way = if way.xy().length_squared() > SMALL { way } else { other - center };
        if way.xy().length_squared() > SMALL {
            let edge = way * (radius / way.xy().length()) + center;
            let circle = Sphere { center: edge, radius: RADIUS };
            self.corners.push(Corner { kind, circle, around: Some(obstacle) });
        }
        true
    }

    fn add_things_on_meshes(&mut self) {
        let Some(surroundings) = self.search.surroundings else { return };
        let (meshes, part) = (self.search.meshes, self.part);
        let behind = part.edges.iter().filter_map(|&edge| Some(meshes.other_side(edge)?.at));
        let mut seen = Vec::new();
        for TriangleAt { mesh, .. } in std::iter::once(part.first).chain(behind) {
            if seen.contains(&mesh) {
                continue;
            }
            seen.push(mesh);
            let radius = self.search.walker.radius;
            self.corners.extend(surroundings.obstacles(Link::new(meshes.id(mesh))).into_iter().map(|thing| Corner {
                kind: Kind::Obstacle { is_blocked: false },
                circle: Sphere { radius: radius + thing.radius, ..thing },
                around: None,
            }));
        }
    }

    fn obstacles(&self) -> impl Iterator<Item = (usize, &Corner)> {
        self.corners.iter().enumerate().filter(|(_, corner)| matches!(corner.kind, Kind::Obstacle { .. }))
    }

    /// Whether the way begins next to the first edge that was too narrow at an earlier try.
    fn starts_at_narrow_edge(&self) -> bool {
        let (start, meshes) = (self.part.start, self.search.meshes);
        self.search.narrow.first().is_some_and(|edge| {
            // The original does not ask whether it is the same mesh.
            let is_near = |offset: Vec3| offset.abs().cmplt(Vec3::splat(self.search.walker.radius * 2.0)).all();
            edge.at.triangle() == start.at.triangle() || is_near(start.position - meshes.center(edge.at))
        })
    }

    /// Whether an edge lies in a place that nobody goes through.
    pub(super) fn is_in_obstacle(&self, edge: EdgeAt) -> bool {
        let ends = self.search.meshes.ends(edge);
        self.obstacles().any(|(_, obstacle)| {
            // The radius of the circle has that of the walker in it already, so it counts twice here.
            let radius = self.search.walker.radius + obstacle.circle.radius;
            obstacle.kind == Kind::Obstacle { is_blocked: true }
                && ends.iter().all(|end| (*end - obstacle.circle.center).length_squared() < radius * radius)
        })
    }

    /// How much longer a straight way gets by going around the obstacles on it. Nothing if it cannot go through one.
    pub(super) fn detour(&self, [from, to]: [usize; 2], [start, end]: [Vec3; 2]) -> Option<f32> {
        /// Shorter ways hit nothing. This is the square of a length.
        const SHORTEST: f32 = 0.1;
        let mut cost = 0.0;
        if (end - start).xy().length_squared() < SHORTEST {
            return Some(cost);
        }
        let on_way = self
            .obstacles()
            .filter(|(number, obstacle)| ![from, to].contains(number) && is_on_way(&obstacle.circle, [start, end]));
        for (_, obstacle) in on_way {
            if obstacle.kind == (Kind::Obstacle { is_blocked: true }) && !self.can_pass([from, to]) {
                return None;
            }
            let more = self.detour_around(&obstacle.circle, [from, to], [start, end]);
            if more > 0.0 {
                cost += more;
            }
        }
        Some(cost)
    }

    /// Whether a way can go through places that are blocked, because it leads out of one or into one.
    fn can_pass(&self, [from, to]: [usize; 2]) -> bool {
        let (first, next) = (&self.corners[from], &self.corners[to]);
        first.kind == Kind::Start && next.kind == Kind::OutOfStart
            || next.kind == Kind::Goal && first.kind == Kind::IntoGoal
            || first.kind == Kind::OutOfStart && first.around == Some(to)
            || next.kind == Kind::IntoGoal && next.around == Some(from)
    }

    /// How much longer the way around a circle is than the one through it.
    fn detour_around(&self, circle: &Sphere, corners: [usize; 2], [start, end]: [Vec3; 2]) -> f32 {
        /// If both ways around are longer than this, the longer one counts.
        const LONG: f32 = 10.0;
        const SHORTEST_ARC: f32 = 1.0;
        let way = end - start;
        let on_way = |part: f32| way * part + start;
        // A place inside is moved to the edge of the circle.
        let moved = |place: Vec3| {
            let angle = circle::angle_to(place - circle.center);
            (angle, place, circle.center + angle::along(angle, circle.radius))
        };
        let crossed = |(angle, part)| (angle, on_way(part), on_way(part));
        let (first, second) = match circle::overlap(circle, [start, end]) {
            Overlap::None => return 0.0,
            Overlap::Inside => (moved(start), moved(end)),
            Overlap::Both(first, second) => (crossed(first), crossed(second)),
            Overlap::First(first) => (crossed(first), moved(end)),
            Overlap::Second(second) => (moved(start), crossed(second)),
        };
        let length = |turn| Arc { start: first.0, end: second.0, turn }.length() * circle.radius;
        let (left, right) = (length(Side::Left), length(Side::Right));
        let [is_from_blocked, is_to_blocked] =
            corners.map(|corner| self.corners[corner].kind == Kind::Obstacle { is_blocked: true });
        let is_first = self.corners[corners[0]].kind == Kind::Start;
        let is_long = left > LONG && right > LONG && !(is_first && is_to_blocked);
        let arc = if is_long { left.max(right) } else { left.min(right) }.max(SHORTEST_ARC);
        let is_inside = |corner: usize| {
            let offset = self.corners[corner].circle.center - circle.center;
            offset.length_squared() < circle.radius * circle.radius
        };
        let is_from_inside = is_from_blocked && is_inside(corners[0]);
        let is_to_inside = is_to_blocked && is_inside(corners[1]);
        let arc = match (is_from_inside, is_to_inside) {
            (true, true) => 0.0,
            (false, false) => arc,
            _ => arc * 0.5,
        };
        let to_edge = |(_, place, edge): (_, Vec3, Vec3), is_inside| {
            if is_inside { 0.0 } else { (place - edge).length() }
        };
        to_edge(first, is_from_inside) + arc + to_edge(second, is_to_inside) - (second.1 - first.1).length()
    }
}

/// Whether the smaller one of two spheres is completely inside the other.
fn is_one_inside(first: &Sphere, second: &Sphere) -> bool {
    first.radius.max(second.radius) >= first.radius.min(second.radius) + (second.center - first.center).length()
}

/// Whether a sphere is around some place of a segment.
pub(crate) fn is_on_way(sphere: &Sphere, [start, end]: [Vec3; 2]) -> bool {
    let way = end - start;
    let (along, length_squared) = ((sphere.center - start).dot(way), way.length_squared());
    let closest = if along <= 0.0 {
        start
    } else if along >= length_squared {
        end
    } else {
        start + way * (along / length_squared)
    };
    (sphere.center - closest).length_squared() < sphere.radius * sphere.radius
}
