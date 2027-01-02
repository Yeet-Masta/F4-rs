//! Solids: their size, how far points are from them, and which of their points is the farthest in a direction.

use f4_core::maths::{Plane, Sphere, direction};
use glam::Vec3;

use super::{Part, Segment};

/// A solid that stands still.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Solid {
    /// A point without size.
    Point(Vec3),
    /// A ball.
    Ball(Sphere),
    /// All points within a distance of a line.
    Capsule(Capsule),
    /// A cone, or a part of one between two circles.
    Cone(Cone),
    /// A box along the axes of the world.
    AlignedBox(AlignedBox),
    /// A box in any direction.
    Box(OrientedBox),
    /// Everything on one side of a plane.
    HalfSpace(HalfSpace),
}

/// All points within a distance of a line, such as the space that somebody takes up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Capsule {
    /// The line in its middle.
    pub segment: Segment,
    /// The distance from it to the surface.
    pub radius: f32,
}

/// A cone, or a part of one between two circles, such as the area that a gun can hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cone {
    /// The line in its middle.
    pub segment: Segment,
    /// The radius where the line begins.
    pub start_radius: f32,
    /// The radius where it ends.
    pub end_radius: f32,
}

/// A box along the axes of the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlignedBox {
    /// Its corner with the smallest coordinates.
    pub min: Vec3,
    /// Its corner with the largest coordinates.
    pub max: Vec3,
}

/// A box in any direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrientedBox {
    /// Where its own axes point in the world: unit vectors at right angles.
    pub axes: [Vec3; 3],
    /// Its middle.
    pub center: Vec3,
    /// Half its size along each of its axes.
    pub half_size: Vec3,
}

/// Everything on the back of a plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HalfSpace {
    /// The plane, whose normal points out of it.
    pub plane: Plane,
    /// A point on the plane, near which the half space matters.
    pub point: Vec3,
}

impl Solid {
    /// Where it is: the middle of a ball or box, the start of a capsule or cone, a point on the plane of a half space.
    pub fn location(&self) -> Vec3 {
        match self {
            Self::Point(point) => *point,
            Self::Ball(ball) => ball.center,
            Self::Capsule(capsule) => capsule.segment.start,
            Self::Cone(cone) => cone.segment.start,
            Self::AlignedBox(solid) => (solid.max + solid.min) * 0.5,
            Self::Box(solid) => solid.center,
            Self::HalfSpace(solid) => solid.point,
        }
    }

    /// Moves it so that its [location](Self::location) is there.
    pub fn move_to(&mut self, location: Vec3) {
        match self {
            Self::Point(point) => *point = location,
            Self::Ball(ball) => ball.center = location,
            Self::Capsule(capsule) => capsule.segment.start = location,
            Self::Cone(cone) => cone.segment.start = location,
            Self::AlignedBox(solid) => {
                let half_size = (solid.max - solid.min) * 0.5;
                *solid = AlignedBox { min: location - half_size, max: half_size + location };
            }
            Self::Box(solid) => solid.center = location,
            Self::HalfSpace(solid) => *solid = HalfSpace::new(solid.plane.normal, location),
        }
    }

    /// Its farthest point in a direction, which need not be a unit vector.
    pub(super) fn farthest(&self, towards: Vec3) -> Vec3 {
        match self {
            Self::Point(point) => *point,
            Self::Ball(ball) => direction(towards) * ball.radius + ball.center,
            Self::Capsule(capsule) => capsule.farthest(towards),
            Self::Cone(cone) => cone.farthest(towards),
            Self::AlignedBox(solid) => Vec3::select(towards.cmpgt(Vec3::ZERO), solid.max, solid.min),
            Self::Box(solid) => solid.farthest(towards),
            Self::HalfSpace(solid) => solid.farthest(towards),
        }
    }
}

impl Capsule {
    /// The space that a ball covers on its way.
    pub(super) fn of_ball(ball: &Sphere, path: Vec3) -> Self {
        Self { segment: Segment::between(ball.center, ball.center + path), radius: ball.radius }
    }

    fn farthest(&self, towards: Vec3) -> Vec3 {
        let towards = direction(towards);
        let end = if towards.dot(self.segment.vector) > 0.0 { self.segment.end() } else { self.segment.start };
        towards * self.radius + end
    }
}

impl Cone {
    /// Whether a point is in it or on its surface.
    pub fn contains(&self, point: Vec3) -> bool {
        let axis = &self.segment;
        let offset = point - axis.start;
        let along = offset.dot(axis.vector);
        if !(0.0..=axis.length_squared).contains(&along) {
            return false;
        }
        let place = along / axis.length_squared;
        let radius = self.radius_at(place);
        offset.length_squared() - place * along <= radius * radius
    }

    /// The squared distance of a point from it, which is 0 inside.
    pub fn distance_squared_to(&self, point: Vec3) -> f32 {
        let axis = &self.segment;
        let offset = point - axis.start;
        let along = axis.vector.dot(offset);
        let scale = 1.0 / axis.length_squared;
        let place = scale * along;
        if (0.0..=1.0).contains(&place) {
            let radius = self.radius_at(place);
            if offset.length_squared() - along * along * scale <= radius * radius {
                return 0.0;
            }
        }

        // The nearest point is on the line along the surface, or on the circle at the end where the point is.
        let outward = direction(point - (axis.start + axis.vector * place));
        let start_edge = axis.start + outward * self.start_radius;
        let end_edge = outward * self.end_radius + axis.end();
        let side = Segment::between(start_edge, end_edge).distance_squared_to(point);
        if place < 0.0 && self.start_radius > 0.0 {
            side.min(Segment::between(axis.start, start_edge).distance_squared_to(point))
        } else if place > 1.0 && self.end_radius > 0.0 {
            side.min(Segment::between(axis.end(), end_edge).distance_squared_to(point))
        } else {
            side
        }
    }

    /// The radius at a [fraction](Segment) of its line.
    fn radius_at(&self, place: f32) -> f32 {
        (self.end_radius - self.start_radius) * place + self.start_radius
    }

    fn farthest(&self, towards: Vec3) -> Vec3 {
        let axis = &self.segment;
        let outward = direction(axis.vector.cross(towards).cross(axis.vector));
        let start = axis.start + outward * self.start_radius;
        let end = outward * self.end_radius + axis.end();
        if towards.dot(end - start) < 0.0 { start } else { end }
    }
}

/// -1, 0 or 1. Unlike `signum`, which makes 1 of 0.
fn sign(value: f32) -> f32 {
    if value > 0.0 {
        1.0
    } else if value < 0.0 {
        -1.0
    } else {
        0.0
    }
}

impl OrientedBox {
    fn farthest(&self, towards: Vec3) -> Vec3 {
        self.axes
            .into_iter()
            .zip(self.half_size.to_array())
            .fold(self.center, |corner, (axis, half_size)| corner + axis * half_size * sign(towards.dot(axis)))
    }
}

impl HalfSpace {
    /// How far it goes on. Without an end, no point of it would be the farthest.
    const SIZE: f32 = 10240.0;

    /// Everything behind the plane through a point. The normal is a unit vector.
    pub fn new(normal: Vec3, point: Vec3) -> Self {
        Self { plane: Plane::at(normal, point), point }
    }

    fn farthest(&self, towards: Vec3) -> Vec3 {
        let normal = self.plane.normal;
        if towards.dot(normal) < 0.0 {
            return self.point + towards * (Self::SIZE / towards.length());
        }
        let level = direction(normal.cross(Vec3::Z));
        let upward = direction(normal.cross(level));
        self.point + level * (sign(towards.dot(level)) * Self::SIZE) + upward * (sign(towards.dot(upward)) * Self::SIZE)
    }

    /// The part of a line that is in it.
    pub(super) fn part_of(&self, line: &Segment) -> Option<Part> {
        let Plane { normal, distance } = self.plane;
        let height = normal.dot(line.start);
        let climb = normal.dot(line.vector);
        if climb == 0.0 && height > distance {
            return None;
        }
        let crossing = (distance - height) / climb;
        Some(Part {
            from: if climb >= 0.0 { f32::MIN } else { crossing },
            to: if climb <= 0.0 { f32::MAX } else { crossing },
        })
    }
}
