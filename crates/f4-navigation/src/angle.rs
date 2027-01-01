//! Angles as level unit vectors, and arcs between two of them. They turn to the left, and 0 is along x.

use std::{cmp::Ordering, f32::consts::TAU};

use glam::{Vec2, Vec3};

/// The side of a corner that somebody passes, which is also how they turn around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Side {
    /// The corner is to the left, and so is the turn.
    Left,
    /// The corner is to the right, and so is the turn.
    Right,
}

impl Side {
    pub(crate) fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

/// The sum of two angles.
pub(crate) fn sum(first: Vec2, second: Vec2) -> Vec2 {
    Vec2::new(first.x * second.x - first.y * second.y, first.x * second.y + first.y * second.x)
}

/// What is to be added to `from` to get `to`.
pub(crate) fn difference(to: Vec2, from: Vec2) -> Vec2 {
    Vec2::new(to.x * from.x + to.y * from.y, to.y * from.x - to.x * from.y)
}

/// The quarter of the circle that an angle is in, from 0 to 3.
pub(crate) fn quarter(angle: Vec2) -> u8 {
    match (angle.y < 0.0, angle.x < 0.0) {
        (false, false) => 0,
        (false, true) => 1,
        (true, true) => 2,
        (true, false) => 3,
    }
}

/// Orders angles from 0 to a full turn.
pub(crate) fn compare(first: Vec2, second: Vec2) -> Ordering {
    let place = quarter(first);
    place.cmp(&quarter(second)).then_with(|| {
        let order = first.y.partial_cmp(&second.y).unwrap_or(Ordering::Equal);
        // On the left half of the circle, y falls.
        if matches!(place, 1 | 2) { order.reverse() } else { order }
    })
}

/// A part of a circle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Arc {
    pub(crate) start: Vec2,
    pub(crate) end: Vec2,
    /// How one turns from the start to the end.
    pub(crate) turn: Side,
}

impl Arc {
    pub(crate) fn contains(&self, angle: Vec2) -> bool {
        let (from, to) = match self.turn {
            Side::Left => (self.start, self.end),
            Side::Right => (self.end, self.start),
        };
        compare(difference(to, from), difference(angle, from)).is_ge()
    }

    /// How long it is in radians.
    ///
    /// An arc to the right from an angle to the same one is a full circle, unlike one to the left. The original has
    /// this too, so ways around corners to the right that do not turn there cost a little more.
    pub(crate) fn length(&self) -> f32 {
        let difference = difference(self.end, self.start);
        let angle = difference.y.atan2(difference.x);
        match self.turn {
            Side::Left if angle >= 0.0 => angle,
            Side::Left => TAU + angle,
            Side::Right if angle < 0.0 => -angle,
            Side::Right => TAU - angle,
        }
    }

    pub(crate) fn middle(&self) -> Vec2 {
        let turn = difference(self.end, self.start);
        let is_long = quarter(turn) >= 2;
        let half = half(turn);
        // Half of the angle is the middle of the shorter way, or opposite to it.
        let half = if is_long == (self.turn == Side::Left) { -half } else { half };
        sum(half, self.start)
    }
}

/// Half of an angle, which is counted from half a turn to the right to half a turn to the left.
fn half(angle: Vec2) -> Vec2 {
    /// Angles this close to half a turn count as that.
    const LEAST_INVERSE_LENGTH: f32 = 0.01 * 0.01;
    let sum = Vec2::new(angle.x + 1.0, angle.y);
    let inverse_length = inverse_square_root(sum.y * sum.y + sum.x * sum.x);
    if inverse_length >= LEAST_INVERSE_LENGTH { sum * inverse_length } else { Vec2::Y }
}

/// One over the square root, within 0.2 percent. What actors do depends on the difference.
fn inverse_square_root(value: f32) -> f32 {
    let estimate = f32::from_bits(0x5f37_59df_u32.wrapping_sub(value.to_bits() >> 1));
    estimate * (1.5 - value * 0.5 * estimate * estimate)
}

/// A level vector of this length in the direction of an angle.
pub(crate) fn along(angle: Vec2, length: f32) -> Vec3 {
    Vec3::new(angle.x * length, angle.y * length, 0.0)
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use super::*;

    fn arc(start: f32, end: f32, turn: Side) -> Arc {
        Arc { start: Vec2::from_angle(start), end: Vec2::from_angle(end), turn }
    }

    #[test]
    fn angles_go_around_once() {
        let angles: Vec<_> = (0..16).map(|part| Vec2::from_angle(part as f32 / 16.0 * TAU + 0.01)).collect();
        assert!(angles.is_sorted_by(|first, second| compare(*first, *second).is_lt()));
        assert_eq!([0.5, 2.0, 4.0, 5.5].map(|angle| quarter(Vec2::from_angle(angle))), [0, 1, 2, 3]);
    }

    #[test]
    fn arcs_know_their_way_around() {
        let (left, right) = (arc(0.0, FRAC_PI_2, Side::Left), arc(0.0, FRAC_PI_2, Side::Right));
        assert!(left.contains(Vec2::from_angle(1.0)) && !right.contains(Vec2::from_angle(1.0)));
        assert!(right.contains(Vec2::from_angle(3.0)) && !left.contains(Vec2::from_angle(3.0)));
        assert!((left.length() - FRAC_PI_2).abs() < 1e-6);
        assert!((right.length() - 3.0 * FRAC_PI_2).abs() < 1e-6);
        assert!(left.middle().distance(Vec2::from_angle(PI / 4.0)) < 0.002);
        assert!(right.middle().distance(Vec2::from_angle(PI * 1.25)) < 0.002);
    }

    #[test]
    fn no_turn_to_the_right_is_a_full_circle() {
        assert_eq!(arc(0.0, 0.0, Side::Left).length(), 0.0);
        assert_eq!(arc(0.0, 0.0, Side::Right).length(), TAU);
    }
}
