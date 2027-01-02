//! People on stairs. They go at a speed at which the steps do not stop them.
//!
//! Who is on stairs bumps into the steps all the time. So as long as they are, the caller does not count it as the end
//! of a path that something is in the way.

use f4_core::settings::settings;
use f4_navigation::walk::{Plan, speed::SLOWEST};

settings! {
    /// How people climb stairs.
    pub struct StairSettings {
        /// The slowest that somebody goes on stairs.
        slowest: f32 = Ini("fMinStairSpeed:Pathfinding", 80.0),
    }
}

/// Makes somebody fast enough for the stairs that they are on. Who stands goes on standing. With `is_blocked`, as
/// something is in the way, they are not to get slower toward the goal either.
pub fn keep_going(plan: &mut Plan, is_blocked: bool, settings: &StairSettings) {
    let StairSettings { slowest } = *settings;
    if plan.motion.speed >= SLOWEST {
        plan.motion.speed = plan.motion.speed.max(slowest);
    }
    if let Some(goal) = plan.goal.as_mut().filter(|_| is_blocked) {
        goal.speed = goal.speed.max(slowest);
    }
}

#[cfg(test)]
mod tests {
    use f4_navigation::walk::{Ahead, Motion};

    use super::*;

    #[test]
    fn nobody_creeps_on_stairs() {
        let speeds = |speed, is_blocked| {
            let motion = Motion { speed, ..Motion::default() };
            let mut plan = Plan { motion, goal: Some(Ahead::default()), ..Plan::default() };
            keep_going(&mut plan, is_blocked, &StairSettings::default());
            (plan.motion.speed, plan.goal.unwrap().speed)
        };
        assert_eq!([4.0, 5.0, 90.0].map(|speed| speeds(speed, false)), [(4.0, 0.0), (80.0, 0.0), (90.0, 0.0)]);
        assert_eq!(speeds(0.0, true), (0.0, 80.0));
    }
}
