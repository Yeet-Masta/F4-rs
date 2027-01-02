//! Meshes that bend with the land below them, such as a crack that runs along the ground.

use f4_core::maths::{self, Transform, rotation};
use glam::{Mat3, Vec3};

/// How a bone of such a mesh is moved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    /// How far it is lifted, on top of where the animation has it.
    pub lift: f32,
    /// How it is turned.
    pub rotation: Mat3,
}

impl Bend {
    /// For a bone above land of this height, where the triangle of the land faces this way.
    pub fn new(mesh: &Transform, land_height: f32, land_normal: Vec3) -> Self {
        let normal = mesh.rotation.transpose() * land_normal;
        let axis = maths::direction(normal.cross(Vec3::Z));
        let angle = normal.z.clamp(-1.0, 1.0).acos();
        let rotation = if axis == Vec3::ZERO { Mat3::IDENTITY } else { rotation::from_axis(axis, angle) };
        Self { lift: land_height - mesh.translation.z, rotation }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bones_stand_on_the_slope() {
        let mesh = Transform { translation: Vec3::Z * 10.0, ..Transform::IDENTITY };
        let normal = Vec3::new(0.6, 0.0, 0.8);
        let bend = Bend::new(&mesh, 12.0, normal);
        assert_eq!(bend.lift, 2.0);
        assert!((bend.rotation * Vec3::Z).distance(normal) < 1e-6, "{}", bend.rotation * Vec3::Z);
        assert_eq!(Bend::new(&mesh, 10.0, Vec3::Z), Bend { lift: 0.0, rotation: Mat3::IDENTITY });
    }
}
