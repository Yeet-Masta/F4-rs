//! How parts of buildings snap to each other.
//!
//! The meshes of walls, floors and roofs have points with names, and a part snaps to another one where two of their
//! points fit.

use std::{cmp::Ordering, f32::consts::PI};

use f4_core::{
    maths::{
        rotation::{AngleOrder, from_angles, to_angles},
        transform::Transform,
    },
    settings::settings,
};
use glam::{Mat3, Quat, Vec3};

settings! {
    /// The grid that parts can be laid on.
    pub struct Steps {
        /// Between two places, in game units.
        across: f32 = Ini("fSnapHorizontalUnits:Workshop", 32.0),
        /// Between two heights, in game units.
        up: f32 = Ini("fSnapVerticalUnits:Workshop", 32.0),
        /// Between two ways to turn something, in degrees.
        degrees: f32 = Ini("fSnapRotationDegrees:Workshop", 45.0),
    }
}

/// Names of points that are for something else than snapping.
mod special {
    /// Where a part is held.
    pub const ORIGIN: &str = "P-WS-Origin";
    /// What it turns around.
    pub const ROTATION: &str = "P-WS-Rotation";
    /// How deep it can sink into the ground.
    pub const DEEPEST: &str = "P-WS-SinkMax";
    /// What it is put against by itself, such as a wall.
    pub const AGAINST: &str = "P-WS-AutoPlace";
    /// Where a lamp is fixed.
    pub const LIGHT: &str = "p-AttachLight";
    /// Where a wire goes that is for no side.
    pub const WIRE: &str = "P-WS-Snap";
    /// Where a wire goes that gives power to a gate.
    pub const INPUT: &str = "P-WS-Input";
    /// Where a wire goes that takes power from a gate.
    pub const OUTPUT: &str = "P-WS-Output";
}

/// A point of a mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point<'a> {
    /// The node of the mesh that it is on.
    pub node: &'a str,
    /// What it is called.
    pub name: &'a str,
    /// Where it is on the mesh.
    pub place: Vec3,
    /// How a part is turned that snaps to it.
    pub rotation: Quat,
}

impl Point<'_> {
    /// Whether parts can snap to it.
    pub fn is_for_parts(&self) -> bool {
        use special::{AGAINST, DEEPEST, LIGHT, ORIGIN, ROTATION, WIRE};
        /// The node that has the points of everything that can be built.
        const NODE: &str = "WorkshopConnectPoints";
        let is_special = [ORIGIN, ROTATION, DEEPEST, AGAINST, WIRE, LIGHT].iter().any(|name| self.is_called(name));
        self.node.eq_ignore_ascii_case(NODE) && !is_special
    }

    /// On which side of a thing a wire is that goes here, or nothing if the point is not for wires.
    pub fn wire_side(&self) -> Option<Side> {
        let sides = [(special::WIRE, Side::Any), (special::INPUT, Side::Input), (special::OUTPUT, Side::Output)];
        sides.into_iter().find(|(name, _)| self.is_called(name)).map(|(_, side)| side)
    }

    fn is_called(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }
}

/// On which side of a thing a wire is. Links of power have these as numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Side {
    /// It does not matter, as for everything but logic gates.
    Any,
    /// Where a gate gets power.
    Input,
    /// Where a gate gives power.
    Output,
}

/// The side of the point for wires that is closest to `place`. A gate that has a wire at one side already, which is
/// `taken`, gets the next one at the other side.
pub fn closest_side(points: &[Point<'_>], thing: &Transform, place: Vec3, taken: Side) -> Option<Side> {
    let sides = points.iter().filter_map(|point| {
        let side = point.wire_side().filter(|side| *side == Side::Any || *side != taken)?;
        Some((side, place.distance_squared(thing.point(point.place))))
    });
    sides.min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal)).map(|(side, _)| side)
}

/// Whether two points fit together.
///
/// They have the same name, unless one of the names ends in `-Dif` and more. Then the other one has to be the same up
/// to there, also in upper and lower case, and different behind it.
pub fn names_fit(a: &str, b: &str) -> bool {
    let [end_of_a, end_of_b] = [a, b].map(end_of_common);
    if end_of_a.is_none() && end_of_b.is_none() {
        return a.eq_ignore_ascii_case(b);
    }
    let [common_a, common_b] =
        [(a, end_of_a), (b, end_of_b)].map(|(name, end)| &name.as_bytes()[..end.unwrap_or(name.len())]);
    !a.eq_ignore_ascii_case(b) && common_a == common_b
}

/// Where the part of a name ends that points that fit have in common.
fn end_of_common(name: &str) -> Option<usize> {
    const MARKS: [&str; 2] = ["-Dif2", "-Dif"];
    let find =
        |mark: &str| name.as_bytes().windows(mark.len()).position(|part| part.eq_ignore_ascii_case(mark.as_bytes()));
    MARKS.into_iter().find_map(find)
}

/// A part that looks for a point to snap to, with one of its own.
#[derive(Clone, Copy, Debug)]
pub struct Search<'a> {
    /// The name of its own point.
    pub name: &'a str,
    /// Where that point is in the world.
    pub place: Vec3,
    /// How far away the other point may be. Up to 1.4 times as much is accepted.
    pub reach: f32,
    /// How the part is turned about the vertical axis, in radians.
    pub heading: f32,
}

/// A point that a part can snap to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Match<'a, T> {
    /// What the point belongs to.
    pub thing: T,
    /// The point.
    pub point: Point<'a>,
    /// Where it is in the world.
    pub place: Vec3,
    /// How it is turned in the world.
    pub rotation: Mat3,
    /// How far away it is, squared.
    pub distance_squared: f32,
    /// How far the part is turned away from it, in radians.
    pub turned_away: f32,
}

/// What a part can snap to.
#[derive(Clone, Debug)]
pub struct Matches<'a, T> {
    /// The closest point.
    pub best: Option<Match<'a, T>>,
    /// Points with other names that are just as close. The player can go through them.
    pub others: Vec<Match<'a, T>>,
}

impl<T> Default for Matches<'_, T> {
    fn default() -> Self {
        Self { best: None, others: Vec::new() }
    }
}

/// How the points of one thing do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// How many have a name that fits.
    pub fitting: usize,
    /// How many of them cannot be used, or are not as close as another.
    pub rejected: usize,
}

impl<'a, T: Copy> Matches<'a, T> {
    /// Looks at the points of a thing that stands at `transform`. `can_use` says of a place in the world whether it is
    /// in view and nothing has snapped to it yet.
    pub fn look_at(
        &mut self,
        search: &Search<'_>,
        thing: T,
        transform: &Transform,
        points: impl IntoIterator<Item = Point<'a>>,
        mut can_use: impl FnMut(Vec3) -> bool,
    ) -> Tally {
        let mut tally = Tally::default();
        for point in points.into_iter().filter(|point| names_fit(search.name, point.name)) {
            tally.fitting += 1;
            let place = transform.point(point.place);
            let distance_squared = place.distance_squared(search.place);
            let is_near = distance_squared <= search.reach * search.reach * 2.0;
            let is_used = is_near && can_use(place) && {
                let rotation = transform.rotation * Mat3::from_quat(point.rotation);
                let turn = to_angles(AngleOrder::Zxy, &(rotation.transpose() * transform.rotation)).z;
                let turned_away = (turn - PI - search.heading).abs();
                self.offer(Match { thing, point, place, rotation, distance_squared, turned_away })
            };
            tally.rejected += usize::from(!is_used);
        }
        tally
    }

    /// Keeps a match if it is the closest, or as close as that and with another name.
    fn offer(&mut self, new: Match<'a, T>) -> bool {
        match &self.best {
            Some(best) if new.distance_squared == best.distance_squared => {
                let has_name = |old: &Match<'_, T>| old.point.is_called(new.point.name);
                let is_new = !has_name(best) && !self.others.iter().any(has_name);
                if is_new {
                    self.others.push(new);
                }
                is_new
            }
            Some(best) if new.distance_squared >= best.distance_squared => false,
            _ => {
                self.best = Some(new);
                true
            }
        }
    }
}

/// Lays a part on a grid that is turned and moved as `grid` says. Gives its new place and its new angles.
///
/// If `stays_down`, it is as high as the grid.
pub fn snap_to_grid(grid: &Transform, place: Vec3, angles: Vec3, stays_down: bool, steps: &Steps) -> (Vec3, Vec3) {
    let step = |size: f32| if size > 0.0 { size } else { 1.0 };
    // The next step, from the middle between two on. Below 0, it is always the one towards 0.
    let nearest = |value: f32, size: f32| {
        let steps = value / size;
        (steps.trunc() + f32::from(u8::from(steps.fract() >= 0.5))) * size
    };
    let item = Transform { rotation: from_angles(AngleOrder::Zxy, angles), translation: place, scale: 1.0 };
    let mut item = grid.inverse() * item;
    let (across, up) = (step(steps.across), step(steps.up));
    let Vec3 { x, y, z } = item.translation;
    let height = if stays_down { 0.0 } else { nearest(z, up) };
    item.translation = Vec3::new(nearest(x, across), nearest(y, across), height);
    let mut turned = to_angles(AngleOrder::Zxy, &item.rotation);
    turned.z = nearest(turned.z.rem_euclid(2.0 * PI).to_degrees(), step(steps.degrees)).to_radians();
    item.rotation = from_angles(AngleOrder::Zxy, turned);
    let item = *grid * item;
    (item.translation, to_angles(AngleOrder::Zxy, &item.rotation))
}

#[cfg(test)]
mod tests {
    use f4_core::maths::transform::Transform;
    use glam::{Quat, Vec3};

    use super::{Matches, Point, Search, Side, Steps, Tally, closest_side, names_fit, snap_to_grid};

    fn point(name: &str, x: f32) -> Point<'_> {
        Point { node: "", name, place: Vec3::new(x, 0.0, 0.0), rotation: Quat::IDENTITY }
    }

    #[test]
    fn different_ends_fit() {
        assert!(names_fit("P-Wall", "P-Wall"));
        assert!(!names_fit("P-Wall", "P-Floor"));
        assert!(names_fit("P-Wall-Dif01", "P-Wall-Dif02"));
        assert!(!names_fit("P-Wall-Dif01", "P-Wall-Dif01"));
        assert!(names_fit("P-Wall-Dif01", "P-Wall"));
    }

    #[test]
    fn the_closest_point_wins() {
        let search = Search { name: "P-Wall-Dif1", place: Vec3::ZERO, reach: 10.0, heading: 0.0 };
        let mut matches = Matches::default();
        let points = [point("P-Wall", 9.0), point("P-Wall", 4.0), point("P-Wall-Dif3", -4.0), point("P-Wall", 50.0)];
        let tally = matches.look_at(&search, (), &Transform::IDENTITY, points, |_| true);
        assert_eq!(tally, Tally { fitting: 4, rejected: 1 });
        assert_eq!(matches.best.map(|best| best.point), Some(points[1]));
        assert_eq!(matches.others.iter().map(|other| other.point).collect::<Vec<_>>(), [points[2]]);
    }

    #[test]
    fn gates_have_two_sides() {
        let points = [point("P-WS-Input", 0.0), point("P-WS-Output", 5.0), point("P-Wall", 1.0)];
        let side = |taken| closest_side(&points, &Transform::IDENTITY, Vec3::ZERO, taken);
        assert_eq!([side(Side::Any), side(Side::Input)], [Some(Side::Input), Some(Side::Output)]);
    }

    #[test]
    fn parts_lie_on_the_grid() {
        let (place, angles) =
            snap_to_grid(&Transform::IDENTITY, Vec3::new(40.0, -17.0, 90.0), Vec3::Z, true, &Steps::default());
        assert!(place.distance(Vec3::new(32.0, 0.0, 0.0)) < 1e-3, "{place}");
        assert!((angles.z - 45_f32.to_radians()).abs() < 1e-5, "{angles}");
    }
}
