//! The bones of the one followed that the camera looks at.

use f4_core::maths::Transform;
use glam::{Mat3, Vec3};

/// The bones that matter for the camera, as the animation has put them in this frame.
///
/// Places are within the bone that they hang on, if nothing else is said.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bones {
    /// The one for the camera, in the body that others see.
    pub camera: Option<Transform>,
    /// The one that the camera looks at, `CamTarget`.
    pub target: Option<Target>,
    /// What an animation wants the camera to do, `CameraControl`, in the body that others see.
    pub control: Option<Control>,
    /// The one that moves the camera while [`Camera::start_animation`](super::Camera::start_animation) says so.
    pub animated: Option<Transform>,
}

/// The bone that the camera looks at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    /// Where it is within its parent.
    pub place: Transform,
    /// Where the parent of its parent is in the world. The camera decides how the parent itself is turned.
    pub base: Transform,
}

impl Target {
    /// Where it is in the world if its parent is turned and moved like this.
    pub(super) fn at(&self, rotation: Mat3, translation: Vec3) -> Vec3 {
        (self.base * Transform { rotation, translation, scale: 1.0 }).point(self.place.translation)
    }
}

/// What an animation wants the camera to do.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Control {
    /// The number of a change of the whole picture, among the records `Animation_00` and so on.
    pub picture: u16,
    /// How strong that is.
    pub strength: f32,
    /// By how many degrees more the camera sees.
    pub width: f32,
}

#[cfg(test)]
mod tests {
    use f4_core::maths::Transform;
    use glam::{Mat3, Vec3};

    use super::Target;

    #[test]
    fn a_target_turns_with_its_parent() {
        let place = Transform { translation: Vec3::X, ..Transform::IDENTITY };
        let target = Target { place, base: Transform { translation: Vec3::Z * 100.0, ..Transform::IDENTITY } };
        let quarter = Mat3::from_rotation_z(std::f32::consts::FRAC_PI_2);
        assert!(target.at(quarter, Vec3::X).abs_diff_eq(Vec3::new(1.0, 1.0, 100.0), 1e-4));
    }
}
