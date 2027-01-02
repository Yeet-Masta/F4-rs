//! How heavy shapes are and how hard to turn, for bodies that do not say it themselves.

use std::{f64::consts::PI, iter::Sum, ops::Add};

use f4_core::maths::Transform;
use glam::{DMat3, DQuat, DVec3, Mat3, Vec3};

use crate::{
    METER,
    body::Mass,
    engine::weight::Weight,
    form::Form,
    hull::Polyhedron,
    shape::{Bounds, Part, Shape},
};

/// What something is made of, as sums over all that is in it. Everything is in meters, and a cubic meter weighs 1 kg.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Matter {
    kilograms: f64,
    /// The sum of all places.
    places: DVec3,
    /// The sum of the products of each place with itself.
    squares: DMat3,
}

impl Mass {
    /// The mass of a shape if a cubic meter of it weighs 1 kg, or nothing if the shape is empty.
    ///
    /// Balls, capsules and solid shapes are exact, with the sides of the last moved out by their radius. All that has
    /// several pieces counts as a block that is as large, as in the original.
    pub fn of(shape: &Shape) -> Option<Self> {
        let matter = match shape {
            Shape::Sphere { center, radius } => Matter::ball(meters(*center), length(*radius)),
            Shape::Capsule { ends, radius } => {
                Matter::capsule(ends.map(meters), length(*radius * Shape::ROUND_PART_OF_CAPSULE))
            }
            Shape::Convex { points, radius, .. } => Matter::solid(points, *radius),
            Shape::Mesh(_) | Shape::Heights(_) | Shape::Compound(_) => None,
        };
        matter.or_else(|| Matter::block(bounds(shape)))?.mass()
    }

    /// The same thing made of something else, so that it has another mass.
    #[must_use]
    pub fn weighing(self, kilograms: f32) -> Self {
        let inertia = self.inertia.map(|inertia| inertia * (kilograms / self.kilograms));
        Self { kilograms, inertia, ..self }
    }
}

impl Matter {
    const NOTHING: Self = Self { kilograms: 0.0, places: DVec3::ZERO, squares: DMat3::ZERO };

    /// A ball. Like all others, it is nothing if there is no room in it.
    fn ball(center: DVec3, radius: f64) -> Option<Self> {
        let spread = DMat3::from_diagonal(DVec3::splat(radius * radius / 5.0));
        Self::new(4.0 / 3.0 * PI * radius.powi(3), center, spread)
    }

    /// Everything within a radius of a line: a cylinder, and half a ball at each end.
    fn capsule([start, end]: [DVec3; 2], radius: f64) -> Option<Self> {
        let axis = (end - start).normalize_or(DVec3::Z);
        let half = (end - start).length() * 0.5;
        let square = radius * radius;
        let center = (start + end) * 0.5;
        let round = |kilograms, along: f64, across: f64| {
            let spread = DMat3::from_diagonal(DVec3::splat(across)) + outer(axis) * (along - across);
            Self::new(kilograms, center, spread)
        };
        // The middle of half a ball is 3/8 of the radius away from its flat side.
        let ends =
            round(4.0 / 3.0 * PI * square * radius, half * half + 0.75 * half * radius + square / 5.0, square / 5.0)?;
        let cylinder = round(2.0 * PI * square * half, half * half / 3.0, square / 4.0);
        Some(cylinder.map_or(ends, |cylinder| cylinder + ends))
    }

    /// A block along the axes.
    fn block(bounds: Bounds) -> Option<Self> {
        /// Half the size of what is flat.
        const THINNEST: f64 = 4.0 * f32::EPSILON as f64;
        if bounds.is_empty() {
            return None;
        }
        let half = meters(bounds.half_size());
        let half = DVec3::select(half.cmpeq(DVec3::ZERO), DVec3::splat(THINNEST), half);
        Self::new(8.0 * half.element_product(), meters(bounds.center()), DMat3::from_diagonal(half * half / 3.0))
    }

    /// Everything around some points, with its sides moved out by a radius.
    fn solid(points: &[Vec3], radius: f32) -> Option<Self> {
        match *points {
            [] => None,
            [center] => Self::ball(meters(center), length(radius)),
            [start, end] => Self::capsule([start, end].map(meters), length(radius)),
            [a, b, c] => Self::plate([a, b, c].map(meters), plate_thickness(radius)),
            _ => match Polyhedron::around(points) {
                Some(solid) if radius > 0.0 => Self::within(&solid.grown(radius)?),
                Some(solid) => Self::within(&solid),
                None => Self::polygon(points, radius),
            },
        }
    }

    /// A flat shape, as a fan of triangles in the order of its corners.
    fn polygon(corners: &[Vec3], radius: f32) -> Option<Self> {
        let corners: Vec<_> = corners.iter().copied().map(meters).collect();
        let middle = corners.iter().sum::<DVec3>() / corners.len() as f64;
        let next = corners.iter().cycle().skip(1);
        corners.iter().zip(next).map(|(&a, &b)| Self::plate([middle, a, b], plate_thickness(radius))).sum()
    }

    /// A triangle with a thickness, half of it on each side.
    fn plate(corners: [DVec3; 3], thickness: f64) -> Option<Self> {
        let [a, b, c] = corners;
        let normal = (b - a).cross(c - a);
        let center = (a + b + c) / 3.0;
        let flat: DMat3 = corners.iter().map(|&corner| outer(corner - center)).fold(DMat3::ZERO, Add::add);
        let spread = flat * (1.0 / 12.0) + outer(normal.normalize_or_zero()) * (thickness * thickness / 12.0);
        Self::new(normal.length() * 0.5 * thickness, center, spread)
    }

    /// Everything within a polyhedron: the sum of a tetrahedron from the middle to each triangle.
    fn within(solid: &Polyhedron) -> Option<Self> {
        /// The original does not trust the numbers of anything smaller, which is some centimeters large.
        const SMALLEST_VOLUME: f64 = f32::EPSILON as f64;
        const SMALLEST_SQUARE: f64 = f32::EPSILON as f64 / 60.0;

        let (count, sum) =
            solid.corners().fold((0.0, DVec3::ZERO), |(count, sum), corner| (count + 1.0, sum + meters(corner)));
        let middle = sum / count;
        let tetrahedron = |corners: [DVec3; 3]| {
            let [a, b, c] = corners.map(|corner| corner / f64::from(METER) - middle);
            let kilograms = a.dot(b.cross(c)) / 6.0;
            let sum = a + b + c;
            let squares = (outer(sum) + outer(a) + outer(b) + outer(c)) * (kilograms / 20.0);
            Self { kilograms, places: sum * (kilograms / 4.0), squares }
        };
        let all: Self = solid.triangles().map(tetrahedron).sum();
        let smallest = diagonal(&all.squares).min_element();
        if all.kilograms <= SMALLEST_VOLUME || smallest <= SMALLEST_SQUARE {
            return None;
        }
        let center = all.places / all.kilograms;
        Self::new(all.kilograms, middle + center, all.squares * all.kilograms.recip() - outer(center))
    }

    /// Something with a mass around a center. `spread` is the average product of each place with itself, as seen from
    /// the center.
    fn new(kilograms: f64, center: DVec3, spread: DMat3) -> Option<Self> {
        let squares = (spread + outer(center)) * kilograms;
        (kilograms > 0.0).then_some(Self { kilograms, places: center * kilograms, squares })
    }

    /// How heavy it is and how hard to turn, or nothing if there is nothing.
    pub(crate) fn weight(&self) -> Option<Weight> {
        if self.kilograms == 0.0 {
            return None;
        }
        let center = self.places / self.kilograms;
        let squares = self.squares - outer(center) * self.kilograms;
        // Around an axis, what counts is how far things are away along the two others.
        let (inertia, axes) = principal_axes(all_but(squares));
        Some(Weight {
            kilograms: self.kilograms as f32,
            center: center.as_vec3(),
            inertia: inertia.as_vec3(),
            axes: axes.as_quat(),
        })
    }

    /// The same in the units of the game, and as hard to turn as the original says.
    fn mass(&self) -> Option<Mass> {
        /// Everything is harder to turn than it should be by this factor, unless a file says something else.
        const HARDER_TO_TURN: f32 = 1.5;

        let Weight { kilograms, center, inertia, axes } = self.weight()?;
        let inertia = Some(inertia * HARDER_TO_TURN * METER * METER);
        Some(Mass { kilograms, center: center * METER, inertia, axes })
    }
}

/// What has such a weight.
impl From<&Weight> for Matter {
    fn from(weight: &Weight) -> Self {
        let (kilograms, center) = (f64::from(weight.kilograms), weight.center.as_dvec3());
        let axes = DMat3::from_quat(weight.axes.as_dquat());
        let inertia = axes * DMat3::from_diagonal(weight.inertia.as_dvec3()) * axes.transpose();
        // The sum of both is twice the sum of all squares.
        let squares = all_but(inertia) - DMat3::from_diagonal(DVec3::splat(diagonal(&inertia).element_sum() * 0.5));
        Self { kilograms, places: center * kilograms, squares: squares + outer(center) * kilograms }
    }
}

impl Add for Matter {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            kilograms: self.kilograms + other.kilograms,
            places: self.places + other.places,
            squares: self.squares + other.squares,
        }
    }
}

impl Sum for Matter {
    fn sum<I: Iterator<Item = Self>>(all: I) -> Self {
        all.fold(Self::NOTHING, Add::add)
    }
}

/// The box around a shape. For a mesh that is part of another shape, it is that around its own box, as in the original.
fn bounds(shape: &Shape) -> Bounds {
    let of_part = |part: &Part| match &*part.shape {
        mesh @ Shape::Mesh(_) if part.place.rotation != Mat3::IDENTITY => {
            let inner = bounds(mesh);
            if inner.is_empty() {
                inner
            } else {
                Bounds::around(inner.corners().map(|corner| part.place.point(corner)))
            }
        }
        solid => solid_bounds(solid, &part.place),
    };
    match shape {
        Shape::Compound(parts) => parts.iter().map(of_part).fold(Bounds::EMPTY, Bounds::with),
        _ => solid_bounds(shape, &Transform::IDENTITY),
    }
}

/// The smallest box around all pieces of a shape at a place.
fn solid_bounds(shape: &Shape, place: &Transform) -> Bounds {
    let mut bounds = Bounds::EMPTY;
    Form::each_solid(shape, place, &mut |solid, place| {
        let points = solid.points.iter().map(|&point| place.point(point));
        bounds = bounds.with(Bounds::around(points).grown(solid.radius * place.scale));
    });
    bounds
}

/// How thick something flat is, in meters.
fn plate_thickness(radius: f32) -> f64 {
    const THINNEST: f64 = 0.0001;
    length(radius).max(THINNEST)
}

fn length(length: f32) -> f64 {
    f64::from(length / METER)
}

fn meters(place: Vec3) -> DVec3 {
    place.as_dvec3() / f64::from(METER)
}

/// The products of each two coordinates.
fn outer(vector: DVec3) -> DMat3 {
    DMat3::from_cols(vector * vector.x, vector * vector.y, vector * vector.z)
}

fn diagonal(matrix: &DMat3) -> DVec3 {
    DVec3::new(matrix.x_axis.x, matrix.y_axis.y, matrix.z_axis.z)
}

/// What is left of the sum of the diagonal, along each axis, without a matrix. This makes the inertia of the products of
/// all places.
fn all_but(matrix: DMat3) -> DMat3 {
    DMat3::from_diagonal(DVec3::splat(diagonal(&matrix).element_sum())) - matrix
}

/// The axes around which something with an inertia turns without wobbling, and its inertia around each.
///
/// Turns away the largest number outside of the diagonal, again and again (Jacobi's method). That is how the original
/// does it, so the axes are in the same order.
fn principal_axes(mut tensor: DMat3) -> (DVec3, DQuat) {
    const MOST_TURNS: usize = 10;
    const PAIRS: [(usize, usize); 3] = [(0, 1), (0, 2), (1, 2)];
    /// What is smaller than this part of all numbers counts as nothing. Otherwise errors of rounding decide about the
    /// axes of what is as hard to turn around two of them.
    const SMALLEST: f64 = f32::EPSILON as f64;

    let size = tensor.to_cols_array().iter().map(|part| part * part).sum::<f64>().sqrt();
    let mut axes = DMat3::IDENTITY;
    for _ in 0..MOST_TURNS {
        let off = |(row, column): (usize, usize)| tensor.col(column)[row].abs();
        let largest = PAIRS.into_iter().fold(PAIRS[0], |best, pair| if off(pair) > off(best) { pair } else { best });
        if off(largest) <= SMALLEST * size {
            break;
        }
        let turn = turn_away(&tensor, largest);
        tensor = turn.transpose() * tensor * turn;
        axes *= turn;
    }
    (diagonal(&tensor), DQuat::from_mat3(&axes).normalize())
}

/// The rotation in the plane of two axes after which neither says anything about the other.
fn turn_away(tensor: &DMat3, (first, second): (usize, usize)) -> DMat3 {
    let ratio = (tensor.col(second)[second] - tensor.col(first)[first]) / (2.0 * tensor.col(second)[first]);
    let tangent = (if ratio >= 0.0 { 1.0 } else { -1.0 }) / (ratio.abs() + (1.0 + ratio * ratio).sqrt());
    let cosine = (1.0 + tangent * tangent).sqrt().recip();
    let sine = tangent * cosine;
    let mut turn = DMat3::IDENTITY;
    turn.col_mut(first)[first] = cosine;
    turn.col_mut(second)[second] = cosine;
    turn.col_mut(second)[first] = sine;
    turn.col_mut(first)[second] = -sine;
    turn
}

#[cfg(test)]
mod tests {
    use std::{f32::consts::PI, sync::Arc};

    use glam::Quat;

    use super::*;
    use crate::shape::Mesh;

    /// Compares with a mass in meters. Solids have their points on a grid, so the last digits differ.
    fn assert_is(mass: Mass, kilograms: f32, center: Vec3, inertia: Vec3) {
        let found = mass.inertia.expect("it follows from the shape") / METER / METER;
        assert!((mass.kilograms / kilograms - 1.0).abs() < 3e-4, "{mass:?}, not {kilograms} kg");
        assert!((mass.center / METER).abs_diff_eq(center, 1e-4), "{mass:?}, not {center}");
        assert!((found / inertia).abs_diff_eq(Vec3::ONE, 3e-4), "{found}, not {inertia}");
    }

    fn of(shape: &Shape) -> Mass {
        Mass::of(shape).expect("it is not empty")
    }

    #[test]
    fn a_ball_has_two_fifths_of_its_square() {
        let ball = Shape::Sphere { center: Vec3::new(1.0, 2.0, 3.0) * METER, radius: 2.0 * METER };
        let kilograms = 32.0 / 3.0 * PI;
        assert_is(of(&ball), kilograms, Vec3::new(1.0, 2.0, 3.0), Vec3::splat(0.4 * 4.0 * 1.5 * kilograms));
    }

    #[test]
    fn a_block_has_a_twelfth_of_its_squares() {
        // 2 * 4 * 6 meters with the radius.
        let Shape::Convex { mut points, sides, .. } = Shape::block(Vec3::new(0.5, 1.5, 2.5) * METER) else {
            panic!("no block")
        };
        let radius = 0.5 * METER;
        let inertia = Vec3::new(16.0 + 36.0, 4.0 + 36.0, 4.0 + 16.0) * (48.0 / 12.0 * 1.5);
        assert_is(
            of(&Shape::Convex { points: points.clone(), sides: sides.clone(), corners: Vec::new(), radius }),
            48.0,
            Vec3::ZERO,
            inertia,
        );

        // Turned and moved, it has the same inertia around its own axes.
        let turn = Quat::from_scaled_axis(Vec3::new(0.1, 0.2, 0.3));
        for point in &mut points {
            *point = turn * *point + Vec3::X * METER;
        }
        let turned = of(&Shape::Convex { points, sides, corners: Vec::new(), radius });
        assert_is(turned, 48.0, Vec3::X, inertia);
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            assert!((turned.axes * axis).dot(turn * axis).abs() > 0.9999, "{turned:?}");
        }
    }

    #[test]
    fn a_capsule_is_a_cylinder_and_a_ball() {
        let ends = [Vec3::ZERO, Vec3::Z * 3.0 * METER];
        // The thin block inside does not count.
        let radius = METER / Shape::ROUND_PART_OF_CAPSULE;
        let capsule = of(&Shape::Capsule { ends, radius });
        // The cylinder has 3 pi kg and the ball 4/3 pi kg. Half a ball has its middle 3/8 m above its flat side.
        let (cylinder, ball) = (3.0 * PI, 4.0 / 3.0 * PI);
        let along = cylinder * 0.5 + ball * 0.4;
        let across = cylinder * (0.25 + 9.0 / 12.0) + ball * (0.4 + 2.25 + 0.75 * 1.5);
        assert_is(capsule, cylinder + ball, Vec3::Z * 1.5, Vec3::new(across, across, along) * 1.5);

        // Without a length, it is a ball. A solid with the same two points is a capsule.
        let short = of(&Shape::Capsule { ends: [Vec3::ONE; 2], radius });
        assert_eq!(short, of(&Shape::Sphere { center: Vec3::ONE, radius: METER }));
        let points = Shape::Convex { points: ends.to_vec(), sides: Vec::new(), corners: Vec::new(), radius: METER };
        assert_eq!(of(&points), capsule);
    }

    #[test]
    fn a_plate_is_as_thick_as_its_radius() {
        // A square of 2 m in two triangles, 0.1 m thick, and the same with a corner more in the middle of an edge.
        let corners = [Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 0.0)];
        let (last, middle) = (Vec3::new(-1.0, 1.0, 0.0), Vec3::new(0.0, 1.0, 0.0));
        for more in [&[last][..], &[middle, last]] {
            let points = corners.iter().chain(more).map(|&corner| corner * METER).collect();
            let inertia = Vec3::new(4.01, 4.01, 8.0) * (0.4 / 12.0 * 1.5);
            let plate = of(&Shape::Convex { points, sides: Vec::new(), corners: Vec::new(), radius: 0.1 * METER });
            assert_is(plate, 0.4, Vec3::ZERO, inertia);
        }
    }

    #[test]
    fn what_has_parts_counts_as_a_block() {
        // 1 * 3 * 5 meters, and a radius that makes it 2 * 4 * 6.
        let corners = [Vec3::ZERO, Vec3::X, Vec3::new(0.0, 3.0, 5.0)].map(|corner| corner * METER);
        let triangle = crate::shape::Triangle { corners: [0, 1, 2], material: 0 };
        let mesh = Mesh { points: corners.to_vec(), triangles: vec![triangle], radius: 0.5 * METER, ..Mesh::default() };
        let inertia = Vec3::new(52.0, 40.0, 20.0) * (48.0 / 12.0 * 1.5);
        assert_is(of(&Shape::Mesh(mesh)), 48.0, Vec3::new(0.5, 1.5, 2.5), inertia);
        assert_eq!(Mass::of(&Shape::Mesh(Mesh::default())), None);
        assert_eq!(
            Mass::of(&Shape::Convex { points: Vec::new(), sides: Vec::new(), corners: Vec::new(), radius: 1.0 }),
            None
        );
    }

    #[test]
    fn turned_meshes_bring_their_boxes() {
        // The box is 2 * 2 * 1 meters. Turned by an eighth, it needs 8 square meters of ground.
        let corners = [Vec3::ZERO, Vec3::X * 2.0, Vec3::new(0.0, 2.0, 1.0)].map(|corner| corner * METER);
        let triangle = crate::shape::Triangle { corners: [0, 1, 2], material: 0 };
        let mesh = Mesh { points: corners.to_vec(), triangles: vec![triangle], ..Mesh::default() };
        let place = Transform { rotation: Mat3::from_rotation_z(PI * 0.25), ..Transform::IDENTITY };
        let part = Part { shape: Arc::new(Shape::Mesh(mesh)), place, material: 0 };
        let center = Vec3::new(0.0, 2.0_f32.sqrt(), 0.5);
        assert_is(of(&Shape::Compound(vec![part])), 8.0, center, Vec3::new(9.0, 9.0, 16.0) * (8.0 / 12.0 * 1.5));
    }

    /// The original does not trust its own sums for them.
    #[test]
    fn tiny_solids_count_as_blocks() {
        let pyramid = |size: f32| {
            let points = [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z].map(|corner| corner * size * METER);
            of(&Shape::Convex { points: points.to_vec(), sides: Vec::new(), corners: Vec::new(), radius: 0.0 })
        };
        assert!((pyramid(1.0).kilograms - 1.0 / 6.0).abs() < 1e-4);
        assert_is(pyramid(0.01), 1e-6, Vec3::splat(0.005), Vec3::splat(1e-10 / 6.0 * 1.5));
    }

    #[test]
    fn heavier_things_are_harder_to_turn() {
        let ball = of(&Shape::Sphere { center: Vec3::X, radius: METER });
        let heavy = ball.weighing(ball.kilograms * 3.0);
        assert_eq!((heavy.kilograms, heavy.center), (ball.kilograms * 3.0, Vec3::X));
        assert_eq!(heavy.inertia, ball.inertia.map(|inertia| inertia * 3.0));
    }
}
