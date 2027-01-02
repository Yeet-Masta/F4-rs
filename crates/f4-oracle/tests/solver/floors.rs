//! Both worlds with a level floor, and things on it.

use f4_oracle::game::Game;
use f4_physics::{METER, Pose, Shape};
use glam::{Mat3, Quat, Vec3};

use crate::{
    both::{Both, Sample},
    worlds,
};

/// The corners of a triangle of a mesh in meters, as its body is turned in the file.
fn triangles(sample: &Sample) -> impl Iterator<Item = [Vec3; 3]> {
    let body = &sample.ours.bodies[0];
    let triangles = if let Shape::Mesh(mesh) = &*body.shape { &mesh.triangles[..] } else { &[] };
    triangles.iter().map(|triangle| {
        let Shape::Mesh(mesh) = &*body.shape else { unreachable!() };
        triangle.corners.map(|corner| body.pose.rotation * mesh.points[corner as usize] / METER)
    })
}

/// The mesh with the largest level triangle, and its middle.
pub fn floor(samples: &[Sample]) -> (&Sample, Vec3) {
    let level = |sample| {
        let all = triangles(sample).map(move |[one, two, three]| {
            let normal = (two - one).cross(three - one);
            let size = if normal.normalize().z > 0.9999 { normal.length() } else { 0.0 };
            (size, sample, (one + two + three) / 3.0)
        });
        all.max_by(|one, other| one.0.total_cmp(&other.0))
    };
    let (_, sample, middle) = samples.iter().filter_map(level).max_by(|one, other| one.0.total_cmp(&other.0)).unwrap();
    (sample, middle)
}

/// How long the sides of a block are, in meters, if something is one that is not too long or flat.
fn sides(sample: &Sample) -> Option<Vec3> {
    let Shape::Convex { points, sides, radius, .. } = &*sample.ours.bodies[0].shape else { return None };
    if (points.len(), sides.len()) != (8, 6) {
        return None;
    }
    let ends = [Vec3::min, Vec3::max].map(|end| points.iter().copied().reduce(end).unwrap());
    let size = (ends[1] - ends[0] + 2.0 * radius) / METER;
    (size.max_element() < 3.0 * size.min_element()).then_some(size)
}

/// The largest block of some things.
pub fn block(samples: &[Sample]) -> (&Sample, Vec3) {
    let blocks = samples.iter().filter_map(|sample| Some((sample, sides(sample)?)));
    blocks.max_by(|one, other| one.1.element_product().total_cmp(&other.1.element_product())).unwrap()
}

/// Both worlds with a floor, whose middle is at the origin. It is turned around x.
pub fn on_floor<'a>(game: &'a Game, floors: &'a [Sample], slope: f32) -> Both<'a> {
    let (floor, middle) = floor(floors);
    let mut both = worlds::both(game);
    let rotation = Quat::from_rotation_x(slope);
    both.add(floor, Pose { position: rotation * -middle * METER, rotation });
    both
}

/// Adds something whose center is at a place, in meters.
pub fn add<'a>(both: &mut Both<'a>, sample: &'a Sample, center: Vec3, rotation: Quat) {
    let own = sample.ours.bodies[0].pose;
    let middle = match &*sample.ours.bodies[0].shape {
        Shape::Convex { points, .. } => points.iter().sum::<Vec3>() / points.len() as f32,
        Shape::Sphere { center, .. } => *center,
        _ => Vec3::ZERO,
    };
    let middle = own.position + Mat3::from_quat(own.rotation) * middle;
    both.add(sample, Pose { position: center * METER - rotation * middle, rotation });
}
