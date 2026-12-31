//! Directions, rotations, transforms and simple shapes, with the vectors and matrices of `glam`.
//!
//! The world's x axis points east, y north and z up. Angles are in radians and turn **clockwise**
//! for a viewer whom the axis points at, so that an angle about z is a compass heading. That is the
//! opposite of `glam` and of the game's own quaternions: go through [`rotation`] for anything that
//! has angles.

pub mod rotation;
pub mod shapes;
pub mod transform;

use std::f32::consts::{PI, TAU};

use glam::{Mat3, Vec3};

pub use self::{
    rotation::AngleOrder,
    shapes::{Contact, Frustum, Plane, Side, Sphere},
    transform::Transform,
};

/// The unit vector in the direction of `vector`, or zero if that is shorter than a millionth.
pub fn direction(vector: Vec3) -> Vec3 {
    let length = vector.length();
    if length > 1e-6 { vector * (1.0 / length) } else { Vec3::ZERO }
}

/// Compass heading of a vector, from 0 for north to just below a full turn. A vector that points
/// straight up or down, or nowhere, has none.
pub fn heading(vector: Vec3) -> Option<f32> {
    raw_heading(vector).map(|heading| if heading < 0.0 { heading + TAU } else { heading })
}

/// Like [`heading`], but north-west is negative: from a quarter turn before north to a quarter turn
/// before the next. Some of the game's code goes on with these.
pub fn raw_heading(vector: Vec3) -> Option<f32> {
    match (vector.x, vector.y) {
        (0.0, 0.0) => None,
        (east, 0.0) => Some(if east > 0.0 { PI / 2.0 } else { 1.5 * PI }),
        (east, north) if north < 0.0 => Some((east / north).atan() + PI),
        (east, north) => Some((east / north).atan()),
    }
}

/// Whether a position can be used: `f32::MAX` stands for a missing one.
pub fn is_position(vector: Vec3) -> bool {
    vector.is_finite() && vector.cmpne(Vec3::MAX).all()
}

/// The inverse of any matrix, unless it is flat or nearly so.
pub fn inverse(matrix: &Mat3) -> Option<Mat3> {
    (matrix.determinant().abs() > 1e-6).then(|| matrix.inverse())
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use glam::{Mat3, Vec3};

    use super::{direction, heading, inverse, is_position};

    #[test]
    fn headings_are_those_of_a_compass() {
        assert_eq!([Vec3::Y, Vec3::X, -Vec3::Y, -Vec3::X].map(heading), [0.0, FRAC_PI_2, PI, 1.5 * PI].map(Some));
        assert_eq!(heading(Vec3::Z), None);
    }

    #[test]
    fn degenerate_input() {
        assert_eq!(direction(Vec3::X * 1e-7), Vec3::ZERO);
        assert!(is_position(Vec3::ZERO) && !is_position(Vec3::new(0.0, f32::MAX, 0.0)));
        assert_eq!(inverse(&Mat3::from_diagonal(Vec3::new(1.0, 1.0, 0.0))), None);
        assert_eq!(inverse(&Mat3::from_diagonal(Vec3::splat(2.0))), Some(Mat3::from_diagonal(Vec3::splat(0.5))));
    }
}
