//! Areas that nobody sees, such as those that notice who is in them.

use f4_core::settings::settings;
use f4_forms::placed::{Shape, ShapeKind};
use glam::Vec3;

settings! {
    /// How areas are made.
    pub struct Areas {
        /// How far a line reaches to its sides.
        line_width: f32 = Ini("fLinePrimitiveWidth:Display", 8.0),
    }
}

impl Areas {
    /// Whether a point is in an area. It is given from the middle of the area, and turned back by its angles.
    ///
    /// Something that has the form of an egg counts as a ball that is as wide as the egg along its x axis.
    pub fn contains(&self, area: &Shape, point: Vec3) -> bool {
        const PLANE_WIDTH: f32 = 1.0;
        let size = area.size.abs();
        let reach = match area.kind {
            ShapeKind::Sphere | ShapeKind::Ellipsoid => return size.x * size.x > point.length_squared(),
            ShapeKind::Box => size,
            ShapeKind::Plane => Vec3 { y: PLANE_WIDTH, ..area.size },
            ShapeKind::Line => Vec3 { x: size.x, y: self.line_width.abs(), z: self.line_width.abs() },
        };
        point.cmpge(-reach).all() && point.cmple(reach).all()
    }
}
