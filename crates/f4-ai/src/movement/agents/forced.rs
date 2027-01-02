//! Steps that somebody else decides, as seen from the body: ahead, to the side, turning.

use std::ops::{Add, Sub};

use f4_navigation::walk::{
    Body, Motion, Step,
    angles::{all_wrapped, direction},
    speed::{at_pace_in_direction, pace},
};
use glam::Vec3;

/// A change that takes less time than this happens at once.
const AT_ONCE: f32 = 0.01;

/// Somebody who moves as they are told. All three values can change within some seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Forced {
    direction: Ramp<Vec3>,
    pace: Ramp<f32>,
    turn: Ramp<Vec3>,
}

impl Forced {
    /// Begins with how somebody moves now.
    ///
    /// As in the original, the speed of their turn counts as a part of their fastest turn, although it is in radians per
    /// second. So somebody who turns at that moment goes on turning at another speed.
    pub fn take_over(&mut self, body: &Body) {
        self.direction.now = body.motion.direction;
        self.pace.now = pace(&body.speeds, body.motion.speed);
        self.turn.now = body.turn;
    }

    /// Lets them go in a direction, as angles seen from the body. They turn there the shorter way.
    pub fn set_direction(&mut self, angles: Vec3, seconds: f32) {
        let target =
            if seconds >= AT_ONCE { all_wrapped(angles - self.direction.now) + self.direction.now } else { angles };
        self.direction.set(target, seconds);
    }

    /// Lets them go at a pace, where 1 is walking and 2 is running.
    pub fn set_pace(&mut self, pace: f32, seconds: f32) {
        self.pace.set(pace, seconds);
    }

    /// Lets them turn around each axis at a part of their fastest turn.
    pub fn set_turn(&mut self, parts: Vec3, seconds: f32) {
        self.turn.set(parts, seconds);
    }

    /// Lets them stand.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The step in a frame.
    pub fn next(&mut self, body: &Body, seconds: f32) -> Step {
        // The original rounds these in two ways.
        let of_vector = |way: Vec3, left: f32| way * seconds * (1.0 / left);
        let angles = self.direction.next(seconds, of_vector);
        let pace = self.pace.next(seconds, |way, left| way * seconds / left);
        let parts = self.turn.next(seconds, of_vector);
        let speed = at_pace_in_direction(&body.speeds, direction(angles) * pace);
        Step { motion: Motion { direction: angles, speed }, turn: body.fastest_turn() * parts }
    }
}

/// A value that gets to another one in some seconds, always at the same speed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Ramp<T> {
    now: T,
    target: T,
    seconds_left: f32,
}

impl<T: Copy + Add<Output = T> + Sub<Output = T>> Ramp<T> {
    fn set(&mut self, target: T, seconds: f32) {
        if seconds >= AT_ONCE {
            (self.target, self.seconds_left) = (target, seconds);
        } else {
            *self = Self { now: target, target, seconds_left: 0.0 };
        }
    }

    /// Goes on for a frame. `part` gives how much of the way that is left falls into it, for the time that is left.
    fn next(&mut self, seconds: f32, part: impl Fn(T, f32) -> T) -> T {
        if self.seconds_left > seconds {
            self.now = part(self.target - self.now, self.seconds_left) + self.now;
            self.seconds_left -= seconds;
        } else if self.seconds_left > 0.0 {
            self.now = self.target;
            self.seconds_left = 0.0;
        }
        self.now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everybody walks at 100 and runs at 300, in all directions, and turns at 2 and 4.
    fn body() -> Body {
        let mut speeds = [[0.0, 100.0, 300.0, 400.0]; 7];
        speeds[4..].fill([1.0, 2.0, 4.0, 4.0]);
        Body { speeds, ..Body::default() }
    }

    #[test]
    fn values_get_to_others_evenly() {
        let mut forced = Forced::default();
        forced.set_pace(2.0, 1.0);
        let paces = [0.25, 0.25, 0.5, 1.0].map(|seconds| forced.next(&body(), seconds).motion.speed);
        assert_eq!(paces, [50.0, 100.0, 300.0, 300.0]);
        forced.set_pace(1.0, 0.0);
        assert_eq!(forced.next(&body(), 0.1).motion.speed, 100.0);
    }

    #[test]
    fn they_turn_the_shorter_way() {
        let mut forced = Forced::default();
        forced.set_direction(Vec3::Z * 3.0, 0.0);
        forced.set_direction(Vec3::Z * -3.0, 1.0);
        let heading = forced.next(&body(), 0.5).motion.direction.z;
        assert!(heading > 3.0 && heading < 3.2, "{heading}");
    }

    #[test]
    fn the_fastest_turn_depends_on_how_they_move() {
        let mut forced = Forced::default();
        forced.set_turn(Vec3::Z * 0.5, 0.0);
        let running = Body { motion: Motion { speed: 300.0, ..Motion::default() }, ..body() };
        assert_eq!([body(), running].map(|body| forced.next(&body, 0.1).turn.z), [0.5, 2.0]);
    }
}
