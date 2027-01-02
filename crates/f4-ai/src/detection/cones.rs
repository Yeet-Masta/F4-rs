//! Directions in which somebody looks, and whether something lies within them.
//!
//! Angles are compass headings in radians, or degrees where the settings have them.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use f4_core::maths;
use glam::Vec3;

/// A full turn, in degrees.
pub const ALL_AROUND: f32 = 360.0;

/// How far one has to turn from one heading to another, the short way. To the left it is negative.
///
/// The headings are at most a full turn apart.
pub fn turn(from: f32, to: f32) -> f32 {
    let turn = to - from;
    if turn <= -PI {
        turn + TAU
    } else if turn > PI {
        -(TAU - turn)
    } else {
        turn
    }
}

/// How far somebody at `position` has to turn to face `point`. Nothing if it is straight above or below them.
pub fn turn_to(position: Vec3, heading: f32, point: Vec3) -> f32 {
    maths::heading(point - position).map_or(0.0, |to| turn(heading, to))
}

/// Whether somebody who has to turn this far has something within a cone in front of them. `angle` is that of the whole
/// cone.
pub fn is_within(turn: f32, angle: f32) -> bool {
    angle * 0.5 > turn.abs()
}

/// Whether somebody who has to turn this far has something between two angles to their left and right.
pub fn is_between(turn: f32, left: f32, right: f32) -> bool {
    turn > -left && turn < right
}

/// Whether somebody can aim at something without turning their feet. `limits` are the degrees to the left and right that
/// the animation allows. Without them they can only aim straight ahead.
pub fn can_aim(turn: f32, limits: Option<[f32; 2]>) -> bool {
    let [left, right] = limits.unwrap_or_default().map(f32::to_radians);
    if turn >= 0.0 { right >= turn } else { left >= -turn }
}

/// Where somebody looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gaze {
    /// Where the eyes are.
    pub eyes: Vec3,
    /// The compass heading.
    pub heading: f32,
    /// How far down they look.
    pub pitch: f32,
}

/// How far the gaze is from something.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Offset {
    /// To the right. Negative for the left.
    pub turn: f32,
    /// Up. Negative for down.
    pub rise: f32,
}

impl Gaze {
    /// How far it is from something that stands at `point` and is `height` high. What reaches from below the gaze to
    /// above it is at its level.
    pub fn offset(&self, point: Vec3, height: f32) -> Offset {
        let rise = |to| -turn(self.pitch, pitch(to));
        let foot = point - self.eyes;
        let mut offset = Offset { turn: turn(self.heading, aim(foot)), rise: rise(foot) };
        if offset.rise < 0.0 && height > 0.0 {
            let head = rise(Vec3::new(foot.x, foot.y, foot.z + height));
            offset.rise = if head < 0.0 { head } else { 0.0 };
        }
        offset
    }
}

/// The heading of a vector, from half a turn to the left to half a turn to the right.
fn aim(vector: Vec3) -> f32 {
    let heading = maths::raw_heading(vector).unwrap_or(0.0);
    if heading > PI {
        (heading + PI) % TAU - PI
    } else if heading < -PI {
        (heading + PI) % TAU + PI
    } else {
        heading
    }
}

/// How far down a vector points.
fn pitch(vector: Vec3) -> f32 {
    let Vec3 { x, y, z } = vector;
    let rise = z / (x * x + y * y + z * z).sqrt();
    // A vector without length counts as one that points down.
    -if rise > -1.0 { if rise < 1.0 { rise.asin() } else { FRAC_PI_2 } } else { -FRAC_PI_2 }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

    use glam::Vec3;

    use super::{Gaze, can_aim, is_between, turn, turn_to};

    #[test]
    fn turns_go_the_short_way() {
        assert!((turn(0.1, 6.2) + 0.1832).abs() < 1e-3);
        assert!((turn(6.2, 0.1) - 0.1832).abs() < 1e-3);
        assert_eq!(turn_to(Vec3::ZERO, 0.0, Vec3::X), FRAC_PI_2);
        assert_eq!(turn_to(Vec3::ZERO, 1.0, Vec3::Z), 0.0);
    }

    #[test]
    fn sides_are_not_the_same() {
        let left = turn_to(Vec3::ZERO, 0.0, Vec3::new(-1.0, 1.0, 0.0));
        assert!((left + FRAC_PI_4).abs() < 1e-6);
        assert!(is_between(left, 1.0, 0.1) && !is_between(left, 0.1, 1.0));
        assert!(can_aim(left, Some([50.0, 10.0])) && !can_aim(left, Some([10.0, 50.0])) && !can_aim(left, None));
    }

    #[test]
    fn what_is_at_the_level_of_the_eyes_is_neither_above_nor_below() {
        let gaze = Gaze { eyes: Vec3::new(0.0, 0.0, 100.0), heading: 0.0, pitch: 0.0 };
        let foot = Vec3::new(0.0, 100.0, 0.0);
        assert_eq!(gaze.offset(foot, 120.0).rise, 0.0);
        assert!((gaze.offset(foot, 0.0).rise + FRAC_PI_4).abs() < 1e-6);
        assert!(gaze.offset(Vec3::new(0.0, 100.0, 200.0), 10.0).rise > 0.7);
    }
}
