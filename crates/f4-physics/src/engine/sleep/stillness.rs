//! Whether a motion has stood still for long enough to rest.

use std::array;

use glam::{Quat, Vec3};

use crate::engine::motion::{Motion, Rest};

/// What a motion did since it was last looked at, by which it may come to rest.
///
/// A motion is looked at every few steps. Each time it is about where it was the last time, it has stood still once more,
/// and then it is looked at less and less often. See [`Motion::watch`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    /// Where its center was, in parts of 1,024 of a meter. Whole meters are not known.
    place: [i32; 3],
    /// How it was turned, in steps of [`STEPS_OF_AXES`].
    axes: [i32; 4],
    /// Whether it goes on in one direction: up to 32,767 if it always did, and less than 0 if it goes back and forth.
    course: i16,
    /// The [magnitudes](magnitude) of its highest speed, for the last sights and those before.
    speeds: [u8; 2],
}

/// How many steps are between two sights at first.
const STEPS: u8 = 4;
/// How many sights belong together. After that, something is looked at half as often, and may be found to be slow.
const SIGHTS: u8 = 4;
/// How often the steps between two sights double.
const DOUBLINGS: u8 = 4;
/// After more sights than these, something may rest.
const ENOUGH: u8 = SIGHTS * DOUBLINGS;

/// How finely places are compared, in parts of a meter.
const STEPS_OF_A_METER: i32 = 1024;
/// How finely rotations are compared, for each of the four numbers of one.
const STEPS_OF_AXES: f32 = 128.0 / 1.1;
/// How far something may have moved between two sights, in meters.
const LONGEST_WAY: f32 = 0.05;
/// How far its rotation may be from the one before, as the distance between two quaternions. It is about 6 degrees.
const LARGEST_TURN: f32 = 0.05;

/// What was slower than this during some sights can rest after them, in meters a second.
const SLOW: u8 = magnitude(0.0175);
/// What goes on in one direction only rests if it was slower than this, in meters a second.
const SLOW_ON_ITS_WAY: u8 = magnitude(0.035);
/// Something that suddenly becomes faster than this, in meters a second, and about 8 times as fast as before, was hit.
const HIT: u8 = magnitude(0.016);
const FASTER_BY_A_HIT: u8 = 6;

/// How much of [`Seen::course`] stands for going on in one direction during the first sights. Later it takes more.
const GOES_ON: i32 = 26_623;
/// What goes back and forth more than this only trembles, and can rest however fast it is.
const TREMBLES: i32 = -26_213;
const ALWAYS: i32 = i16::MAX as i32;

impl Default for Seen {
    /// Nothing was seen yet, which counts as being at the origin.
    fn default() -> Self {
        Self { place: [0; 3], axes: part_of_turn(Quat::IDENTITY), course: 0, speeds: [0; 2] }
    }
}

impl Motion {
    /// Looks after a step whether the motion stands still. `before` is the velocity of its step before that.
    ///
    /// It stands still if it is about in the same place at 17 sights, the first ones 4 steps from each other and the last
    /// ones 64. After four, eight or twelve of them, it is enough if it was slow or only trembled.
    pub fn watch(&mut self, before: Vec3) {
        let Rest { steps, sights, seen } = &mut self.rest;
        let Some(known) = *sights else { return };
        let mut count = known;
        let steps_before = u32::from(*steps);
        *steps = steps.wrapping_add(1);

        let doublings = (known.saturating_sub(1) / SIGHTS).min(DOUBLINGS);
        let between = u32::from(STEPS) << doublings;
        if known > 0 {
            seen.follow(before, self.last_velocity, between);
            if seen.was_hit(
                known,
                magnitude_of_square(self.last_velocity.length_squared()),
                steps_before == 2 * between,
            ) {
                count = 0;
            }
        }
        if !u32::from(*steps).is_multiple_of(between) {
            *sights = Some(count);
            return;
        }

        let (place, axes) = (part_of_meter(self.center), part_of_turn(self.axes));
        let mut is_still = seen.is_near(place, axes);
        let ends_a_round = count > 0 && count.is_multiple_of(SIGHTS);
        if is_still && count == 0 {
            (*steps, seen.course, seen.speeds) = (0, 0, [0; 2]);
        } else if is_still && ends_a_round {
            match seen.pace(doublings) {
                Pace::GoesOn => is_still = count != ENOUGH || seen.is_slower_than(SLOW_ON_ITS_WAY),
                Pace::Rests => count = ENOUGH,
                Pace::Moves => {}
            }
            if is_still {
                seen.speeds[0] = if count >= ENOUGH { seen.speeds[1] } else { 0 };
                (*steps, seen.course) = (0, 0);
            }
        }
        if !is_still || ends_a_round {
            (seen.place, seen.axes) = (place, axes);
        }
        // The largest number stands for what never rests.
        *sights = Some(if is_still { (count + 1).min(u8::MAX - 1) } else { 0 });
    }
}

impl Rest {
    /// Whether it has stood still for long enough. It rests as soon as all that is near it has, too.
    pub fn is_enough(&self) -> bool {
        self.sights.is_some_and(|sights| sights > ENOUGH)
    }
}

/// How something moved during some sights that belong together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pace {
    /// It goes on in one direction, even if that is too slow to see.
    GoesOn,
    /// It was slow, or trembled.
    Rests,
    Moves,
}

impl Seen {
    /// Adds whether a step went in the same direction as the one before.
    fn follow(&mut self, before: Vec3, now: Vec3, between: u32) {
        if now == Vec3::ZERO {
            return;
        }
        let sameness = before.normalize_or_zero().dot(now.normalize()) / (between * u32::from(SIGHTS)) as f32;
        let sum = i32::from(self.course) + (sameness * ALWAYS as f32 + 0.5) as i32;
        self.course = sum.clamp(i16::MIN.into(), i16::MAX.into()) as i16;
    }

    /// Takes a speed into the highest ones, which begin anew after two sights, and says whether something was hit.
    fn was_hit(&mut self, sights: u8, speed: u8, begins: bool) -> bool {
        let half = usize::from((sights - 1) / 2 % 2);
        let before = self.speeds[1 - half];
        if sights <= ENOUGH {
            self.speeds[half] = if begins { speed } else { self.speeds[half].max(speed) };
        }
        sights > 2 && speed > HIT && speed > before.saturating_add(FASTER_BY_A_HIT)
    }

    /// Whether something is about where it was at the last sight.
    fn is_near(&self, place: [i32; 3], axes: [i32; 4]) -> bool {
        const LONGEST: f32 = LONGEST_WAY * STEPS_OF_A_METER as f32;
        const LARGEST: f32 = LARGEST_TURN * STEPS_OF_AXES;

        let apart = |axis: usize| {
            let apart = (self.place[axis] - place[axis]).abs();
            // The end of a meter is beside the beginning of the next one.
            apart.min(STEPS_OF_A_METER - apart)
        };
        let squares = |apart: &[i32]| apart.iter().map(|apart| apart * apart).sum::<i32>() as f32;
        let turned: [i32; 4] = array::from_fn(|axis| self.axes[axis] - axes[axis]);
        squares(&[0, 1, 2].map(apart)) <= LONGEST * LONGEST && squares(&turned) <= LARGEST * LARGEST
    }

    fn pace(&self, doublings: u8) -> Pace {
        let course = i32::from(self.course);
        if course > ALWAYS - ((ALWAYS - GOES_ON) >> doublings) {
            Pace::GoesOn
        } else if course < TREMBLES || self.is_slower_than(SLOW) {
            Pace::Rests
        } else {
            Pace::Moves
        }
    }

    fn is_slower_than(&self, speed: u8) -> bool {
        self.speeds.iter().all(|&own| own < speed)
    }
}

/// How large a speed is. Two speeds have the same number if they are about the same, and the next one begins at 1.4 times
/// as much.
const fn magnitude(speed: f32) -> u8 {
    magnitude_of_square(speed * speed)
}

/// The same for the square of a speed.
const fn magnitude_of_square(square: f32) -> u8 {
    const DIGITS: u32 = f32::MANTISSA_DIGITS - 1;
    // This leaves the exponent, as nothing squared is below 0.
    (square.to_bits() >> DIGITS) as u8
}

/// Where a point is in its meter, in parts of 1,024.
fn part_of_meter(point: Vec3) -> [i32; 3] {
    point.to_array().map(|meters| (meters * STEPS_OF_A_METER as f32) as i32 & (STEPS_OF_A_METER - 1))
}

/// The numbers of a rotation, as whole steps.
fn part_of_turn(turn: Quat) -> [i32; 4] {
    turn.to_array().map(|part| (part * STEPS_OF_AXES) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{properties::Properties, weight::Weight};

    /// A motion that begins to count with 0, and how many steps it takes until it may rest, if it does within 1,000.
    fn steps_until_rest(mut go: impl FnMut(usize, &mut Motion)) -> Option<usize> {
        let mut motion = Motion::new(&Weight::NONE, Properties::MOVING);
        (1..=1000).find(|&step| {
            let before = motion.last_velocity;
            go(step, &mut motion);
            motion.watch(before);
            motion.rest.is_enough()
        })
    }

    #[test]
    fn what_does_not_move_rests_after_five_sights() {
        // One sight finds where it is, and after four more that are 4 steps apart it was slow.
        assert_eq!(steps_until_rest(|_, _| {}), Some(20));
        // Far away from the origin it is not where it is thought to be at first, so that takes one sight more.
        assert_eq!(steps_until_rest(|_, motion| motion.center = Vec3::splat(3.5)), Some(24));
        // But a whole number of meters is not seen.
        assert_eq!(steps_until_rest(|_, motion| motion.center = Vec3::splat(-3.0)), Some(20));
    }

    #[test]
    fn what_trembles_rests_but_later() {
        // It goes back and forth by less than 5 centimeters, at 1 meter a second.
        let trembles = |step: usize, motion: &mut Motion| {
            motion.last_velocity = if step.is_multiple_of(2) { Vec3::X } else { Vec3::NEG_X };
            motion.center.x = if step.is_multiple_of(2) { 0.5 } else { 0.49 };
        };
        assert_eq!(steps_until_rest(trembles), Some(24));
        // If it turns to each side for two steps, it does not seem to. Then 4 * (4 + 8 + 16 + 32) steps are needed, after
        // one sight more.
        let sways = |step: usize, motion: &mut Motion| {
            motion.last_velocity = if step % 4 < 2 { Vec3::X } else { Vec3::NEG_X };
        };
        assert_eq!(steps_until_rest(sways), Some(4 + 4 * (4 + 8 + 16 + 32)));
    }

    #[test]
    fn what_goes_on_never_rests() {
        // 6 centimeters in 4 steps are too many, and so are they from one meter to the next.
        assert_eq!(steps_until_rest(|step, motion| motion.center.y = step as f32 * 0.015), None);
        // It hardly moves, but is known to be fast: whatever it is in, such as a lift, takes it along.
        let pushed = |_: usize, motion: &mut Motion| motion.last_velocity = Vec3::Z * 0.05;
        assert_eq!(steps_until_rest(pushed), None);
        // A turn of 0.02 radians each step is 0.04 in the numbers of a rotation after 4, and 0.08 after 8.
        assert_eq!(steps_until_rest(|step, motion| motion.axes = Quat::from_rotation_z(step as f32 * 0.02)), None);
    }

    #[test]
    fn a_hit_begins_the_count_anew() {
        // It finds anew where it is at step 20.
        let hit = |step: usize, motion: &mut Motion| {
            motion.last_velocity = if step == 17 { Vec3::X } else { Vec3::ZERO };
        };
        assert_eq!(steps_until_rest(hit), Some(20 + 16));
        // What may never rest is not looked at.
        assert_eq!(steps_until_rest(|_, motion| motion.rest.sights = None), None);
    }

    #[test]
    fn speeds_are_known_to_about_a_third() {
        let speeds = [0.0, 0.01, 0.0157, 0.0175, 0.022, 0.03, 0.0313, 1.0];
        assert_eq!(speeds.map(magnitude), [0, 113, 115, 115, 115, 116, 117, 127]);
        assert_eq!([SLOW, SLOW_ON_ITS_WAY, HIT], [115, 117, 115]);
    }
}
