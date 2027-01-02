//! Motors, which bring the frames of a joint to where they should be.

use glam::Quat;

use crate::{BodyKey, body::Motor, engine::solver::Pace};

/// Where the motors of a joint pull.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pull {
    /// How the first body should be turned, seen from the second one.
    pub apart: Quat,
    /// How much of their force the motors use, from 0 to 1.
    pub strength: f32,
}

impl Pull {
    /// Where the motors of a joint between two bodies pull, if a pose of their system says how both are turned. The world
    /// is not turned.
    pub fn towards(drive: &crate::Drive, members: &[BodyKey], bodies: (BodyKey, Option<BodyKey>)) -> Option<Self> {
        let turned = |body: BodyKey| drive.rotations.get(members.iter().position(|member| *member == body)?).copied();
        let second = bodies.1.map_or(Some(Quat::IDENTITY), turned)?;
        Some(Self { apart: second.conjugate() * turned(bodies.0)?, strength: drive.strength })
    }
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
    /// If the target moves, the motor goes along at once. What it is away from the target of the last step is made up for
    /// by a part, and a little more. Before its first step, that target was at `first`.
    pub fn follow(&mut self, motor: &Motor, now: f32, target: f32, first: f32, pace: &Pace) -> Drive {
        let last = self.target.replace(target).unwrap_or(first);
        let left = last - now;
        let way = left * motor.speed_by_distance * pace.seconds;
        let least = motor.least_speed * pace.seconds;
        let way = if (left - way).abs() > least { way + least.copysign(left - way) } else { left };
        // What it is behind is made up for besides, so both together go no further than what is left.
        let most = left.abs();
        let way = way.max(-most - self.behind).min(most - self.behind);
        Drive { speed: (way + (target - last)) * pace.steps_a_second, behind: self.behind }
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
        // It begins where it is, so it goes the whole way of its target.
        let drive = memory.follow(&MOTOR, 0.5, 1.5, 0.5, &pace);
        assert!((drive.speed - 100.0).abs() < 1e-3, "{drive:?}");
        // The target stays. It makes up for 5 % of what is left, and 2 mm.
        let drive = memory.follow(&MOTOR, 0.9, 1.5, 0.0, &pace);
        assert!((drive.speed - 3.2).abs() < 1e-4, "{drive:?}");
        // The last little way is gone at once.
        let drive = memory.follow(&MOTOR, 1.499, 1.5, 0.0, &pace);
        assert!((drive.speed - 0.1).abs() < 1e-3, "{drive:?}");
    }

    #[test]
    fn what_a_motor_is_behind_is_not_added_twice() {
        let pace = Pace::new(0.01);
        let mut memory = Memory { target: Some(1.0), behind: 0.3 };
        // 0.1 is left, but 0.3 come anyway.
        let drive = memory.follow(&MOTOR, 0.9, 1.0, 0.0, &pace);
        assert!((drive.speed + 20.0).abs() < 1e-3 && drive.behind == 0.3, "{drive:?}");
    }
}
