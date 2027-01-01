//! How large the shapes of triggers are, and what is in them.

use f4_forms::placed::{Shape, ShapeKind};
use glam::Vec3;

/// How far a [`Shape`] reaches from its middle, before it is turned and scaled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Bounds {
    /// Half of its size.
    half: Vec3,
    is_ball: bool,
}

impl Bounds {
    /// Half of the thickness that lines have.
    const LINE: f32 = 8.0;
    /// Half of the thickness that planes have.
    const PLANE: f32 = 1.0;

    pub(super) fn new(shape: &Shape) -> Self {
        let size = shape.size.abs();
        // Only a plane can have a side below 0, and then nothing is in it.
        let half = match shape.kind {
            ShapeKind::Box | ShapeKind::Ellipsoid => size,
            ShapeKind::Sphere => Vec3::splat(size.x),
            ShapeKind::Plane => shape.size.with_y(Self::PLANE),
            ShapeKind::Line => Vec3::new(size.x, Self::LINE, Self::LINE),
        };
        Self { half, is_ball: matches!(shape.kind, ShapeKind::Sphere | ShapeKind::Ellipsoid) }
    }

    /// Whether a point is inside. The edge belongs to shapes with corners, but not to round ones.
    ///
    /// The original takes an ellipsoid for a ball with its first radius.
    pub(super) fn contains(&self, point: Vec3) -> bool {
        if self.is_ball {
            self.half.x * self.half.x > point.length_squared()
        } else {
            point.abs().cmple(self.half).all()
        }
    }

    /// The smaller one of both directions along the ground.
    pub(super) fn radius(&self) -> f32 {
        self.half.x.min(self.half.y)
    }

    /// The radius of a ball around all of it.
    pub(super) fn outer_radius(&self) -> f32 {
        self.half.length()
    }

    pub(super) fn height(&self) -> f32 {
        self.half.z * 2.0
    }

    /// The middle of its bottom.
    pub(super) fn bottom(&self) -> Vec3 {
        Vec3::new(0.0, 0.0, -self.half.z)
    }
}
