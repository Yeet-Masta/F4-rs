//! The path of somebody, as those ask for it who let them sprint.

use f4_navigation::{
    follow::{
        Now,
        walker::{Follower, Walked},
    },
    walk::choice::{Path, PathPlace, TurnInPlace},
};
use glam::Vec3;

use crate::movement::agents::sprint::{SprintPath, Sprinter};

/// The path of somebody who follows one on foot.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ways<'a, A> {
    pub(super) follower: &'a Follower<A>,
    pub(super) walked: Walked<'a, A>,
    pub(super) now: &'a Now<'a>,
}

impl<A: Copy> Path for Ways<'_, A> {
    fn direction(&self) -> Option<Vec3> {
        self.walked.direction()
    }

    fn after(&self, distance: f32) -> Option<PathPlace> {
        self.walked.after(distance)
    }

    fn closest(&self, position: Vec3) -> Option<(PathPlace, f32)> {
        self.walked.closest(position)
    }

    fn turn_in_place(&self) -> Option<TurnInPlace> {
        self.walked.turn_in_place()
    }

    fn direction_after(&self, distance: f32) -> Option<Vec3> {
        self.walked.direction_after(distance)
    }
}

impl<A: Copy> SprintPath for Ways<'_, A> {
    fn speed_for(&self, sprinter: &Sprinter) -> Option<f32> {
        let Sprinter { speed, turn, fastest_turn, turn_acceleration, deceleration, distance } = *sprinter;
        let turn = [turn, turn_acceleration, fastest_turn];
        self.follower.fastest_through_curves(speed, turn, deceleration, distance, self.now)
    }
}
