//! Angles of somebody who moves, and directions from them.
//!
//! Angles are as in [`f4_core::maths`]: in radians, where `x` is how far down somebody looks or goes, `y` how far they
//! lean, and `z` the heading from north, clockwise.

use std::f32::consts::{PI, TAU};

use f4_core::maths::{
    self, AngleOrder,
    rotation::{from_angles, to_angles},
};
use glam::{Mat3, Vec3};

/// The same angle between half a turn to the left and half a turn to the right.
pub fn wrapped(angle: f32) -> f32 {
    if angle > PI {
        (angle + PI) % TAU - PI
    } else if angle < -PI {
        (angle + PI) % TAU + PI
    } else {
        angle
    }
}

/// [`wrapped`] for all three angles.
pub fn all_wrapped(angles: Vec3) -> Vec3 {
    Vec3::from(angles.to_array().map(wrapped))
}

/// How fast one has to turn to get from one angle to another in some seconds.
pub fn turn_speed(from: f32, to: f32, seconds: f32) -> f32 {
    if seconds > 0.0 { wrapped(to - from) / seconds } else { 0.0 }
}

/// The heading of a direction, from half a turn to the left to half a turn to the right.
pub fn heading(direction: Vec3) -> f32 {
    direction.x.atan2(direction.y)
}

/// How far up a direction goes. This is the opposite of the angle about x.
pub fn elevation(direction: Vec3) -> f32 {
    direction.z.atan2(level_length(direction))
}

/// How far one turns from one direction to another.
pub fn heading_between(from: Vec3, to: Vec3) -> f32 {
    shorter_way(heading(to) - heading(from))
}

/// How much further up a direction goes than another.
pub fn elevation_between(from: Vec3, to: Vec3) -> f32 {
    shorter_way(elevation(to) - elevation(from))
}

/// The difference of two angles that are at most half a turn each.
fn shorter_way(difference: f32) -> f32 {
    let difference = if difference < -PI { difference + TAU } else { difference };
    if difference > PI { difference - TAU } else { difference }
}

/// The angle between two unit vectors.
pub fn between(first: Vec3, second: Vec3) -> f32 {
    match first.dot(second) {
        cosine if cosine <= -1.0 => PI,
        cosine if cosine >= 1.0 => 0.0,
        cosine => cosine.acos(),
    }
}

/// The unit vector in which angles point. Leaning changes nothing.
pub fn direction(angles: Vec3) -> Vec3 {
    let (sine, cosine) = sine_and_cosine(-angles.z);
    let (rise, level) = sine_and_cosine(-angles.x);
    Vec3::new(level * -sine, level * cosine, rise)
}

/// The unit vector in which somebody moves, from the angles of their body and those of the movement seen from the body.
/// With `is_body_level`, only the heading of the body counts.
pub fn direction_from_body(body: Vec3, movement: Vec3, is_body_level: bool) -> Vec3 {
    if [body.x, body.y, movement.x, movement.y] == [0.0; 4] {
        let heading = body.z + movement.z;
        return Vec3::new(heading.sin(), heading.cos(), 0.0);
    }
    let body = if is_body_level { Vec3::new(0.0, 0.0, body.z) } else { body };
    from_angles(AngleOrder::Zxy, body) * (from_angles(AngleOrder::Zxy, movement) * Vec3::Y)
}

/// The rotation of somebody who looks in a direction and does not lean. Straight up and down, there is none.
pub fn facing(direction: Vec3) -> Mat3 {
    let forward = maths::direction(direction);
    let right = maths::direction(forward.cross(Vec3::Z));
    Mat3::from_cols(right, forward, right.cross(forward))
}

/// The angles of somebody who looks in a direction and does not lean.
pub fn angles_to(direction: Vec3) -> Vec3 {
    to_angles(AngleOrder::Zxy, &facing(direction))
}

/// The length of a vector without its height.
pub(super) fn level_length(vector: Vec3) -> f32 {
    (vector.x * vector.x + vector.y * vector.y).sqrt()
}

/// The length of a vector. It is added up as in the original, as the last bit decides whether somebody who is as slow as
/// possible still moves. What is infinitely long counts as nothing.
pub(super) fn length(vector: Vec3) -> f32 {
    let length = (vector.x * vector.x + vector.z * vector.z + vector.y * vector.y).sqrt();
    if length == f32::INFINITY { 0.0 } else { length }
}

/// The sine and cosine of an angle, within 3e-7.
///
/// The original has a formula of its own instead of the system's. It is here as well for the same reason as in
/// [`length`].
fn sine_and_cosine(angle: f32) -> (f32, f32) {
    const SINE: [f32; 5] = [-2.388_985_9e-8, 2.752_556_2e-6, -0.000_198_408_74, 0.008_333_331, -0.166_666_67];
    const COSINE: [f32; 5] = [-2.605_161_5e-7, 2.476_049_5e-5, -0.001_388_837_8, 0.041_666_638, -0.5];
    const HALF_PI: f32 = PI / 2.0;

    let turns = (angle * (1.0 / TAU) + 0.5_f32.copysign(angle + 0.0)).trunc();
    let rest = angle - turns * TAU;
    // The cosine has another sign on the far half of the circle, where the sine is mirrored.
    let (rest, sign) = match rest {
        _ if rest > HALF_PI => (PI - rest, -1.0),
        _ if rest < -HALF_PI => (-PI - rest, -1.0),
        _ => (rest, 1.0),
    };
    let square = rest * rest;
    let series = |factors: [f32; 5]| factors.iter().fold(0.0, |sum, factor| sum * square + factor) * square + 1.0;
    (series(SINE) * rest, series(COSINE) * sign)
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use glam::Vec3;

    use super::{all_wrapped, angles_to, direction, direction_from_body, elevation, heading, length, turn_speed};

    #[test]
    fn angles_go_the_short_way() {
        let wrapped = all_wrapped(Vec3::new(1.5 * PI, -1.5 * PI, 0.25));
        assert!(wrapped.abs_diff_eq(Vec3::new(-FRAC_PI_2, FRAC_PI_2, 0.25), 1e-6), "{wrapped}");
        assert!((turn_speed(3.0, -3.0, 0.5) - 4.0 * (PI - 3.0)).abs() < 1e-5);
        assert_eq!(turn_speed(1.0, 2.0, 0.0), 0.0);
    }

    #[test]
    fn directions_follow_the_compass() {
        let east = direction(Vec3::new(0.0, 0.7, FRAC_PI_2));
        assert!(east.abs_diff_eq(Vec3::X, 1e-6), "{east}");
        let down = direction(Vec3::new(1.0, 0.0, 0.0));
        assert!(down.abs_diff_eq(Vec3::new(0.0, 1.0_f32.cos(), -1.0_f32.sin()), 1e-6), "{down}");
        assert!((elevation(down) + 1.0).abs() < 1e-6 && heading(down) == 0.0);
    }

    #[test]
    fn what_is_infinitely_long_has_no_length() {
        assert_eq!(length(Vec3::new(2.0, 3.0, 6.0)), 7.0);
        assert_eq!(length(Vec3::new(f32::INFINITY, 0.0, 0.0)), 0.0);
    }

    #[test]
    fn angles_and_directions_belong_together() {
        let angles = Vec3::new(-0.4, 0.0, 2.5);
        assert!(angles_to(direction(angles)).abs_diff_eq(angles, 1e-5));
        let body = Vec3::new(0.0, 0.0, 1.0);
        let sideways = direction_from_body(body, Vec3::new(-0.4, 0.0, 1.5), false);
        assert!(sideways.abs_diff_eq(direction(angles), 1e-6), "{sideways}");
    }
}
