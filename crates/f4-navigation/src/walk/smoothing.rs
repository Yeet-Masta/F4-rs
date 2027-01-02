//! Values that follow others without jumping: speeds, directions and turns.

use std::ops::{Add, Mul, Sub};

use glam::Vec3;

use super::{
    Motion,
    angles::{all_wrapped, heading, length, level_length},
    speed::braked_turn,
};
use crate::plane::part_at_line;

/// The steepest and the fastest that a movement can change in each second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Limits {
    /// How much faster somebody gets.
    pub acceleration: f32,
    /// How much slower somebody gets.
    pub deceleration: f32,
    /// How far somebody turns around each axis.
    pub turn: Vec3,
    /// How much faster or slower somebody turns.
    pub turn_acceleration: f32,
}

/// What lies at a part of the way from one value to another.
pub fn part_way<T>(from: T, to: T, part: f32) -> T
where
    T: Copy + Add<Output = T> + Sub<Output = T> + Mul<f32, Output = T>,
{
    (to - from) * part + from
}

/// Which part of its way something goes in a frame that goes `part` of it in each of 30 frames per second.
pub fn part_in_frame(part: f32, seconds: f32) -> f32 {
    const FRAMES_PER_SECOND: f32 = 30.0;
    between(part * seconds * FRAMES_PER_SECOND, 0.0, 1.0)
}

/// Changes a movement as far as it can change in some seconds, by a straight line from one velocity to the other.
/// Somebody who turns around gets slower, stops, and gets faster again.
pub fn steer(current: Motion, wanted: Motion, acceleration: f32, deceleration: f32, seconds: f32) -> Motion {
    let [from, to] = [current, wanted].map(|motion| motion.velocity());
    let gets_faster =
        wanted.speed > current.speed && (current.speed == 0.0 || wanted.speed > 0.0 && from.dot(to) > 0.0);
    let most = if gets_faster { acceleration } else { deceleration } * seconds;
    let change = to - from;
    let size = change.length();
    if size > most { Motion::of(change * (1.0 / size) * most + from) } else { wanted }
}

/// Like [`steer`], for somebody who also can turn only so fast.
///
/// On the straight line from one velocity to the other, they get as far as the limits for the speed and for the heading
/// allow. Who stops at a place turns there instead.
pub fn steer_and_turn(current: Motion, wanted: Motion, limits: &Limits, seconds: f32) -> Motion {
    /// Who is slower only turns.
    const SLOWEST: f32 = 0.1;
    /// What is shorter has no direction.
    const SHORTEST: f32 = 0.001;

    let [from, to] = [current, wanted].map(|motion| motion.velocity());
    let fastest = current.speed + limits.acceleration * seconds;
    let slowest = current.speed - limits.deceleration * seconds;

    let mut part = 1.0;
    if slowest > 0.0 {
        part = parts_at_speed(from, to, slowest).into_iter().fold(part, nearer);
    }
    part = parts_at_speed(from, to, fastest).into_iter().fold(part, nearer);
    let level_part = part_of_turn(current, wanted, fastest, limits.turn.z * seconds).into_iter().fold(part, nearer);

    let change = to - from;
    let velocity = Vec3::new(change.x * level_part, change.y * level_part, change.z * part) + from;
    let level_speed = level_length(velocity);
    let has_heading = level_speed > SHORTEST;
    let has_slope = velocity.z.abs() > SHORTEST;
    let speed = length(velocity);
    if speed < SLOWEST {
        let mut turn = wanted.direction - current.direction;
        if !has_heading {
            turn.z = 0.0;
        }
        if !has_slope {
            turn.x = 0.0;
        }
        let most = limits.turn * seconds;
        return Motion { direction: limited(all_wrapped(turn), most) + current.direction, speed };
    }
    let direction = Vec3::new(
        if has_slope { -velocity.z.atan2(level_speed) } else { current.direction.x },
        0.0,
        if has_heading { heading(velocity) } else { current.direction.z },
    );
    Motion { direction, speed }
}

/// Where the level line from one velocity to another reaches a speed, as parts of its length. Those before its start are
/// negative.
fn parts_at_speed(from: Vec3, to: Vec3, speed: f32) -> Option<f32> {
    let change = to - from;
    let square = change.y * change.y + change.x * change.x;
    let along = 2.0 * (from.y * change.y + from.x * change.x);
    let beyond = from.y * from.y + from.x * from.x - speed * speed;
    let root = along * along - 4.0 * square * beyond;
    (root > 0.0).then(|| {
        let scale = 1.0 / (2.0 * square);
        let [first, second] = [(-along - root.sqrt()) * scale, (root.sqrt() - along) * scale];
        // The first one is nearer, unless it is behind the start.
        if first >= 0.0 { first } else { second }
    })
}

/// Where the level line from one velocity to another reaches the heading that somebody can turn to, as a part of its
/// length. Who hardly moves can turn at once.
fn part_of_turn(current: Motion, wanted: Motion, fastest: f32, turn: f32) -> [Option<f32>; 2] {
    const SLOWEST: f32 = 1.0;
    let speed = level_length(current.velocity());
    if speed < SLOWEST {
        return [None; 2];
    }
    let level = |heading: f32, speed: f32| Vec3::new(heading.sin() * speed, heading.cos() * speed, 0.0);
    let heading = current.direction.z;
    let from = level(heading, speed);
    let to = level(wanted.direction.z, level_length(wanted.velocity()));
    [heading - turn, heading + turn].map(|heading| part_at_line([from, to], [Vec3::ZERO, level(heading, fastest)]))
}

/// The smaller part, as far as the other one is not behind the start.
fn nearer(part: f32, other: impl Into<Option<f32>>) -> f32 {
    match other.into() {
        Some(other) if other >= 0.0 && other < part => other,
        _ => part,
    }
}

/// How fast somebody turns who wants to turn by an angle and stop there, and now turns at a speed.
pub fn turn_by(current: f32, angle: f32, limits: &Limits, seconds: f32) -> f32 {
    const SHORTEST: f32 = 0.00001;
    if seconds <= SHORTEST {
        return current;
    }
    let per_second = 1.0 / seconds;
    let most = limits.turn_acceleration;
    let wanted = braked_turn(per_second * angle, angle, most, seconds);
    let acceleration = within((wanted - current) * per_second, most);
    within(acceleration * seconds + current, limits.turn.z)
}

/// What a value follows that gets faster and slower evenly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    /// Where the value has to get.
    pub position: f32,
    /// How fast it is there.
    pub speed: f32,
}

/// How a value follows a [`Target`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Following {
    /// How much faster or slower it gets in a second.
    pub acceleration: f32,
    /// The fastest that it can be.
    pub fastest: f32,
    /// How close to the target counts as being there.
    pub near: f32,
    /// Which difference between speeds does not matter.
    pub similar: f32,
}

impl Following {
    /// Where the value is after some seconds that is now at a position and has a speed.
    pub fn next(&self, position: f32, speed: f32, target: Target, seconds: f32) -> f32 {
        let distance = target.position - position;
        let difference = target.speed - speed;
        let speed = if distance.abs() >= self.near || difference.abs() >= self.similar {
            self.speed(speed, distance, target.speed, seconds)
        } else {
            target.speed
        };
        within(speed, self.fastest) * seconds + position
    }

    /// The speed that gets the value over a distance to have another speed there: it gets faster first, and then slower.
    fn speed(&self, speed: f32, distance: f32, wanted: f32, seconds: f32) -> f32 {
        let difference = wanted - speed;
        let energy = difference * difference * 0.5;
        let work = distance * self.acceleration;
        let (work, acceleration) = if work < -energy { (-work, -self.acceleration) } else { (work, self.acceleration) };
        let square = energy + work;
        if square <= self.similar * self.similar * self.similar {
            return wanted;
        }
        let braking = square.sqrt() / self.acceleration;
        // When it stops getting faster.
        let peak = difference / acceleration + braking;
        let change = if seconds > peak + braking {
            distance / seconds + difference
        } else if seconds > peak {
            (peak * 2.0 - peak * peak / seconds - seconds * 0.5) * acceleration
        } else {
            let next = acceleration * seconds + speed;
            let way = (peak + braking) * wanted + distance;
            self.part_of_step(next * seconds, seconds, peak * acceleration * peak * 0.5 + peak * speed, way) * next
                - speed
        };
        within(change, seconds * self.acceleration) + speed
    }

    /// Which part of a step counts, as it must go neither beyond the peak nor beyond the goal.
    fn part_of_step(&self, step: f32, seconds: f32, peak: f32, way: f32) -> f32 {
        if (step / seconds).abs() <= self.similar {
            return 1.0;
        }
        let per_step = 1.0 / step;
        [peak * per_step, per_step * way].into_iter().fold(1.0, nearer)
    }
}

/// Limits a value to both sides of 0. If `most` is negative, the value counts as that.
pub(super) fn within(value: f32, most: f32) -> f32 {
    between(value, -most, most)
}

/// [`within`] for all three parts.
pub(super) fn limited(value: Vec3, most: Vec3) -> Vec3 {
    Vec3::new(within(value.x, most.x), within(value.y, most.y), within(value.z, most.z))
}

/// The lower of two values. If one is not a number, it is the second one, unlike with `min`.
pub(super) fn lower(first: f32, second: f32) -> f32 {
    if first < second { first } else { second }
}

/// The higher of two values. If one is not a number, it is the second one, unlike with `max`.
pub(super) fn higher(first: f32, second: f32) -> f32 {
    if first > second { first } else { second }
}

/// Like `clamp`, but limits from outside can be the wrong way around. Then the higher one is asked first.
pub(super) fn between(value: f32, low: f32, high: f32) -> f32 {
    if value > high {
        high
    } else if value < low {
        low
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use glam::Vec3;

    use super::*;

    fn level(heading: f32, speed: f32) -> Motion {
        Motion { direction: Vec3::new(0.0, 0.0, heading), speed }
    }

    #[test]
    fn who_turns_around_stops_first() {
        assert_eq!(steer(level(0.0, 0.0), level(0.0, 100.0), 50.0, 500.0, 1.0).speed, 50.0);
        let turning = steer(level(0.0, 100.0), level(PI, 100.0), 500.0, 50.0, 1.0);
        assert!((turning.speed - 50.0).abs() < 1e-3 && turning.direction.z.abs() < 1e-3, "{turning:?}");
        assert_eq!(steer(level(0.0, 100.0), level(PI, 100.0), 500.0, 50.0, 4.0), level(PI, 100.0));
    }

    #[test]
    fn turns_are_limited() {
        let limits = Limits { acceleration: 1e4, deceleration: 1e4, turn: Vec3::splat(0.5), turn_acceleration: 10.0 };
        let next = steer_and_turn(level(0.0, 100.0), level(FRAC_PI_2, 100.0), &limits, 0.1);
        assert!((next.direction.z - 0.05).abs() < 1e-4, "{next:?}");
        let standing = steer_and_turn(level(0.0, 0.0), level(FRAC_PI_2, 0.0), &limits, 0.1);
        // Who has no direction keeps the one that they had.
        assert_eq!(standing.direction.z, 0.0);

        let limits = Limits { turn: Vec3::splat(3.0), ..limits };
        assert_eq!(turn_by(0.0, 1.0, &limits, 0.1), 1.0);
        assert_eq!(turn_by(3.0, 3.0, &limits, 0.1), 3.0);
        assert_eq!(turn_by(0.5, 1.0, &limits, 0.0), 0.5);
    }

    #[test]
    fn values_get_to_their_target() {
        let following = Following { acceleration: 100.0, fastest: 50.0, near: 0.01, similar: 0.01 };
        let (mut position, mut speed) = (0.0, 0.0);
        let target = Target { position: 40.0, speed: 0.0 };
        let mut highest = 0.0_f32;
        for _ in 0..180 {
            let next = following.next(position, speed, target, 1.0 / 60.0);
            (speed, position) = ((next - position) * 60.0, next);
            highest = highest.max(position);
        }
        assert!((position - 40.0).abs() < 0.1 && highest < 40.5, "{position}, {highest}");
    }

    #[test]
    fn frames_count_for_their_length() {
        assert_eq!([1.0 / 30.0, 1.0 / 60.0, 1.0].map(|seconds| part_in_frame(0.5, seconds)), [0.5, 0.25, 1.0]);
        assert_eq!(part_way(10.0, 20.0, 0.25), 12.5);
        // Limits that are the wrong way around.
        assert_eq!([0.5, 2.0].map(|value| between(value, 1.0, 0.0)), [0.0; 2]);
    }
}
