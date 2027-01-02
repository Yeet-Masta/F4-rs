//! Where something is as seen from somebody, and where one has to aim.
//!
//! Headings are those of a compass, in radians. An aim is a heading and how far down one aims.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use f4_core::maths::{self, AngleOrder, direction, rotation};
use glam::{Vec2, Vec3, Vec3Swizzles};

use crate::detection::cones;

/// Whether a place is between two others. Whoever stands there has one in front and the other one behind them, or sees
/// them at a right angle.
pub fn is_between(place: Vec3, [start, end]: [Vec3; 2]) -> bool {
    (start - place).dot(end - place) <= 0.0
}

/// Whether a place is to the right of somebody who stands at `start` and goes in a direction.
pub fn is_to_the_right(place: Vec3, start: Vec3, towards: Vec3) -> bool {
    (place - start).dot(towards.cross(Vec3::Z)) > 0.0
}

/// How much nearer one is to a place at the end of a way than at its start, where only the direction from that place to
/// the start counts. Positive numbers say that the way leads away.
pub fn gained_distance([start, end]: [Vec3; 2], place: Vec3) -> f32 {
    let (before, after) = (start - place, end - place);
    let length = before.length();
    if length > 0.0 { before.dot(after) / length - length } else { after.length() }
}

/// The angle between two places as seen from a third one on a map, without heights.
pub fn angle_between(from: Vec3, one: Vec3, other: Vec3) -> f32 {
    /// Shorter vectors have no direction.
    const SHORTEST: f32 = 1e-6;

    let unit = |to: Vec3| {
        let vector = (to - from).xy();
        let length = vector.length();
        if length > SHORTEST { vector * (1.0 / length) } else { Vec2::ZERO }
    };
    unit(one).dot(unit(other)).clamp(-1.0, 1.0).acos()
}

/// Whether an angle differs by less than another one from straight ahead or from straight back.
pub fn is_nearly_straight(angle: f32, most: f32) -> bool {
    if angle > FRAC_PI_2 { angle > PI - most } else { most > angle }
}

/// In which of eight directions somebody moves, from 0 for straight ahead and then clockwise.
pub fn eighth(angle: f32) -> usize {
    const EIGHTH: f32 = TAU / 8.0;

    let angle = (angle + 0.5 * EIGHTH) % TAU;
    let angle = if angle >= 0.0 { angle } else { angle + TAU };
    (angle / EIGHTH).floor() as usize
}

/// Turns the coordinates on the two axes that stand on a third one.
fn turned([first, second]: [f32; 2], angle: f32) -> [f32; 2] {
    let (sin, cos) = angle.sin_cos();
    [first * cos - second * sin, second * cos + first * sin]
}

/// Turns a vector to the right, as seen from above.
pub fn turned_right(vector: Vec3, angle: f32) -> Vec3 {
    let [x, y] = turned([vector.x, vector.y], -angle);
    Vec3 { x, y, z: vector.z }
}

/// The unit vector in a compass heading.
pub fn along_heading(heading: f32) -> Vec3 {
    Vec3::new(heading.sin(), heading.cos(), 0.0)
}

/// The unit vector in which somebody aims.
pub fn along_aim(aim: Vec2) -> Vec3 {
    let [y, z] = turned([1.0, 0.0], -aim.y);
    turned_right(Vec3 { x: 0.0, y, z }, aim.x)
}

fn is_upright(body: Vec3) -> bool {
    body.x == 0.0 && body.y == 0.0
}

/// Turns a vector from the view of a body to that of the world. `body` is how that is turned about each axis.
pub fn with_body(body: Vec3, vector: Vec3) -> Vec3 {
    if is_upright(body) { turned_right(vector, body.z) } else { rotation::from_angles(AngleOrder::Zxy, body) * vector }
}

/// The opposite of [`with_body`].
pub fn without_body(body: Vec3, vector: Vec3) -> Vec3 {
    if is_upright(body) {
        turned_right(vector, -body.z)
    } else {
        rotation::from_angles(AngleOrder::Zxy, body).transpose() * vector
    }
}

/// Keeps an angle between half a turn to the left and half a turn to the right.
fn within_half_turn(angle: f32) -> f32 {
    if angle > PI {
        (angle + PI) % TAU - PI
    } else if angle < -PI {
        (angle + PI) % TAU + PI
    } else {
        angle
    }
}

/// How one has to aim along a vector. The heading is from half a turn to the left to half a turn to the right.
///
/// A vector without length counts as one that points down.
pub fn aim_along(vector: Vec3) -> Vec2 {
    let heading = within_half_turn(maths::raw_heading(vector).unwrap_or(0.0));
    let rise = vector.z / vector.length();
    let up = if rise > -1.0 { if rise < 1.0 { rise.asin() } else { FRAC_PI_2 } } else { -FRAC_PI_2 };
    Vec2 { x: heading, y: -up }
}

/// How the arms have to aim along a vector while the body is turned.
pub fn aim_from_body(body: Vec3, vector: Vec3) -> Vec2 {
    aim_along(without_body(body, vector))
}

/// Keeps an angle between 0 and a full turn.
fn within_turn(angle: f32) -> f32 {
    let angle = angle % TAU;
    if angle < 0.0 { angle + TAU } else { angle }
}

/// How one has to aim from one place at another. The heading is as with [`aim_along`].
pub fn aim_at(start: Vec3, goal: Vec3) -> Vec2 {
    let way = goal - start;
    let heading = maths::raw_heading(direction(way)).unwrap_or(0.0);
    let rise = (way.z / way.length()).clamp(-1.0, 1.0);
    Vec2::new(within_half_turn(heading), -rise.asin())
}

/// How far to the side and up or down somebody may aim away from something and still hit it. Both are whole angles, of
/// which half is on each side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    /// From left to right.
    pub width: f32,
    /// From top to bottom.
    pub height: f32,
}

impl Arc {
    /// One that is open above and below.
    pub fn level(width: f32) -> Self {
        Self { width, height: TAU }
    }

    /// Whether a goal is within it for somebody who shoots from a place and aims in a direction.
    pub fn contains(&self, goal: Vec3, place: Vec3, aim: Vec2) -> bool {
        let Vec2 { x: heading, y: down } = aim_at(place, goal);
        let needed = Vec2::new(within_turn(heading), within_turn(down));
        let is_open = |angle: f32| angle >= TAU;
        let is_near = |from: f32, to: f32, angle: f32| cones::turn(from, to).abs() <= angle * 0.5;
        (is_open(self.width) || is_near(aim.x, needed.x, self.width))
            && (is_open(self.height) || is_near(aim.y, needed.y, self.height))
    }
}

/// How far somebody has to turn to face something, to play the animation for it.
///
/// As in the original, this is positive if the short way is over north from the east to the west, though that is to the
/// left. In all other cases turns to the left are negative.
pub fn turn_for_animation(heading: f32, place: Vec3, target: Vec3) -> f32 {
    let to = maths::raw_heading(direction(target - place)).unwrap_or(0.0);
    let turn = to - heading;
    if turn <= -PI {
        turn + TAU
    } else if turn > PI {
        TAU - turn
    } else {
        turn
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

    use glam::{Vec2, Vec3};

    use super::{
        Arc, aim_along, aim_at, aim_from_body, along_aim, along_heading, angle_between, eighth, gained_distance,
        is_between, is_nearly_straight, is_to_the_right, turn_for_animation, with_body,
    };

    #[test]
    fn places_beside_a_way() {
        let way = [Vec3::ZERO, Vec3::Y * 100.0];
        assert!(is_between(Vec3::new(10.0, 50.0, 0.0), way) && !is_between(Vec3::Y * 110.0, way));
        assert!(is_to_the_right(Vec3::new(5.0, 50.0, 0.0), way[0], Vec3::Y));
        assert!(!is_to_the_right(Vec3::new(-5.0, 50.0, 0.0), way[0], Vec3::Y));
        assert_eq!(gained_distance(way, Vec3::Y * 300.0), -100.0);
        assert_eq!(gained_distance(way, Vec3::Y * -50.0), 100.0);
    }

    #[test]
    fn angles_on_a_map() {
        let angle = angle_between(Vec3::ZERO, Vec3::new(50.0, 0.0, 90.0), Vec3::Y * 10.0);
        assert!((angle - FRAC_PI_2).abs() < 1e-6);
        assert!(is_nearly_straight(0.1, 0.2) && is_nearly_straight(PI - 0.1, 0.2) && !is_nearly_straight(1.5, 0.2));
        assert_eq!([0.0, 0.3, FRAC_PI_4, FRAC_PI_2, -FRAC_PI_2, TAU - 0.1].map(eighth), [0, 0, 1, 2, 6, 0]);
    }

    #[test]
    fn aims_and_vectors_go_together() {
        assert!(along_heading(FRAC_PI_2).abs_diff_eq(Vec3::X, 1e-6));
        let aim = Vec2::new(FRAC_PI_2, FRAC_PI_4);
        let vector = along_aim(aim);
        assert!(vector.abs_diff_eq(Vec3::new(1.0, 0.0, -1.0).normalize(), 1e-6), "{vector}");
        assert!(aim_along(vector).abs_diff_eq(aim, 1e-6));
        // Somebody who leans forward to the east aims straight ahead of their body.
        let body = Vec3::new(FRAC_PI_4, 0.0, FRAC_PI_2);
        assert!(aim_from_body(body, with_body(body, Vec3::Y)).abs_diff_eq(Vec2::ZERO, 1e-5));
    }

    #[test]
    fn arcs_are_open_to_both_sides() {
        let goal = Vec3::new(100.0, 100.0, 0.0);
        assert!(aim_at(Vec3::ZERO, goal).abs_diff_eq(Vec2::new(FRAC_PI_4, 0.0), 1e-6));
        let arc = Arc::level(0.2);
        let contains = |heading| arc.contains(goal, Vec3::ZERO, Vec2::new(heading, 1.0));
        assert!(contains(FRAC_PI_4 + 0.09) && contains(FRAC_PI_4 - 0.09) && !contains(FRAC_PI_4 + 0.11));
        assert!(!Arc { height: 0.2, ..arc }.contains(goal, Vec3::ZERO, Vec2::new(FRAC_PI_4, 1.0)));
    }

    #[test]
    fn a_turn_over_north_loses_its_sign() {
        let turn = |heading, to: f32| turn_for_animation(heading, Vec3::ZERO, along_heading(to) * 50.0);
        assert!((turn(1.0, 0.5) + 0.5).abs() < 1e-6);
        assert!((turn(0.25, TAU - 0.25 - FRAC_PI_2) - (0.5 + FRAC_PI_2)).abs() < 1e-5);
    }
}
