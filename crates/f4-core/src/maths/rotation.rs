//! Rotations from and to angles, and smooth curves through rotations.

use glam::{EulerRot, Mat3, Quat, Vec3};

/// Order in which an object turns about its own axes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AngleOrder {
    /// About x, then y, then z.
    Xyz,
    /// About x, then z, then y.
    Xzy,
    /// About z, then x, then y.
    Zxy,
    /// About z, then y, then x.
    Zyx,
}

/// The rotation by an angle about each axis.
pub fn from_angles(order: AngleOrder, angles: Vec3) -> Mat3 {
    let Vec3 { x, y, z } = -angles;
    match order {
        AngleOrder::Xyz => Mat3::from_euler(EulerRot::XYZ, x, y, z),
        AngleOrder::Xzy => Mat3::from_euler(EulerRot::XZY, x, z, y),
        AngleOrder::Zxy => Mat3::from_euler(EulerRot::ZXY, z, x, y),
        AngleOrder::Zyx => Mat3::from_euler(EulerRot::ZYX, z, y, x),
    }
}

/// The angles about each axis that make up a rotation.
///
/// If the middle one is a quarter turn, the other two turn about the same axis. Then the one that the
/// order names last is 0. (The original game gets the first one wrong in that case, except for
/// [`AngleOrder::Xzy`].)
pub fn to_angles(order: AngleOrder, rotation: &Mat3) -> Vec3 {
    -match order {
        AngleOrder::Xyz => {
            let (x, y, z) = rotation.to_euler(EulerRot::XYZ);
            Vec3 { x, y, z }
        }
        AngleOrder::Xzy => {
            let (x, z, y) = rotation.to_euler(EulerRot::XZY);
            Vec3 { x, y, z }
        }
        AngleOrder::Zxy => {
            let (z, x, y) = rotation.to_euler(EulerRot::ZXY);
            Vec3 { x, y, z }
        }
        AngleOrder::Zyx => {
            let (z, y, x) = rotation.to_euler(EulerRot::ZYX);
            Vec3 { x, y, z }
        }
    }
}

/// The rotation by `angle` about an axis of any length but 0.
pub fn from_axis(axis: Vec3, angle: f32) -> Mat3 {
    Mat3::from_axis_angle(axis.normalize(), -angle)
}

/// The axis and the angle, at most half a turn, of a rotation. No rotation at all has the x axis.
pub fn to_axis(rotation: &Mat3) -> (Vec3, f32) {
    let rotation = Quat::from_mat3(rotation);
    let (axis, angle) = if rotation.w < 0.0 { -rotation } else { rotation }.to_axis_angle();
    if angle == 0.0 { (Vec3::X, 0.0) } else { (-axis, angle) }
}

/// The rotation at `part` of the way from one to another.
///
/// This is the game's fast stand-in for `slerp`: a straight line between the two whose speed is
/// corrected. It is off by up to one degree when they are half a turn apart, and by far less for the
/// small steps of animations. Callers choose the signs so that `start.dot(end)` is not negative;
/// otherwise it goes the long way round.
pub fn blend(start: Quat, end: Quat, part: f32) -> Quat {
    let spread = 1.0 - start.dot(end) * 0.822_796_9;
    let correction = 0.585_492_2 * (spread * spread);
    let part = part * (correction * part * (2.0 * part - 3.0) + 1.0 + correction);
    (start + (end - start) * part).normalize()
}

/// A point on the smooth curve from one rotation to the next. The handles come from [`handle`].
pub fn curve(start: Quat, start_handle: Quat, end_handle: Quat, end: Quat, part: f32) -> Quat {
    blend(blend(start, end, part), blend(start_handle, end_handle, part), 2.0 * part * (1.0 - part))
}

/// The handle that makes a [`curve`] pass smoothly through `here` on its way from the rotation before
/// it to the one after it.
pub fn handle(before: Quat, here: Quat, after: Quat) -> Quat {
    let back = here.conjugate();
    here * Quat::from_scaled_axis(-0.5 * (logarithm(back * before) + logarithm(back * after)))
}

/// The axis of a rotation, as long as half its angle: `Quat::from_scaled_axis` makes the rotation
/// from twice that.
///
/// A quaternion close to -1, which is nearly no rotation, gives about 0 rather than half a turn.
pub fn logarithm(rotation: Quat) -> Vec3 {
    let angle = rotation.w.clamp(-1.0, 1.0).acos();
    let sine = angle.sin();
    rotation.xyz() * if sine.abs() < 0.001 { 1.0 } else { angle / sine }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use glam::{Quat, Vec3};

    use super::{AngleOrder, blend, curve, from_angles, from_axis, handle, to_angles, to_axis};

    #[test]
    fn angles_turn_clockwise() {
        let east = from_angles(AngleOrder::Xyz, Vec3::new(0.0, 0.0, FRAC_PI_2)) * Vec3::Y;
        assert!(east.abs_diff_eq(Vec3::X, 1e-6), "{east}");
        assert!((from_axis(Vec3::Z * 3.0, FRAC_PI_2) * Vec3::Y).abs_diff_eq(Vec3::X, 1e-6));
    }

    #[test]
    fn angles_come_back() {
        let angles = Vec3::new(0.3, -0.5, 0.7);
        for order in [AngleOrder::Xyz, AngleOrder::Xzy, AngleOrder::Zxy, AngleOrder::Zyx] {
            assert!(to_angles(order, &from_angles(order, angles)).abs_diff_eq(angles, 1e-6), "{order:?}");
        }
        let (axis, angle) = to_axis(&from_axis(Vec3::Y, 2.0));
        assert!(axis.abs_diff_eq(Vec3::Y, 1e-6) && (angle - 2.0).abs() < 1e-6);
    }

    #[test]
    fn blends_and_curves_go_through_their_ends() {
        let turns = [0.0, 0.5, 1.5, PI].map(Quat::from_rotation_x);
        let [before, start, end, after] = turns;
        assert!(blend(start, end, 0.0).abs_diff_eq(start, 1e-6) && blend(start, end, 1.0).abs_diff_eq(end, 1e-6));
        assert!(blend(start, end, 0.5).abs_diff_eq(Quat::from_rotation_x(1.0), 1e-6));
        let (start_handle, end_handle) = (handle(before, start, end), handle(start, end, after));
        for (part, expected) in [(0.0, start), (1.0, end)] {
            assert!(curve(start, start_handle, end_handle, end, part).abs_diff_eq(expected, 1e-6));
        }
    }
}
