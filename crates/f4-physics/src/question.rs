//! The three kinds of questions to a shape: what a line meets, what a moving shape meets, and what is near one.

use f4_core::maths::Transform;
use glam::Vec3;

use crate::{
    METER,
    cast::{self, Line},
    distance::{self, Closest, Hull, Touch},
    shape::{Bounds, Shape},
};

/// Something that can be asked about a shape, in the space of that shape.
pub trait Question {
    /// The same in the space of something that is at a place in this one.
    fn seen_from(&self, place: &Transform) -> Self;

    /// Says how far away a box is, in the same measure as [`Answer::distance`]. What is in it can be farther.
    fn to_boxes(&self) -> impl Fn(&Bounds) -> f32;

    /// Asks a triangle, which other shapes do not come nearer than `radius`.
    fn ask_triangle(&self, corners: [Vec3; 3], radius: f32, limit: f32) -> Option<Answer>;

    /// Asks a shape that is one solid piece.
    fn ask_solid(&self, solid: Solid, limit: f32) -> Option<Answer>;
}

/// What a piece says to a [`Question`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Answer {
    /// The point on its surface.
    pub point: Vec3,
    /// The direction away from its surface.
    pub normal: Vec3,
    /// The part of the way until there. For [`Near`], how far it is in the world.
    pub distance: f32,
}

/// A shape that is one solid piece.
#[derive(Clone, Copy, Debug)]
pub struct Solid<'a> {
    /// Its points and its radius.
    pub hull: Hull<'a>,
    /// The radius that rays meet.
    ray_radius: f32,
    /// The shape itself.
    shape: &'a Shape,
}

/// A shape that stands or moves somewhere.
#[derive(Clone, Debug)]
pub struct Visitor {
    points: Vec<Vec3>,
    radius: f32,
    /// The box around it.
    bounds: Bounds,
    /// How large one unit of its space is in the world.
    scale: f32,
}

/// What a visitor meets on its way.
#[derive(Clone, Debug)]
pub struct Moving {
    /// Where it starts.
    pub visitor: Visitor,
    /// How far it goes at the most, and where.
    pub way: Vec3,
}

/// What is near a visitor.
#[derive(Clone, Debug)]
pub struct Near(pub Visitor);

impl<'a> Solid<'a> {
    /// Nothing for shapes that are made of several pieces.
    pub fn of(shape: &'a Shape) -> Option<Self> {
        let (points, radius) = match shape {
            Shape::Sphere { center, radius } => (std::slice::from_ref(center), *radius),
            Shape::Capsule { ends, radius } => (ends.as_slice(), *radius),
            Shape::Convex { points, radius, .. } => (points.as_slice(), *radius),
            Shape::Mesh(_) | Shape::Heights(_) | Shape::Compound(_) => return None,
        };
        Some(Self { hull: Hull { points, radius }, ray_radius: radius, shape })
    }

    /// The same if it is none of the solids of a mesh.
    #[must_use]
    pub fn outside_of_mesh(self) -> Self {
        match self.shape {
            Shape::Capsule { radius, .. } => Self { ray_radius: radius * Shape::ROUND_PART_OF_CAPSULE, ..self },
            Shape::Sphere { .. } | Shape::Convex { .. } | Shape::Mesh(_) | Shape::Heights(_) | Shape::Compound(_) => {
                self
            }
        }
    }

    /// The box around it at a place.
    pub fn bounds_at(&self, place: &Transform) -> Bounds {
        let Hull { points, radius } = self.hull;
        Bounds::around(points.iter().map(|&point| place.point(point))).grown(radius * place.scale)
    }
}

impl Visitor {
    /// Some points with a radius at a place in the world.
    pub fn new(hull: Hull, place: &Transform) -> Self {
        let points: Vec<_> = hull.points.iter().map(|&point| place.point(point)).collect();
        let radius = hull.radius * place.scale;
        let bounds = Bounds::around(points.iter().copied()).grown(radius);
        Self { points, radius, bounds, scale: 1.0 }
    }

    fn seen_from(&self, place: &Transform) -> Self {
        let inside = Self::new(self.hull(), &place.inverse());
        Self { scale: self.scale * place.scale, ..inside }
    }

    fn hull(&self) -> Hull<'_> {
        Hull { points: &self.points, radius: self.radius }
    }
}

/// Says which part of a way is over when something gets to a box, whose sides are `half_size` from its middle. That is
/// infinite if it does not.
fn until_box(from: Vec3, way: Vec3, half_size: Vec3) -> impl Fn(&Bounds) -> f32 {
    /// Stands for no way at all along an axis. Divisions by it have no end, but are still numbers.
    const NOTHING: f32 = 1e-30;

    let way = Vec3::select(way.abs().cmplt(Vec3::splat(NOTHING)), Vec3::splat(NOTHING), way);
    let per_way = way.recip();
    move |bounds| {
        let [low, high] = [bounds.min - half_size, bounds.max + half_size].map(|side| (side - from) * per_way);
        let entry = low.min(high).max_element().max(0.0);
        let exit = low.max(high).min_element();
        if entry <= exit { entry } else { f32::INFINITY }
    }
}

impl Question for Line {
    fn seen_from(&self, place: &Transform) -> Self {
        let inside = place.inverse();
        Self { from: inside.point(self.from), way: inside.rotation * self.way * inside.scale }
    }

    fn to_boxes(&self) -> impl Fn(&Bounds) -> f32 {
        until_box(self.from, self.way, Vec3::ZERO)
    }

    /// Lines go on to the triangle itself.
    fn ask_triangle(&self, corners: [Vec3; 3], _: f32, _: f32) -> Option<Answer> {
        cast::triangle(*self, corners).map(|met| self.answer(met))
    }

    fn ask_solid(&self, Solid { hull, ray_radius, shape }: Solid, _: f32) -> Option<Answer> {
        let met = match shape {
            Shape::Sphere { center, radius } => cast::ball(*self, *center, *radius),
            Shape::Capsule { ends, .. } => cast::capsule(*self, *ends, ray_radius),
            Shape::Convex { sides, radius, .. } if !sides.is_empty() => cast::sides(*self, sides, *radius),
            Shape::Convex { .. } | Shape::Mesh(_) | Shape::Heights(_) | Shape::Compound(_) => {
                cast::points(*self, hull.points, hull.radius)
            }
        };
        met.map(|met| self.answer(met))
    }
}

impl Line {
    fn answer(&self, met: cast::Point) -> Answer {
        Answer { point: self.at(met.fraction), normal: met.normal, distance: met.fraction }
    }
}

impl Moving {
    fn ask(&self, target: Hull, limit: f32) -> Option<Answer> {
        /// How deep something has to be in the way before the original stops there.
        const DEPTH: f32 = 1e-3 * METER;
        const TOLERANCE: f32 = 1e-5 * METER;

        let scale = self.visitor.scale;
        let touch = Touch { depth: DEPTH / scale, tolerance: TOLERANCE / scale };
        let met = distance::meeting(target, self.visitor.hull(), self.way, limit, touch)?;
        let Closest { point, normal, .. } = met.closest;
        Some(Answer { point, normal, distance: met.fraction })
    }
}

impl Question for Moving {
    fn seen_from(&self, place: &Transform) -> Self {
        let inside = place.inverse();
        Self { visitor: self.visitor.seen_from(place), way: inside.rotation * self.way * inside.scale }
    }

    fn to_boxes(&self) -> impl Fn(&Bounds) -> f32 {
        let bounds = self.visitor.bounds;
        until_box(bounds.center(), self.way, bounds.half_size())
    }

    fn ask_triangle(&self, corners: [Vec3; 3], radius: f32, limit: f32) -> Option<Answer> {
        self.ask(Hull { points: &corners, radius }, limit)
    }

    fn ask_solid(&self, solid: Solid, limit: f32) -> Option<Answer> {
        self.ask(solid.hull, limit)
    }
}

impl Near {
    fn ask(&self, target: Hull) -> Answer {
        let Closest { point, normal, distance } = distance::closest(target, self.0.hull());
        Answer { point, normal, distance: distance * self.0.scale }
    }
}

impl Question for Near {
    fn seen_from(&self, place: &Transform) -> Self {
        Self(self.0.seen_from(place))
    }

    fn to_boxes(&self) -> impl Fn(&Bounds) -> f32 {
        let Visitor { bounds: own, scale, .. } = self.0;
        move |bounds| (bounds.min - own.max).max(own.min - bounds.max).max(Vec3::ZERO).length() * scale
    }

    fn ask_triangle(&self, corners: [Vec3; 3], radius: f32, _: f32) -> Option<Answer> {
        Some(self.ask(Hull { points: &corners, radius }))
    }

    fn ask_solid(&self, solid: Solid, _: f32) -> Option<Answer> {
        Some(self.ask(solid.hull))
    }
}
