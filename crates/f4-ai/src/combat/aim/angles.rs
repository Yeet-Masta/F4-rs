//! Directions of somebody whose body and arms turn, in the way of the original: about one axis after the other.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use f4_core::maths::{self, AngleOrder, rotation};
use glam::{Vec2, Vec3};

/// Turns the coordinates on the two axes that stand on a third one.
fn turned([first, second]: [f32; 2], angle: f32) -> [f32; 2] {
    let (sin, cos) = (angle.sin(), angle.cos());
    [first * cos - second * sin, second * cos + first * sin]
}

/// Turns a vector to the right, as seen from above.
pub(super) fn turned_right(vector: Vec3, angle: f32) -> Vec3 {
    let [x, y] = turned([vector.x, vector.y], -angle);
    Vec3 { x, y, z: vector.z }
}

/// The vector in which somebody aims: a compass heading, and how far down.
pub(super) fn forward(aim: Vec2) -> Vec3 {
    let [y, z] = turned([1.0, 0.0], -aim.y);
    turned_right(Vec3 { x: 0.0, y, z }, aim.x)
}

/// Turns a vector from the view of a body to that of the world. Most bodies stand upright.
pub(super) fn with_body(rotation: Vec3, vector: Vec3) -> Vec3 {
    if is_upright(rotation) {
        turned_right(vector, rotation.z)
    } else {
        rotation::from_angles(AngleOrder::Zxy, rotation) * vector
    }
}

/// The opposite of [`with_body`].
fn without_body(rotation: Vec3, vector: Vec3) -> Vec3 {
    if is_upright(rotation) {
        turned_right(vector, -rotation.z)
    } else {
        rotation::from_angles(AngleOrder::Zxy, rotation).transpose() * vector
    }
}

fn is_upright(rotation: Vec3) -> bool {
    rotation.x == 0.0 && rotation.y == 0.0
}

/// How one has to aim along a vector: the heading, from half a turn to the left to half a turn to the right, and how
/// far down.
pub(super) fn aim_along(vector: Vec3) -> Vec2 {
    let heading = maths::raw_heading(vector).unwrap_or(0.0);
    let heading = if heading > PI {
        (heading + PI) % TAU - PI
    } else if heading < -PI {
        (heading + PI) % TAU + PI
    } else {
        heading
    };
    let Vec3 { x, y, z } = vector;
    let rise = z / (x * x + y * y + z * z).sqrt();
    // A vector without length counts as one that points down.
    let rise = if rise > -1.0 { if rise < 1.0 { rise.asin() } else { FRAC_PI_2 } } else { -FRAC_PI_2 };
    Vec2 { x: heading, y: -rise }
}

/// How the arms have to aim along a vector while the body is turned.
pub(super) fn aim_from_body(rotation: Vec3, vector: Vec3) -> Vec2 {
    aim_along(without_body(rotation, vector))
}

/// The compass heading of somebody whose arms aim away from the front of their body.
pub(super) fn heading_of(rotation: Vec3, aim: Vec2) -> f32 {
    if is_upright(rotation) {
        rotation.z + aim.x
    } else if aim == Vec2::ZERO {
        rotation.z
    } else {
        maths::heading(with_body(rotation, forward(aim))).unwrap_or(0.0)
    }
}

/// The length of a vector as seen from above.
pub(super) fn ground_length(vector: Vec3) -> f32 {
    vector.truncate().length()
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

    use glam::{Vec2, Vec3};

    use super::{aim_along, aim_from_body, forward, heading_of, with_body};

    #[test]
    fn aiming_to_the_right_and_down() {
        let aim = Vec2::new(FRAC_PI_2, FRAC_PI_4);
        let vector = forward(aim);
        assert!(vector.abs_diff_eq(Vec3::new(1.0, 0.0, -1.0).normalize(), 1e-6), "{vector}");
        assert!(aim_along(vector).abs_diff_eq(aim, 1e-6));
    }

    #[test]
    fn the_arms_aim_away_from_the_body() {
        let east = Vec3::new(0.0, 0.0, FRAC_PI_2);
        assert!(with_body(east, Vec3::Y).abs_diff_eq(Vec3::X, 1e-6));
        assert!(aim_from_body(east, Vec3::Y).abs_diff_eq(Vec2::new(-FRAC_PI_2, 0.0), 1e-6));
        assert_eq!(heading_of(east, Vec2::new(0.5, 0.0)), FRAC_PI_2 + 0.5);
    }

    #[test]
    fn bodies_can_lean() {
        // Somebody who flies down to the east.
        let rotation = Vec3::new(FRAC_PI_4, 0.0, FRAC_PI_2);
        let front = with_body(rotation, Vec3::Y);
        assert!(front.abs_diff_eq(Vec3::new(1.0, 0.0, -1.0).normalize(), 1e-6), "{front}");
        assert!(aim_from_body(rotation, front).abs_diff_eq(Vec2::ZERO, 1e-5));
        assert!((heading_of(rotation, Vec2::new(0.0, 0.1)) - FRAC_PI_2).abs() < 1e-6);
    }
}
