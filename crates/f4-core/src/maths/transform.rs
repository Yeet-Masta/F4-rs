//! Where an object is, how it is turned, and its scale.

use std::ops::Mul;

use glam::{Mat3, Vec3};

use super::inverse;

/// Scales a point, then turns it, then moves it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    /// How the object is turned.
    pub rotation: Mat3,
    /// Where its origin is.
    pub translation: Vec3,
    /// Its size compared with the model.
    pub scale: f32,
}

impl Transform {
    /// Leaves everything where it is.
    pub const IDENTITY: Self = Self { rotation: Mat3::IDENTITY, translation: Vec3::ZERO, scale: 1.0 };

    /// Where a point of the object is in the space around it.
    pub fn point(&self, point: Vec3) -> Vec3 {
        self.rotation * point * self.scale + self.translation
    }

    /// The transform back.
    #[must_use]
    pub fn inverse(&self) -> Self {
        self.back_with(self.rotation.transpose())
    }

    /// The transform back if `rotation` also stretches or skews, or nothing if it makes things flat.
    pub fn inverse_of_stretched(&self) -> Option<Self> {
        inverse(&self.rotation).map(|rotation| self.back_with(rotation))
    }

    fn back_with(&self, rotation: Mat3) -> Self {
        let scale = 1.0 / self.scale;
        Self { rotation, translation: rotation * -self.translation * scale, scale }
    }

    /// Whether this leaves everything where it is, up to a scale within 0.0001 of 1.
    pub fn is_identity(&self) -> bool {
        self.rotation == Mat3::IDENTITY && self.translation == Vec3::ZERO && (self.scale - 1.0).abs() <= 0.0001
    }
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// `parent * child` is where the child of an object is in the space around the object.
impl Mul for Transform {
    type Output = Self;

    fn mul(self, child: Self) -> Self {
        Self {
            rotation: self.rotation * child.rotation,
            translation: self.point(child.translation),
            scale: self.scale * child.scale,
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::{Mat3, Vec3};

    use super::Transform;

    #[test]
    fn a_child_moves_with_its_parent() {
        let parent = Transform { rotation: Mat3::from_rotation_z(1.0), translation: Vec3::X, scale: 2.0 };
        let child = Transform { rotation: Mat3::from_rotation_x(0.5), translation: Vec3::Y, scale: 3.0 };
        let point = Vec3::new(1.0, 2.0, 3.0);
        assert!((parent * child).point(point).abs_diff_eq(parent.point(child.point(point)), 1e-5));
    }

    #[test]
    fn inverses_undo() {
        let transform = Transform { rotation: Mat3::from_rotation_z(1.0), translation: Vec3::X, scale: 2.0 };
        let point = Vec3::new(1.0, 2.0, 3.0);
        assert!(transform.inverse().point(transform.point(point)).abs_diff_eq(point, 1e-6));
        let stretched = Transform { rotation: Mat3::from_diagonal(Vec3::new(1.0, 2.0, 3.0)), ..transform };
        assert!(stretched.inverse_of_stretched().unwrap().point(stretched.point(point)).abs_diff_eq(point, 1e-6));
        let flat = Transform { rotation: Mat3::ZERO, ..transform };
        assert_eq!(flat.inverse_of_stretched(), None);
    }
}
