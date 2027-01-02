//! Rotations, worked out in the order of the original.
//!
//! Any order is as exact as the others, but the last digits differ. Where two flat sides lie on each other, those of the
//! places of both bodies decide which corner counts as the nearest one. That corner comes first in the solver, and so
//! they have to be the original's.

use glam::{Mat3, Quat, Vec3};

/// One rotation after another: `second` happens first.
pub fn product(first: Quat, second: Quat) -> Quat {
    let (one, other) = (first.xyz(), second.xyz());
    let axis = one.cross(other) + other * first.w + one * second.w;
    Quat::from_vec4(axis.extend(first.w * second.w - one.dot(other)))
}

/// A rotation after the opposite of another one, which has to have the length 1.
pub fn product_with_inverse(first: Quat, second: Quat) -> Quat {
    let (one, other) = (first.xyz(), second.xyz());
    let axis = other.cross(one) - other * first.w + one * second.w;
    Quat::from_vec4(axis.extend(first.dot(second)))
}

/// The opposite of a rotation, which has to have the length 1, after another one.
pub fn inverse_product(first: Quat, second: Quat) -> Quat {
    let (one, other) = (first.xyz(), second.xyz());
    let axis = other.cross(one) + other * first.w - one * second.w;
    Quat::from_vec4(axis.extend(first.dot(second)))
}

/// The same rotation with the length 1. [`Quat::normalize`] divides, and this multiplies.
pub fn unit(rotation: Quat) -> Quat {
    rotation * rotation.length().recip()
}

/// The same as [`unit`] for something whose length is about 1, with the fast root of the original.
///
/// A processor first guesses the root to 12 bits, and one step of Newton's method makes the result from that. Near 1 the
/// guess is always the same, so the result is not off by chance: many rotations become a ten-millionth too short. Bodies
/// that are put somewhere are a little distorted by that, and it decides which of two corners of them is the nearer one.
pub fn about_unit(rotation: Quat) -> Quat {
    /// How far the guess is off, and how near to 1 it is the same.
    const OFF: f32 = 1.0 / 4096.0;
    const NEAR: f32 = 1.0 / 2048.0;

    let squared = rotation.length_squared();
    if (squared - 1.0).abs() > NEAR {
        return unit(rotation);
    }
    let guess = if squared < 1.0 { 1.0 + OFF } else { 1.0 - OFF };
    rotation * (0.5 * guess * (3.0 - squared * guess * guess))
}

/// The same rotation as three axes.
pub fn matrix(rotation: Quat) -> Mat3 {
    let [x, y, z, w] = rotation.to_array();
    let [x2, y2, z2] = [x, y, z].map(|part| part + part);
    let (xx, yy, zz) = (x * x2, y * y2, z * z2);
    let (xy, xz, yz) = (x * y2, x * z2, y * z2);
    let (wx, wy, wz) = (w * x2, w * y2, w * z2);
    Mat3::from_cols(
        Vec3::new(1.0 - zz - yy, xy + wz, xz - wy),
        Vec3::new(xy - wz, 1.0 - zz - xx, yz + wx),
        Vec3::new(xz + wy, yz - wx, 1.0 - xx - yy),
    )
}

/// A rotation from its three axes.
pub fn from_matrix(axes: &Mat3) -> Quat {
    let axes = axes.to_cols_array_2d();
    // The largest of the four numbers is worked out first, as the others are divided by it.
    let sum = axes[0][0] + axes[1][1] + axes[2][2];
    if sum > 0.0 {
        let size = (sum + 1.0).sqrt();
        let part = 0.5 / size;
        let twist = |one: usize, other: usize| (axes[one][other] - axes[other][one]) * part;
        return Quat::from_xyzw(twist(1, 2), twist(2, 0), twist(0, 1), 0.5 * size);
    }
    let mut first = usize::from(axes[1][1] > axes[0][0]);
    if axes[2][2] > axes[first][first] {
        first = 2;
    }
    let (second, third) = ((first + 1) % 3, (first + 2) % 3);
    let size = (axes[first][first] - (axes[second][second] + axes[third][third]) + 1.0).sqrt();
    let part = 0.5 / size;
    let mut parts = [0.0; 4];
    parts[first] = 0.5 * size;
    parts[second] = (axes[first][second] + axes[second][first]) * part;
    parts[third] = (axes[first][third] + axes[third][first]) * part;
    parts[3] = (axes[second][third] - axes[third][second]) * part;
    Quat::from_array(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotations_are_the_usual_ones() {
        let first = Quat::from_scaled_axis(Vec3::new(0.3, -1.2, 2.0));
        let second = Quat::from_scaled_axis(Vec3::new(-2.5, 0.1, 0.7));
        assert!(product(first, second).abs_diff_eq(first * second, 1e-6));
        assert!(product_with_inverse(first, second).abs_diff_eq(first * second.conjugate(), 1e-6));
        assert!(inverse_product(first, second).abs_diff_eq(first.conjugate() * second, 1e-6));
        assert!(unit(first * 3.0).abs_diff_eq(first, 1e-6));
        assert!(matrix(first).abs_diff_eq(Mat3::from_quat(first), 1e-6));
    }

    #[test]
    fn the_fast_root_makes_rotations_shorter() {
        // 0.5 * g * (3 - g * g) for the guess g = 1 - 1/4096 is 1 - 8.9e-8, for which 1 - 2^-24 is the next number.
        assert_eq!(about_unit(Quat::IDENTITY).w, 1.0 - f32::EPSILON / 2.0);
        let long = about_unit(Quat::from_xyzw(0.0, 0.0, 0.0, 1.000_1));
        assert!((long.w - 1.0).abs() < 2e-7, "{long}");
        // What is farther from 1 gets the exact one.
        assert_eq!(about_unit(Quat::from_xyzw(0.0, 3.0, 0.0, 0.0)), Quat::from_xyzw(0.0, 1.0, 0.0, 0.0));
    }

    #[test]
    fn axes_become_the_same_rotation_again() {
        // Each of the four numbers is the largest once.
        for axis in [Vec3::new(3.0, 0.2, -0.1), Vec3::new(0.3, -3.0, 0.2), Vec3::new(0.1, 0.4, 3.1), Vec3::splat(0.2)] {
            let rotation = Quat::from_scaled_axis(axis);
            let found = from_matrix(&Mat3::from_quat(rotation));
            assert!(found.dot(rotation).abs() > 1.0 - 1e-6, "{found} {rotation}");
        }
    }
}
