//! Where balls of debris meet something solid.

use f4_core::maths::{Plane, Transform};
use glam::Vec3;

use super::obstacle::{Form, Placed, Surface};
use crate::cast::{self, Line};

/// A limit for one ball: it must not come closer than a plane.
#[derive(Clone, Copy, Debug)]
pub(super) struct Contact {
    /// The place of the ball in the list of its piece.
    pub grain: u32,
    /// Away from the obstacle.
    pub normal: Vec3,
    /// How far along the normal the middle of the ball has to be, seen from where the center of the piece was.
    pub distance: f32,
    /// How the surface moves there meanwhile.
    pub drift: Vec3,
}

/// What a contact is looked for with.
#[derive(Clone, Copy, Debug)]
pub(super) struct Probe<'a> {
    /// Where the center of the piece was. That is always outside of everything solid.
    pub center: Vec3,
    /// Where its balls want to be, seen from there.
    pub grains: &'a [Vec3],
    /// Their radius.
    pub radius: f32,
}

/// A contact in the space of an obstacle.
#[derive(Clone, Copy, Debug)]
struct Limit {
    normal: Vec3,
    /// A point where the middle of a ball can be.
    point: Vec3,
    /// How deep the ball is beyond it.
    depth: f32,
    /// Whether it touches the edge of a triangle, and not its side.
    is_edge: bool,
}

/// How much farther away than its radius a ball still gets a contact. It may come there before the next look.
const MARGIN: f32 = 0.5;

impl Probe<'_> {
    /// Adds the contacts with an obstacle to `contacts`. `triangles` are those that can matter, if it has any.
    pub fn meet(&self, obstacle: &Placed<'_>, triangles: &[u32], contacts: &mut Vec<Contact>) {
        let [before, after] = obstacle.back;
        let from = before.point(self.center);
        let radius = self.radius * after.scale;
        let margin = MARGIN * after.scale;
        let mut limits = Vec::new();
        for (grain, &offset) in (0..).zip(self.grains) {
            let to = after.point(self.center + offset);
            let line = Line { from, way: to - from };
            limits.clear();
            match obstacle.form {
                Form::Ball { radius: own } => limits.extend(round(line, [Vec3::ZERO; 2], own + radius)),
                Form::Capsule { half_length, radius: own } => {
                    let end = Vec3::X * *half_length;
                    limits.extend(round(line, [-end, end], own + radius));
                }
                Form::Solid(sides) => limits.extend(solid(line, sides, radius)),
                Form::Surface { surface, .. } => surface_limits(line, surface, triangles, radius, margin, &mut limits),
            }
            for limit in limits.iter().filter(|limit| limit.depth > -margin) {
                contacts.push(self.in_world(grain, *limit, obstacle, &before));
            }
        }
    }

    fn in_world(&self, grain: u32, limit: Limit, obstacle: &Placed<'_>, before: &Transform) -> Contact {
        let normal = obstacle.place.rotation * limit.normal;
        let point = obstacle.place.point(limit.point);
        let drift =
            if obstacle.back[0] == obstacle.back[1] { Vec3::ZERO } else { point - before.inverse().point(limit.point) };
        Contact { grain, normal, distance: normal.dot(point - self.center), drift }
    }
}

/// Which part of the way of a center is free, if something is in between.
pub(super) fn way_out(center: Vec3, way: Vec3, obstacle: &Placed<'_>, triangles: &[u32]) -> Option<f32> {
    let [before, after] = obstacle.back;
    let from = before.point(center);
    let line = Line { from, way: after.point(center + way) - from };
    let met = match obstacle.form {
        Form::Ball { radius } => cast::ball(line, Vec3::ZERO, *radius),
        Form::Capsule { half_length, radius } => {
            cast::capsule(line, [Vec3::X * -*half_length, Vec3::X * *half_length], *radius)
        }
        Form::Solid(sides) => cast::sides(line, sides, 0.0),
        Form::Surface { surface, .. } => triangles
            .iter()
            .filter_map(|&triangle| cast::triangle(line, surface.corners(triangle)))
            .min_by(|one, other| one.fraction.total_cmp(&other.fraction)),
    };
    met.map(|met| met.fraction)
}

/// The limit of a ball near a line between two points, where `radius` is that of both together.
fn round(line: Line, ends: [Vec3; 2], radius: f32) -> Option<Limit> {
    let to = line.at(1.0);
    // What was so fast that it is on the other side goes back to where it came in.
    let passed = cast::capsule(line, ends, radius).map(|met| (met.normal, line.at(met.fraction)));
    let axis = ends[1] - ends[0];
    let part =
        if axis == Vec3::ZERO { 0.0 } else { ((to - ends[0]).dot(axis) / axis.length_squared()).clamp(0.0, 1.0) };
    let nearest = ends[0] + axis * part;
    let (normal, point) = passed.or_else(|| {
        let normal = (to - nearest).try_normalize()?;
        Some((normal, nearest + normal * radius))
    })?;
    Some(Limit { normal, point, depth: normal.dot(point - to), is_edge: false })
}

/// The limit of a ball near what is behind some planes.
fn solid(line: Line, sides: &[Plane], radius: f32) -> Option<Limit> {
    let to = line.at(1.0);
    let normal = match cast::sides(line, sides, 0.0) {
        Some(met) => met.normal,
        // The side that is the least far away from a ball inside, or the farthest from one outside.
        None => sides.iter().max_by(|one, other| one.distance_to(to).total_cmp(&other.distance_to(to)))?.normal,
    };
    let side = sides.iter().find(|side| side.normal == normal)?;
    let depth = radius - side.distance_to(to);
    Some(Limit { normal, point: to + normal * depth, depth, is_edge: false })
}

/// Adds the limits of a ball near triangles.
fn surface_limits(line: Line, surface: &Surface, triangles: &[u32], radius: f32, margin: f32, limits: &mut Vec<Limit>) {
    let to = line.at(1.0);
    for &triangle in triangles {
        let corners = surface.corners(triangle);
        let normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]).normalize_or_zero();
        let height = normal.dot(to - corners[0]);
        // Most triangles in the box are too far away, on the side that the ball comes from.
        let start = normal.dot(line.from - corners[0]);
        if height.abs() > radius + margin && height * start > 0.0 {
            continue;
        }
        if let Some(met) = cast::triangle(line, corners) {
            let depth = radius - met.normal.dot(to - corners[0]);
            limits.push(Limit { normal: met.normal, point: to + met.normal * depth, depth, is_edge: false });
            continue;
        }
        let (nearest, is_edge) = nearest_on(to, corners);
        let away = to - nearest;
        let distance = away.length();
        if distance > radius + margin {
            continue;
        }
        let side = if start < 0.0 { -normal } else { normal };
        // A ball whose middle is behind the triangle came past its edge, and can stay there.
        let normal = if is_edge { away.try_normalize().unwrap_or(side) } else { side * (side.dot(away)).signum() };
        limits.push(Limit { normal, point: nearest + normal * radius, depth: radius - distance, is_edge });
    }
    // Where triangles make up a floor, a ball on one of them also touches the edges of its neighbors, which would push it
    // along the floor.
    if limits.len() > 1 {
        let flat: Vec<Limit> = limits.iter().filter(|limit| !limit.is_edge).copied().collect();
        limits.retain(|limit| {
            let on_surface = limit.point - limit.normal * radius;
            let is_part_of = |flat: &Limit| (flat.normal.dot(on_surface - flat.point) + radius).abs() < 0.05 * radius;
            !limit.is_edge || !flat.iter().any(is_part_of)
        });
    }
}

/// The point of a triangle that is the nearest to another point, and whether it lies on an edge.
fn nearest_on(point: Vec3, [a, b, c]: [Vec3; 3]) -> (Vec3, bool) {
    let normal = (b - a).cross(c - a);
    let edges = [(a, b), (b, c), (c, a)];
    let is_over = edges.iter().all(|&(from, to)| (to - from).cross(point - from).dot(normal) >= 0.0);
    if is_over {
        return (point - normal * (normal.dot(point - a) / normal.length_squared()), false);
    }
    let on_edge = edges.map(|(from, to)| {
        let way = to - from;
        from + way * ((point - from).dot(way) / way.length_squared()).clamp(0.0, 1.0)
    });
    let nearest =
        on_edge.into_iter().min_by(|one, other| one.distance_squared(point).total_cmp(&other.distance_squared(point)));
    (nearest.unwrap_or(a), true)
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::nearest_on;

    #[test]
    fn the_nearest_point_is_on_the_triangle() {
        let triangle = [Vec3::ZERO, Vec3::X * 2.0, Vec3::Y * 2.0];
        assert_eq!(nearest_on(Vec3::new(0.5, 0.5, 3.0), triangle), (Vec3::new(0.5, 0.5, 0.0), false));
        assert_eq!(nearest_on(Vec3::new(0.5, -1.0, 3.0), triangle), (Vec3::new(0.5, 0.0, 0.0), true));
        assert_eq!(nearest_on(Vec3::new(2.0, 2.0, 0.0), triangle), (Vec3::new(1.0, 1.0, 0.0), true));
        assert_eq!(nearest_on(Vec3::new(-1.0, -1.0, 0.0), triangle), (Vec3::ZERO, true));
    }
}
