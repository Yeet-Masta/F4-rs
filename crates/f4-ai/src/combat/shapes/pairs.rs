//! Two shapes: how far apart they are, and whether they overlap.

use f4_core::maths::Sphere;
use glam::Vec3;

use super::{Capsule, Solid, search};

/// A solid together with what it covers on its way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// The solid where it begins.
    pub solid: Solid,
    /// The way that it goes.
    pub sweep: Sweep,
    /// Whether the last sweep is a movement in time. Two shapes that move both do so at the same time, and meet only if
    /// they are at one place at once. Otherwise all places on the way count. Of no meaning if there is no sweep.
    pub is_moving: bool,
}

/// The lines along which a solid is swept.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sweep {
    /// It stays where it is.
    None,
    /// Along one line.
    Once(Vec3),
    /// What was swept along the first line is swept along the second.
    Twice(Vec3, Vec3),
}

impl Sweep {
    /// The last line, and what comes before it.
    fn split_last(self) -> Option<(Self, Vec3)> {
        match self {
            Self::None => None,
            Self::Once(path) => Some((Self::None, path)),
            Self::Twice(first, path) => Some((Self::Once(first), path)),
        }
    }

    /// The last line.
    fn last_mut(&mut self) -> Option<&mut Vec3> {
        match self {
            Self::None => None,
            Self::Once(path) | Self::Twice(_, path) => Some(path),
        }
    }
}

impl From<Solid> for Shape {
    fn from(solid: Solid) -> Self {
        Self { solid, sweep: Sweep::None, is_moving: false }
    }
}

impl Shape {
    /// What a solid covers along a line.
    pub fn swept(solid: Solid, path: Vec3) -> Self {
        Self { solid, sweep: Sweep::Once(path), is_moving: false }
    }

    /// A solid that moves as far as `path` in the time that counts.
    pub fn moving(solid: Solid, path: Vec3) -> Self {
        Self { is_moving: true, ..Self::swept(solid, path) }
    }

    /// What a solid covers, or what it covers along a line if there is one in `area`, when that moves as far as `path` in
    /// the time that counts. A movement of a hundredth or less is none.
    pub fn in_motion(solid: Solid, area: Option<Vec3>, path: Vec3) -> Self {
        const STANDING: f32 = 0.0001;

        let is_moving = path.length_squared() > STANDING;
        let sweep = match (area, is_moving) {
            (None, false) => Sweep::None,
            (Some(area), false) => Sweep::Once(area),
            (None, true) => Sweep::Once(path),
            (Some(area), true) => Sweep::Twice(area, path),
        };
        Self { solid, sweep, is_moving }
    }

    /// The distance between two shapes, which is 0 if they overlap.
    pub fn distance(&self, other: &Self) -> f32 {
        let (one, other) = simplest(*self, *other);
        if let Some(height) = height_above_half_space(&one, &other) {
            return height.max(0.0);
        }
        match gap(&one, &other) {
            Some(Gap { squared, reach }) if squared > reach * reach => squared.sqrt() - reach,
            Some(_) => 0.0,
            None => search::distance(farthest_apart(&one, &other)),
        }
    }

    /// Whether two shapes have a point in common.
    pub fn overlaps(&self, other: &Self) -> bool {
        let (one, other) = simplest(*self, *other);
        if let Some(height) = height_above_half_space(&one, &other) {
            return height <= 0.0;
        }
        if let Some(is_inside) = is_point_inside(&one, &other) {
            return is_inside;
        }
        match gap(&one, &other) {
            Some(Gap { squared, reach }) => squared <= reach * reach,
            None => search::is_overlapping(farthest_apart(&one, &other)),
        }
    }

    /// The solid, if it is not swept.
    fn still(&self) -> Option<&Solid> {
        matches!(self.sweep, Sweep::None).then_some(&self.solid)
    }

    /// Its farthest point in a direction.
    fn farthest(&self, towards: Vec3) -> Vec3 {
        let further = |point: Vec3, path: Vec3| if path.dot(towards) > 0.0 { point + path } else { point };
        let point = self.solid.farthest(towards);
        match self.sweep {
            Sweep::None => point,
            Sweep::Once(path) => further(point, path),
            Sweep::Twice(first, path) => further(further(point, first), path),
        }
    }
}

/// The farthest point in a direction of all differences between the points of two shapes.
fn farthest_apart(one: &Shape, other: &Shape) -> impl Fn(Vec3) -> Vec3 {
    |towards| one.farthest(towards) - other.farthest(-towards)
}

/// Two shapes that are as far apart as these, but swept less.
fn simplest(mut one: Shape, mut other: Shape) -> (Shape, Shape) {
    // Of two that move at once, one stands still as seen from it.
    if one.is_moving
        && other.is_moving
        && let (Some(path), Some((before, other_path))) = (one.sweep.last_mut(), other.sweep.split_last())
    {
        *path -= other_path;
        other.sweep = before;
    }
    // Instead of the shape, the ball moves, in the other direction.
    if let (Some((before, path)), Solid::Ball(ball), Sweep::None) = (one.sweep.split_last(), other.solid, other.sweep) {
        one.sweep = before;
        other = Solid::Capsule(Capsule::of_ball(&ball, -path)).into();
    } else if let (Solid::Ball(ball), Sweep::None, Some((before, path))) =
        (one.solid, one.sweep, other.sweep.split_last())
    {
        one = Solid::Capsule(Capsule::of_ball(&ball, -path)).into();
        other.sweep = before;
    }
    (ball_as_capsule(one), ball_as_capsule(other))
}

/// What a ball covers along one line is a capsule.
fn ball_as_capsule(shape: Shape) -> Shape {
    match shape {
        Shape { solid: Solid::Ball(ball), sweep: Sweep::Once(path), .. } => {
            Solid::Capsule(Capsule::of_ball(&ball, path)).into()
        }
        _ => shape,
    }
}

/// How high a point or ball is above a half space, if this is such a pair.
fn height_above_half_space(one: &Shape, other: &Shape) -> Option<f32> {
    match (one.still()?, other.still()?) {
        (Solid::HalfSpace(solid), Solid::Point(point)) | (Solid::Point(point), Solid::HalfSpace(solid)) => {
            Some(solid.plane.distance_to(*point))
        }
        (Solid::HalfSpace(solid), Solid::Ball(ball)) | (Solid::Ball(ball), Solid::HalfSpace(solid)) => {
            Some(solid.plane.distance_to(ball.center) - ball.radius)
        }
        _ => None,
    }
}

/// Whether a point is inside a solid that can tell it without a distance, if this is such a pair.
fn is_point_inside(one: &Shape, other: &Shape) -> Option<bool> {
    let ((Solid::Point(point), solid) | (solid, Solid::Point(point))) = (one.still()?, other.still()?) else {
        return None;
    };
    match solid {
        Solid::Cone(cone) => Some(cone.contains(*point)),
        Solid::AlignedBox(solid) => Some(solid.contains(*point)),
        Solid::Box(solid) => Some(solid.contains(*point)),
        Solid::Point(_) | Solid::Ball(_) | Solid::Capsule(_) | Solid::HalfSpace(_) => None,
    }
}

/// What is between two solids that need no search. Of a ball this is between its middle and the other solid, and of a
/// capsule between its line and that.
struct Gap {
    /// The squared distance.
    squared: f32,
    /// The part of the distance that belongs to the solids: their radii together.
    reach: f32,
}

/// The gap between two shapes, if they are a pair for which it is known without a search.
fn gap(one: &Shape, other: &Shape) -> Option<Gap> {
    if let (Solid::Capsule(one_capsule), Solid::Capsule(other_capsule)) = (&one.solid, &other.solid) {
        let (line, other_line) = (&one_capsule.segment, &other_capsule.segment);
        let squared = match (one.sweep, other.sweep) {
            (Sweep::None, Sweep::None) => line.distance_squared_between(other_line),
            (Sweep::Once(path), Sweep::None) => line.swept_distance_squared(path, other_line),
            (Sweep::None, Sweep::Once(path)) => other_line.swept_distance_squared(path, line),
            _ => return None,
        };
        return Some(Gap { squared, reach: one_capsule.radius + other_capsule.radius });
    }
    match (one.still()?, other.still()?) {
        // Two points go through the search like solids with a size.
        (Solid::Point(_), Solid::Point(_)) => None,
        (Solid::Ball(ball), solid) | (solid, Solid::Ball(ball)) => {
            let Gap { squared, reach } = gap_to_point(solid, ball.center)?;
            Some(Gap { squared, reach: reach + ball.radius })
        }
        (Solid::Point(point), solid) | (solid, Solid::Point(point)) => gap_to_point(solid, *point),
        (Solid::AlignedBox(one), Solid::AlignedBox(other)) => {
            Some(Gap { squared: one.distance_squared_between(other), reach: 0.0 })
        }
        _ => None,
    }
}

/// The gap between a solid and a point.
fn gap_to_point(solid: &Solid, point: Vec3) -> Option<Gap> {
    let (squared, reach) = match solid {
        Solid::Point(other) => ((point - other).length_squared(), 0.0),
        Solid::Ball(ball) => ((point - ball.center).length_squared(), ball.radius),
        Solid::Capsule(capsule) => (capsule.segment.distance_squared_to(point), capsule.radius),
        Solid::Cone(cone) => (cone.distance_squared_to(point), 0.0),
        Solid::AlignedBox(solid) => (solid.distance_squared_to(point), 0.0),
        Solid::Box(solid) => (solid.distance_squared_to(point), 0.0),
        Solid::HalfSpace(_) => return None,
    };
    Some(Gap { squared, reach })
}

/// When two balls first touch that move at the same time, each along its path: 0 if they do at the start, 1 at the end.
pub fn first_touch(one: &Sphere, path: Vec3, other: &Sphere, other_path: Vec3) -> Option<f32> {
    /// Below this, the squared way counts as none.
    const STANDING: f32 = 0.0001;

    let reach = one.radius + other.radius;
    let offset = other.center - one.center;
    let movement = other_path - path;
    let gap = offset.length_squared() - reach * reach;
    if gap < 0.0 {
        return Some(0.0);
    }
    let way_squared = movement.length_squared();
    let approach = movement.dot(offset);
    let root = approach * approach - way_squared * gap;
    if way_squared <= STANDING || approach >= 0.0 || root < 0.0 {
        return None;
    }
    let time = (-approach - root.sqrt()) / way_squared;
    (0.0..=1.0).contains(&time).then_some(time)
}

#[cfg(test)]
mod tests {
    use f4_core::maths::Sphere;
    use glam::Vec3;

    use super::{Shape, Sweep, first_touch};
    use crate::combat::shapes::{AlignedBox, Capsule, Cone, HalfSpace, OrientedBox, Segment, Solid};

    /// One of each kind, which all reach from 0 to 10 along the x axis.
    fn solids() -> [Solid; 6] {
        let axis = Segment::between(Vec3::ZERO, Vec3::X * 10.0);
        [
            Solid::Ball(Sphere { center: Vec3::X * 5.0, radius: 5.0 }),
            Solid::Capsule(Capsule { segment: Segment::between(Vec3::X * 2.0, Vec3::X * 8.0), radius: 2.0 }),
            Solid::Cone(Cone { segment: axis, start_radius: 1.0, end_radius: 4.0 }),
            Solid::AlignedBox(AlignedBox { min: Vec3::new(0.0, -3.0, -3.0), max: Vec3::new(10.0, 3.0, 3.0) }),
            Solid::Box(OrientedBox {
                axes: [Vec3::Y, Vec3::NEG_X, Vec3::Z],
                center: Vec3::X * 5.0,
                half_size: Vec3::new(2.0, 5.0, 1.0),
            }),
            Solid::HalfSpace(HalfSpace::new(Vec3::X, Vec3::X * 10.0)),
        ]
    }

    #[test]
    fn gaps_are_as_wide_as_they_look() {
        for (one, solid) in solids().into_iter().enumerate() {
            let shape = Shape::from(solid);
            let point = Shape::from(Solid::Point(Vec3::X * 13.0));
            let ball = Shape::from(Solid::Ball(Sphere { center: Vec3::X * 13.0, radius: 1.0 }));
            assert!((shape.distance(&point) - 3.0).abs() < 1e-3, "{solid:?}");
            assert!((ball.distance(&shape) - 2.0).abs() < 1e-3, "{solid:?}");
            assert!(!shape.overlaps(&point) && !shape.overlaps(&ball), "{solid:?}");

            // The others 20 to the right, where the half space would still be everywhere to their left.
            for mut other in solids().into_iter().take(5) {
                other.move_to(other.location() + Vec3::X * 20.0);
                let gap = shape.distance(&other.into());
                // The search may end a little too early.
                assert!((gap - 10.0).abs() < 0.02, "{gap} between {one} and {other:?}");
                assert!(!shape.overlaps(&other.into()), "{one} and {other:?}");
            }
        }
    }

    #[test]
    fn a_solid_overlaps_what_is_in_it() {
        for solid in solids() {
            let shape = Shape::from(solid);
            for inside in [Solid::Point(Vec3::X * 5.0), Solid::Ball(Sphere { center: Vec3::X * 5.0, radius: 0.5 })] {
                assert!(shape.overlaps(&inside.into()), "{solid:?}");
                assert_eq!(shape.distance(&inside.into()), 0.0, "{solid:?}");
            }
        }
    }

    #[test]
    fn a_sweep_covers_all_places_on_its_way() {
        let ball = Solid::Ball(Sphere { center: Vec3::ZERO, radius: 1.0 });
        let far = Shape::from(Solid::Ball(Sphere { center: Vec3::new(50.0, 30.0, 0.0), radius: 1.0 }));
        assert!(!Shape::swept(ball, Vec3::X * 100.0).overlaps(&far));
        let area = Shape { sweep: Sweep::Twice(Vec3::X * 100.0, Vec3::Y * 40.0), ..ball.into() };
        assert!(area.overlaps(&far));
    }

    #[test]
    fn what_moves_side_by_side_never_meets() {
        let ball = |x| Solid::Ball(Sphere { center: Vec3::X * x, radius: 1.0 });
        let path = Vec3::X * 20.0;
        // The second one is where the first one will be, but both keep their distance.
        assert!(!Shape::moving(ball(0.0), path).overlaps(&Shape::moving(ball(10.0), path)));
        assert!(Shape::swept(ball(0.0), path).overlaps(&Shape::swept(ball(10.0), path)));
    }

    #[test]
    fn balls_touch_when_their_surfaces_do() {
        let ball = |x| Sphere { center: Vec3::X * x, radius: 1.0 };
        // 10 apart, of which 8 are between the surfaces, and 16 nearer at the end.
        assert_eq!(first_touch(&ball(0.0), Vec3::X * 10.0, &ball(10.0), Vec3::X * -6.0), Some(0.5));
        assert_eq!(first_touch(&ball(0.0), Vec3::X * 7.0, &ball(10.0), Vec3::ZERO), None);
        assert_eq!(first_touch(&ball(0.0), Vec3::ZERO, &ball(1.0), Vec3::ZERO), Some(0.0));
    }
}
