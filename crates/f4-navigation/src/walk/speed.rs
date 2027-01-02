//! How fast somebody can go, and how long it takes to get faster or slower.
//!
//! Speeds are in game units per second, and angles in radians. A *pace* says how fast somebody goes in a way that fits
//! everybody: 1 is walking, and 2 is running.

use std::f32::consts::{PI, TAU};

use f4_core::maths;
use f4_forms::movement::Speeds;
use glam::Vec3;

use super::{Motion, angles::wrapped};

/// Who is slower does not move.
pub const SLOWEST: f32 = 5.0;
/// Who turns more slowly does not turn: a degree per second.
pub const SLOWEST_TURN: f32 = PI / 180.0;

/// The place of each direction and axis in [`Speeds`].
#[derive(Clone, Copy, Debug)]
enum Way {
    Left,
    Right,
    Forward,
    Back,
    Pitch,
    Roll,
    Heading,
}

/// Speeds in one direction or around one axis.
#[derive(Clone, Copy, Debug)]
struct Gaits {
    walking: f32,
    running: f32,
    sprinting: f32,
}

impl Gaits {
    fn of(speeds: &Speeds, way: Way) -> Self {
        let [_, walking, running, sprinting] = speeds[way as usize];
        Self { walking, running, sprinting }
    }

    /// The speed at a pace. Beyond running, each whole pace adds the speed of running.
    fn at(self, pace: f32) -> f32 {
        if pace <= 1.0 {
            pace * self.walking
        } else if pace <= 2.0 {
            self.between(pace)
        } else {
            (pace - 1.0) * self.running
        }
    }

    /// The same for turning: nobody turns more slowly than while they walk, or faster than while they run.
    fn at_most(self, pace: f32) -> f32 {
        if pace <= 1.0 {
            self.walking
        } else if pace <= 2.0 {
            self.between(pace)
        } else {
            self.running
        }
    }

    fn between(self, pace: f32) -> f32 {
        (2.0 - pace) * self.walking + (pace - 1.0) * self.running
    }
}

/// The speed of somebody who walks forward.
pub fn walking(speeds: &Speeds) -> f32 {
    Gaits::of(speeds, Way::Forward).walking
}

/// The speed of somebody who runs forward.
pub fn running(speeds: &Speeds) -> f32 {
    Gaits::of(speeds, Way::Forward).running
}

/// The speed of somebody who sprints.
pub fn sprinting(speeds: &Speeds) -> f32 {
    Gaits::of(speeds, Way::Forward).sprinting
}

/// The pace of somebody who goes forward at a speed.
///
/// Who is faster than running has more than 2: for twice the speed of running it is 3.
pub fn pace(speeds: &Speeds, speed: f32) -> f32 {
    let Gaits { walking, running, .. } = Gaits::of(speeds, Way::Forward);
    if speed <= walking {
        if walking > 0.0 { speed / walking } else { 0.0 }
    } else if speed >= running {
        if running > 0.0 { speed / running + 1.0 } else { 0.0 }
    } else {
        (speed - walking) / (running - walking) + 1.0
    }
}

/// The speed of somebody who goes forward at a pace.
pub fn at_pace(speeds: &Speeds, pace: f32) -> f32 {
    Gaits::of(speeds, Way::Forward).at(pace)
}

/// Like [`at_pace`], but who sprints and wants to run at least goes as fast as they can.
pub fn sprinting_at_pace(speeds: &Speeds, pace: f32) -> f32 {
    /// A little less than running, as the pace comes from a stick.
    const RUNNING: f32 = 1.99;
    if pace >= RUNNING { sprinting(speeds) } else { at_pace(speeds, pace) }
}

/// How fast somebody gets faster or slower who does so at a part of their running speed per second.
pub fn acceleration(speeds: &Speeds, part: f32) -> f32 {
    part * running(speeds)
}

/// The speed for a velocity, seen from the body, that was meant for going forward. To the sides and back, people are
/// slower.
pub fn in_direction(speeds: &Speeds, velocity: Vec3) -> f32 {
    let direction = maths::direction(velocity);
    let [sideways, ahead] = [direction.x.abs(), direction.y.abs()];
    if sideways + ahead <= 0.0 {
        return 0.0;
    }
    let pace = pace(speeds, velocity.length());
    let sideways = Gaits::of(speeds, side(direction.x)).at(pace) * sideways;
    let ahead = Gaits::of(speeds, front(direction.y)).at(pace) * ahead;
    (ahead * ahead + sideways * sideways).sqrt()
}

/// The speed for a direction, seen from the body, that is as long as the pace. Unlike [`in_direction`], it weighs the
/// speeds to the side and ahead by how much one goes there.
pub fn at_pace_in_direction(speeds: &Speeds, direction: Vec3) -> f32 {
    let pace = direction.length();
    if pace <= 0.0 {
        return 0.0;
    }
    let [right, forward] = [direction.x, direction.y].map(|part| part * (1.0 / pace));
    let [running, walking] = match pace {
        _ if pace >= 2.0 => [1.0, 0.0],
        _ if pace <= 1.0 => [0.0, pace],
        _ => [pace - 1.0, 1.0 - (pace - 1.0)],
    };
    let speed = |way| {
        let gaits = Gaits::of(speeds, way);
        gaits.walking * walking + gaits.running * running
    };
    let weights = forward.abs() + right.abs();
    (speed(side(right)) * right.abs() + speed(front(forward)) * forward.abs()) * (1.0 / weights)
}

fn side(right: f32) -> Way {
    if right >= 0.0 { Way::Right } else { Way::Left }
}

fn front(forward: f32) -> Way {
    if forward < 0.0 { Way::Back } else { Way::Forward }
}

/// Whether somebody can go sideways, to one side at least.
pub fn can_strafe(speeds: &Speeds) -> bool {
    [Way::Left, Way::Right].into_iter().any(|way| {
        let Gaits { walking, running, .. } = Gaits::of(speeds, way);
        walking >= SLOWEST && running >= SLOWEST
    })
}

/// Whether somebody can go backwards at all.
pub fn can_go_back(speeds: &Speeds) -> bool {
    let Gaits { walking, running, .. } = Gaits::of(speeds, Way::Back);
    walking >= SLOWEST || running >= SLOWEST
}

/// How much somebody walks and how much they run, such as for animations that blend the two. `motion` is seen from the body,
/// and of the four ways the closest one counts.
///
/// Who is slower than walking has less than 1 of that, and who is faster than running more than 1 of the other. Without a
/// difference between the two, it is half of each.
pub fn walking_and_running(speeds: &Speeds, motion: Motion) -> [f32; 2] {
    use std::f32::consts::FRAC_PI_4;
    let heading = wrapped(motion.direction.z);
    let (way, part) = match heading {
        heading if (-FRAC_PI_4..FRAC_PI_4).contains(&heading) => (Way::Forward, heading.cos()),
        heading if (FRAC_PI_4..3.0 * FRAC_PI_4).contains(&heading) => (Way::Right, heading.sin()),
        heading if (-3.0 * FRAC_PI_4..-FRAC_PI_4).contains(&heading) => (Way::Left, -heading.sin()),
        heading => (Way::Back, -heading.cos()),
    };
    let speed = motion.speed * part;
    let Gaits { walking, running, .. } = Gaits::of(speeds, way);
    if walking >= running {
        return [0.5; 2];
    }
    if speed < walking {
        [speed / walking, 0.0]
    } else if speed > running {
        [0.0, speed / running]
    } else {
        let ran = (speed - walking) / (running - walking);
        [1.0 - ran, ran]
    }
}

/// The fastest that somebody turns around each axis at a pace.
pub fn fastest_turn(speeds: &Speeds, pace: f32) -> Vec3 {
    Vec3::from([Way::Pitch, Way::Roll, Way::Heading].map(|way| Gaits::of(speeds, way).at_most(pace)))
}

/// The fastest that somebody turns who stands.
pub fn fastest_standing_turn(speeds: &Speeds) -> Vec3 {
    let [.., pitch, roll, heading] = speeds;
    Vec3::new(pitch[0], roll[0], heading[0])
}

/// The fastest that somebody turns who sprints.
pub fn fastest_sprinting_turn(speeds: &Speeds) -> Vec3 {
    Vec3::from([Way::Pitch, Way::Roll, Way::Heading].map(|way| Gaits::of(speeds, way).sprinting))
}

/// How fast turning gets faster or slower, for somebody who does so at a part of their fastest turn per second.
pub fn turn_acceleration(speeds: &Speeds, speed: f32, part: f32) -> f32 {
    fastest_turn(speeds, pace(speeds, speed)).z * part
}

/// The opposite of [`turn_acceleration`]: which part of the fastest turn an acceleration is.
pub fn part_of_fastest_turn(speeds: &Speeds, speed: f32, acceleration: f32) -> f32 {
    acceleration / fastest_turn(speeds, pace(speeds, speed)).z
}

/// Whether somebody can get to a goal without stopping, or would only go around it in a circle.
///
/// The original takes the root of a circle's width for its radius, so for most speeds the circle is much too small, and
/// the answer too often yes.
pub fn can_reach_by_turning(position: Vec3, heading: f32, speed: f32, goal: Vec3, speeds: &Speeds) -> bool {
    const TOLERANCE: f32 = 0.1;
    const PART_OF_CIRCLE: f32 = 1.0 / PI;
    let forward = Vec3::new(heading.sin(), heading.cos(), 0.0);
    // How far the goal is to the right.
    let aside = (goal.x - position.x) * forward.y - (goal.y - position.y) * forward.x;
    if aside.abs() <= TOLERANCE {
        return true;
    }
    let turn = Gaits::of(speeds, Way::Heading).at_most(pace(speeds, speed));
    if turn < SLOWEST_TURN {
        return false;
    }
    let width = TAU / turn * speed * PART_OF_CIRCLE;
    let radius = width.sqrt();
    let side = if aside < 0.0 { -1.0 } else { 1.0 };
    let center = [position.x + forward.y * radius * side, position.y + -forward.x * radius * side];
    let [x, y] = [goal.x - center[0], goal.y - center[1]];
    y * y + x * x >= width
}

/// The way and the time that it takes to change a speed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    /// How far somebody gets until then.
    pub distance: f32,
    /// How long it takes.
    pub seconds: f32,
}

impl Change {
    /// Gets from one speed to another, if somebody can. Accelerations are per second, and not negative.
    pub fn of_speed(from: f32, to: f32, acceleration: f32, deceleration: f32) -> Option<Self> {
        let difference = to - from;
        let rate = if difference >= 0.0 { acceleration } else { deceleration };
        if rate <= 0.0 {
            return None;
        }
        let seconds = difference.abs() / rate;
        Some(Self { distance: (from + difference * 0.5) * seconds, seconds })
    }

    /// Stops, if somebody can.
    pub fn to_stop(speed: f32, deceleration: f32) -> Option<Self> {
        Self::of_speed(speed, 0.0, deceleration, deceleration)
    }
}

/// The speed that somebody has after a distance who always gets faster. There is none if they get faster by less than
/// [`SLOWEST`] per second.
pub fn after(speed: f32, distance: f32, acceleration: f32) -> Option<f32> {
    let square = 2.0 * acceleration * distance + speed * speed;
    (acceleration >= SLOWEST && square >= 0.0).then(|| {
        let seconds = (square.sqrt() - speed) / acceleration;
        seconds * acceleration + speed
    })
}

/// The speed at which somebody can be so that they have another one after a distance.
///
/// There is none if they get faster or slower by less than [`SLOWEST`] per second, or if they cannot gain so much speed
/// on the way.
pub fn before(speed: f32, wanted: f32, distance: f32, acceleration: f32) -> Option<f32> {
    if acceleration.abs() < SLOWEST {
        return None;
    }
    let change = if speed > wanted { -acceleration } else { acceleration };
    let square = wanted * wanted - change * 2.0 * distance;
    (square >= 0.0).then(|| square.sqrt())
}

/// Slows a turn down so that it ends after an angle, and does not swing beyond it.
pub fn braked_turn(turn: f32, angle: f32, acceleration: f32, seconds: f32) -> f32 {
    let speed = turn.abs();
    let square = 2.0 * acceleration * wrapped(angle).abs();
    let fastest = if speed > 0.0 && square >= 0.0 { square.sqrt() } else { speed };
    let margin = seconds * 0.5 * acceleration;
    let fastest = if fastest > margin { fastest - margin } else { fastest };
    let slowed = if speed > fastest { fastest } else { speed };
    if turn < 0.0 { -slowed } else { slowed }
}

/// The fastest that somebody can go along a way that turns by an angle over a distance, if anything limits them.
///
/// `turn` is how fast they turn at its beginning, and `fastest` and `acceleration` say how fast they can.
pub fn through_curve(turn: f32, angle: f32, distance: f32, fastest: f32, acceleration: f32) -> Option<f32> {
    let mut angle_left = angle.abs();
    let mut seconds = 0.0;
    if acceleration > 0.0 {
        let mut speed = turn.abs();
        if turn * angle < 0.0 {
            // They turn to the other side and have to stop that first.
            seconds = speed / acceleration;
            angle_left += (-speed * 0.5 + speed) * seconds;
            speed = 0.0;
        }
        let per_second = 1.0 / acceleration;
        let gain = fastest - speed;
        let until_fastest = gain.abs() * per_second;
        let angle_until_fastest = (gain * 0.5 + speed) * until_fastest;
        if angle_until_fastest > angle_left {
            // The original forgets here the time that it took to stop the turn to the other side.
            seconds = ((acceleration * 2.0 * angle_left + speed * speed).sqrt() - speed) * per_second;
        } else {
            seconds += (angle_left - angle_until_fastest) / fastest + until_fastest;
        }
    }
    (seconds > 0.0).then_some(distance / seconds)
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;
    use crate::walk::fixtures::SPEEDS;

    #[test]
    fn paces_stand_for_speeds() {
        for (wanted, speed) in [(0.5, 50.0), (1.0, 100.0), (1.5, 200.0), (3.0, 600.0)] {
            assert_eq!(pace(&SPEEDS, speed), wanted);
            assert_eq!(at_pace(&SPEEDS, wanted), speed);
        }
        assert_eq!(pace(&SPEEDS, 300.0), 2.0);
        assert_eq!([1.5, 2.0].map(|pace| sprinting_at_pace(&SPEEDS, pace)), [200.0, 500.0]);
        assert_eq!([0.5, 1.5, 9.0].map(|pace| fastest_turn(&SPEEDS, pace).z), [2.0, 2.5, 3.0]);
    }

    #[test]
    fn nobody_is_as_fast_to_the_side() {
        assert_eq!(in_direction(&SPEEDS, Vec3::X * 100.0), 90.0);
        assert_eq!(in_direction(&SPEEDS, Vec3::X * -300.0), 200.0);
        assert_eq!(at_pace_in_direction(&SPEEDS, Vec3::Y * -2.0), 150.0);
        // Halfway between 90 to the right and 100 ahead.
        assert!((at_pace_in_direction(&SPEEDS, Vec3::new(1.0, 1.0, 0.0).normalize()) - 95.0).abs() < 1e-3);
        let mut only_ahead = SPEEDS;
        only_ahead[..2].fill([0.0; 4]);
        assert!(can_strafe(&SPEEDS) && !can_strafe(&only_ahead));
    }

    #[test]
    fn changes_need_time_and_way() {
        assert_eq!(Change::of_speed(0.0, 100.0, 50.0, 0.0), Some(Change { distance: 100.0, seconds: 2.0 }));
        assert_eq!(Change::to_stop(100.0, 25.0), Some(Change { distance: 200.0, seconds: 4.0 }));
        assert_eq!(Change::to_stop(100.0, 0.0), None);
        assert_eq!(after(0.0, 100.0, 50.0), Some(100.0));
        assert_eq!(before(300.0, 100.0, 120.0, 100.0), Some(34_000.0_f32.sqrt()));
        // From 0 to 100 within 20 units is too much.
        assert_eq!(before(0.0, 100.0, 120.0, 100.0), None);
    }

    #[test]
    fn turns_end_in_time() {
        assert!((braked_turn(-3.0, 0.02, 1.0, 0.0) + 0.2).abs() < 1e-6);
        assert_eq!(braked_turn(0.1, 0.02, 1.0, 0.0), 0.1);
        // Half a second and a quarter of a radian until the turn is as fast as it can be, and then three quarters more.
        assert_eq!(through_curve(0.0, 1.0, 100.0, 1.0, 2.0), Some(80.0));
        assert_eq!(through_curve(0.0, 1.0, 100.0, 1.0, 0.0), None);
    }

    #[test]
    fn who_is_close_to_a_goal_circles_around_it() {
        let can_reach = |x, y| can_reach_by_turning(Vec3::ZERO, 0.0, 300.0, Vec3::new(x, y, 0.0), &SPEEDS);
        assert!(can_reach(0.0, 20.0) && !can_reach(10.0, 0.0));
        // The circle really has a radius of 100.
        assert!(can_reach(100.0, 0.0));
    }
}
