//! Matrices for shaders that nothing in the game makes this way, but plugins may.

use f4_core::maths::Transform;
use glam::{Mat4, Vec3};

/// From a thing to the world, with the camera in the middle of the world.
pub fn from_thing(place: &Transform, camera: Vec3) -> Mat4 {
    let [x, y, z] = [place.rotation.x_axis, place.rotation.y_axis, place.rotation.z_axis];
    Mat4::from_cols(
        (x * place.scale).extend(0.0),
        (y * place.scale).extend(0.0),
        (z * place.scale).extend(0.0),
        (place.translation - camera).extend(1.0),
    )
}

/// From the world to a thing.
pub fn to_thing(place: &Transform) -> Mat4 {
    from_thing(&place.inverse(), Vec3::ZERO)
}

/// From the world to a thing that bones move. Its corners are in the world already, with the camera in the middle.
pub fn to_thing_with_bones(camera: Vec3) -> Mat4 {
    Mat4::from_translation(-camera)
}
