//! Motors, which bring the frames of a joint to where they should be.

use glam::Quat;

use crate::{body::Motor, engine::solver::Pace};

/// Where the motors of a joint pull.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pull {
    /// How the first body should be turned, seen from the second one.
    pub apart: Quat,
    /// How much of their force the motors use, from 0 to 1.
    pub strength: f32,
}

/// What a joint remembers of a motor.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Memory {
    /// Where it should have been after the last step. It is not known before the first one.
    pub target: Option<f32>,
    /// How far it was from where the last step wanted it, as far as the motor was strong enough.
    pub behind: f32,
}

/// What a motor does in a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drive {
    /// How fast it should go.
    pub speed: f32,
    /// How far it is behind already.
    pub behind: f32,
}

impl Memory {
    /// Works out how fast a motor goes that is at `now` and should be at `target`.
    ///
    /// Where the joint is when the motor begins is its first target. From there, it follows the target by a part of what is
    /// left, and a little more.
    pub fn follow(&mut self, motor: &Motor, now: f32, target: f32, first: f32, pace: &Pace) -> Drive {
        let last = self.target.replace(target).unwrap_or(first);
        let left = target - last;
        let way = left * motor.speed_by_distance * pace.seconds;
        let least = motor.least_speed * pace.seconds;
        let way = if (left - way).abs() > least { way + least.copysign(left - way) } else { left };
        let most = left.abs();
        // What it is behind is made up for besides, so it does not count as going too far.
        let way = way.max(-most - self.behind).min(most - self.behind);
        Drive { speed: (way + (last - now)) * pace.steps_a_second, behind: self.behind }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOTOR: Motor =
        Motor { torque: (-1e6, 100.0), stiffness: 0.8, damping: 1.0, speed_by_distance: 5.0, least_speed: 0.2 };

    #[test]
    fn a_motor_follows_its_target() {
        let pace = Pace::new(0.01);
        let mut memory = Memory::default();
        // At first, 5 % of the way that is left, and 2 mm.
        let drive = memory.follow(&MOTOR, 0.5, 1.5, 0.5, &pace);
        assert!((drive.speed - 5.2).abs() < 1e-4, "{drive:?}");
        // The target stays, so only what is missing is left.
        let drive = memory.follow(&MOTOR, 0.9, 1.5, 0.9, &pace);
        assert!((drive.speed - 60.0).abs() < 1e-3, "{drive:?}");
        // The last little way is gone at once.
        let drive = memory.follow(&MOTOR, 1.5, 1.501, 0.0, &pace);
        assert!((drive.speed - 0.1).abs() < 1e-3, "{drive:?}");
    }

    #[test]
    fn what_a_motor_is_behind_is_not_added_twice() {
        let pace = Pace::new(0.01);
        let mut memory = Memory { target: Some(1.0), behind: 0.3 };
        let drive = memory.follow(&MOTOR, 1.0, 1.1, 0.0, &pace);
        assert!((drive.speed + 20.0).abs() < 1e-3 && drive.behind == 0.3, "{drive:?}");
    }
}
