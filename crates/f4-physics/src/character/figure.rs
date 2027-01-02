//! The form in which somebody walks, made from how large they are.

use std::{
    f32::consts::{FRAC_1_PI, FRAC_PI_2},
    sync::Arc,
};

use f4_core::maths::{Plane, Transform};
use glam::Vec3;

use super::Kind;
use crate::{
    METER,
    shape::{Bounds, Corners, Part, Shape},
};

/// The form of somebody for walls and floors, in units of the game.
#[derive(Clone, Debug, PartialEq)]
pub struct Figure {
    /// The shape that is used first. Its origin is at [`center`](Self::center).
    pub shape: Arc<Shape>,
    /// A rounder shape that they can change to.
    pub round_shape: Option<Arc<Shape>>,
    /// Where the origin of their shape is, seen from their feet.
    pub center: Vec3,
    /// How far they reach to the sides.
    pub radius: f32,
    /// How tall they are, or how long if they walk on four legs.
    pub length: f32,
    /// How tall they are.
    pub height: f32,
    /// The highest step that they go up without a jump.
    pub step_height: f32,
    /// On how many legs they walk.
    pub legs: Legs,
    /// Whether it matters where the shape looks, although they stand upright.
    pub is_one_sided: bool,
}

/// On how many legs somebody walks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Legs {
    /// They stand upright.
    #[default]
    Two,
    /// They are longer than tall, and lean with the ground.
    Four {
        /// Where they look what is under them: in front, behind, to the left and to the right, seen from the origin of their
        /// shape.
        ends: [Vec3; 4],
    },
}

/// How large somebody is, in units of the game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extent {
    /// The middle of the box around them.
    pub center: Vec3,
    /// How far its sides are from there.
    pub half_size: Vec3,
    /// How much larger they are than others of their race.
    pub scale: f32,
}

/// What the game knows about the form of somebody besides how large they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Form {
    /// How they are moved.
    pub kind: Kind,
    /// Whether the middle of their box counts. A flag of their race says that it does not.
    pub is_centered: bool,
    /// Whether their steps and their width do not grow with them, as for children.
    pub keeps_steps: bool,
    /// Whether their race walks on four legs. Who is longer than tall does so in any case.
    pub has_four_legs: bool,
}

impl Default for Form {
    fn default() -> Self {
        Self { kind: Kind::default(), is_centered: true, keeps_steps: false, has_four_legs: false }
    }
}

/// The highest step of somebody of ordinary size.
const STEP: f32 = 31.0;

impl Extent {
    /// Somebody of whom nothing is known.
    pub const PERSON: Self = Self { center: Vec3::ZERO, half_size: Vec3::new(23.0, 17.5, 64.0), scale: 1.0 };
}

/// A capsule whose axis is the same line for all that it is asked for.
fn capsule(ends: [Vec3; 2], radius: f32) -> Arc<Shape> {
    Arc::new(Shape::Capsule { ends, radius })
}

impl Form {
    /// How much room is left below the feet, in units of the game.
    fn gap(self) -> f32 {
        match self.kind {
            Kind::Shape => 0.05 * METER,
            Kind::Body => 0.0,
        }
    }

    fn step_height(self, scale: f32) -> f32 {
        if self.keeps_steps { STEP } else { STEP * scale }
    }

    /// The figure of somebody by the box around them, which the skeleton has as a `BSBound`.
    pub fn figure(self, extent: &Extent) -> Figure {
        let Extent { center, half_size, scale } = *extent;
        let width = if self.keeps_steps { 1.0 } else { scale };
        let size = half_size * Vec3::new(width, width, scale);
        let center = center * scale;
        if size.x > size.z || size.y > size.z {
            self.long(center, size, scale)
        } else {
            self.upright(center, size, scale)
        }
    }

    /// Somebody who stands upright: like a pencil, with the tip down, so that they get over small things.
    fn upright(self, center: Vec3, size: Vec3, scale: f32) -> Figure {
        /// A step can be so many times as high as somebody is wide.
        const PART_OF_RADIUS: f32 = 0.75;

        let radius = (size.x + size.y) * 0.5;
        let top = Vec3::Z * (size.z - radius);
        let step_height = self.step_height(scale).max(radius * PART_OF_RADIUS);
        let middle = if self.is_centered { center.with_z(0.0) } else { Vec3::ZERO };
        Figure {
            shape: Arc::new(pencil([top, -top], radius, step_height, self.kind)),
            round_shape: Some(capsule([top, -top], radius)),
            center: middle + Vec3::Z * (self.gap() * 2.0 + (top.z + radius)),
            radius,
            length: size.z * 2.0,
            height: size.z * 2.0,
            step_height,
            legs: Legs::Two,
            is_one_sided: false,
        }
    }

    /// Somebody on four legs: a line along their back, and two thin legs if they are high above the ground.
    fn long(self, center: Vec3, size: Vec3, scale: f32) -> Figure {
        /// Who is thinner than this part of their height stands on legs.
        const THIN: f32 = 0.75;
        /// So much nearer to each other than the ends of the back are the legs.
        const LEGS_INWARD: f32 = 8.0;

        let along = if size.x > size.y { Vec3::X } else { Vec3::Y };
        let (length, width) = (size.dot(along), size.x.min(size.y));
        let radius = width.min(size.z);
        let thickness = width.max(size.z);
        // The middle is mirrored too where the other end is.
        let front = center.with_z(0.0) + along * (length - radius);
        let back = front - along * (front.dot(along) * 2.0);
        let middle = if self.is_centered { center.with_z(0.0) } else { Vec3::ZERO };
        let ends = Legs::Four { ends: [Vec3::ZERO; 4] };
        let figure = Figure {
            shape: capsule([front, back], radius),
            round_shape: None,
            center: middle + Vec3::Z * (self.gap() * 2.0 + radius),
            radius,
            length: length * 2.0,
            height: size.z * 2.0,
            step_height: self.step_height(scale),
            legs: ends,
            is_one_sided: false,
        };
        if radius >= thickness * THIN {
            return figure.with_ends();
        }
        let leg = thickness - radius;
        let back_height = Vec3::Z * (leg * 2.0 + radius);
        let stand = |end: Vec3, inward: f32| {
            let foot = end + Vec3::Y * inward + Vec3::Z * leg;
            capsule([foot + Vec3::Z, foot - Vec3::Z], leg)
        };
        let part = |shape| Part { shape, place: Transform::IDENTITY, material: 0 };
        let parts = [
            capsule([front + back_height, back + back_height], radius),
            stand(front, -LEGS_INWARD),
            stand(back, LEGS_INWARD),
        ];
        Figure {
            shape: Arc::new(Shape::Compound(parts.map(part).to_vec())),
            center: middle + Vec3::Z * self.gap(),
            ..figure
        }
        .with_ends()
    }

    /// The figure of somebody whose skeleton has a shape for this, which is in `bounds`.
    pub fn figure_of(self, shape: Arc<Shape>, bounds: &Bounds, scale: f32) -> Figure {
        /// Which part of their height somebody steps up.
        const STEP_OF_HEIGHT: f32 = 0.25;

        let size = bounds.half_size();
        let is_long = self.has_four_legs || size.x > size.z || size.y > size.z;
        let middle = if self.is_centered { bounds.center() } else { Vec3::ZERO };
        let (wide, narrow) = (size.x.max(size.y), size.x.min(size.y));
        let length = if is_long { wide } else { size.z } * 2.0;
        let figure = Figure {
            shape,
            round_shape: None,
            center: middle.with_z(self.gap()),
            radius: if is_long { narrow.min(size.z) } else { wide },
            length,
            height: length,
            step_height: if is_long { self.step_height(scale) } else { length * STEP_OF_HEIGHT },
            legs: if is_long { Legs::Four { ends: [Vec3::ZERO; 4] } } else { Legs::Two },
            is_one_sided: !is_long && bounds.center().x + bounds.center().y > 0.0,
        };
        if is_long { figure.with_ends() } else { figure }
    }
}

impl Figure {
    /// Looks for the ground near the ends of its shape, as for an animal whose skeleton does not say where.
    fn with_ends(self) -> Self {
        /// How far to the ends.
        const PART: f32 = 0.9;

        let bounds = bounds_of(&self.shape);
        let (min, max) = (bounds.min * PART, bounds.max * PART);
        let ends = [Vec3::Y * max.y, Vec3::Y * min.y, Vec3::X * min.x, Vec3::X * max.x];
        Self { legs: Legs::Four { ends }, ..self }
    }
}

/// The box around a shape of this module.
fn bounds_of(shape: &Shape) -> Bounds {
    match shape {
        Shape::Capsule { ends, radius } => Bounds::around(*ends).grown(*radius),
        Shape::Compound(parts) => parts.iter().map(|part| bounds_of(&part.shape)).fold(Bounds::EMPTY, Bounds::with),
        Shape::Convex { points, radius, .. } => Bounds::around(points.iter().copied()).grown(*radius),
        Shape::Sphere { center, radius } => Bounds::around([*center]).grown(*radius),
        Shape::Mesh(_) | Shape::Heights(_) => Bounds::default(),
    }
}

/// Somebody who is round from above, with a tip at each end.
fn pencil([top, bottom]: [Vec3; 2], radius: f32, step_height: f32, kind: Kind) -> Shape {
    /// How many corners each of the two rings has.
    const AROUND: u16 = 8;
    /// Other shapes come no nearer than this to the points.
    const SKIN: f32 = 0.05 * METER;
    /// Real bodies are so much smaller, as they leave no gap.
    const SHRINK: f32 = 0.025 * METER;
    /// How much higher than a step the lower ring is.
    const ABOVE_STEP: f32 = 0.1 * METER;
    /// The directions to the corners of a ring.
    const RING: [[f32; 2]; AROUND as usize] = {
        #[expect(clippy::approx_constant, reason = "the game has it with four digits")]
        const SKEW: f32 = 0.7071;
        [[1.0, 0.0], [SKEW, SKEW], [0.0, 1.0], [-SKEW, SKEW], [-1.0, 0.0], [-SKEW, -SKEW], [0.0, -1.0], [SKEW, -SKEW]]
    };

    let shrink = if kind == Kind::Body { SHRINK } else { 0.0 };
    let inner = radius - shrink;
    let tip = bottom + Vec3::Z * (shrink - inner);
    let end = top + Vec3::Z * (radius - shrink);
    let ring = |middle: Vec3| RING.map(|[x, y]| middle + Vec3::new(x, y, 0.0) * inner);
    let mut points = vec![tip];
    points.extend(ring(tip + Vec3::Z * (step_height + ABOVE_STEP)));
    points.extend(ring(Vec3::Z * (top.z - shrink + radius * 0.5)));
    points.push(end);

    let (low, high, last) = (1, 1 + AROUND, 1 + AROUND * 2);
    let next = |corner: u16| (corner + 1) % AROUND;
    let mut corners: Vec<Vec<u16>> = Vec::new();
    corners.extend((0..AROUND).map(|at| vec![0, low + next(at), low + at]));
    corners.extend((0..AROUND).map(|at| vec![low + at, low + next(at), high + next(at), high + at]));
    corners.extend((0..AROUND).map(|at| vec![last, high + at, high + next(at)]));
    let point = |corner: u16| points[usize::from(corner)];
    let sides: Vec<_> = corners.iter().map(|side| plane(point(side[0]), point(side[1]), point(side[2]))).collect();
    let corners = corners.iter().map(|side| Corners { corners: side.clone(), spread: spread(side, &corners, &sides) });
    Shape::Convex { corners: corners.collect(), sides, points, radius: SKIN }
}

/// The plane through three points, which are counterclockwise if one looks at it from above.
fn plane(one: Vec3, other: Vec3, third: Vec3) -> Plane {
    let normal = (other - one).cross(third - one).normalize_or_zero();
    Plane { normal, distance: normal.dot(one) }
}

/// Half of the smallest angle between a side and those with which it has an edge in common, as [`Corners::spread`] has it.
fn spread(side: &[u16], all: &[Vec<u16>], planes: &[Plane]) -> u8 {
    const STEPS: f32 = 510.0;

    let Some(own) = all.iter().position(|other| other.as_slice() == side) else { return 0 };
    let angle = all
        .iter()
        .zip(planes)
        .filter(|(other, _)| other.iter().filter(|corner| side.contains(corner)).count() == 2)
        .map(|(_, plane)| plane.normal.dot(planes[own].normal).clamp(-1.0, 1.0).acos())
        .fold(FRAC_PI_2, f32::min);
    (angle * 0.5 * STEPS * FRAC_1_PI + 0.5) as u8
}
