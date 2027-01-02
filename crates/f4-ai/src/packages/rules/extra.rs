//! What a single step of a package is about.

use super::kind::{Action, Kind};

/// Where somebody goes in a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    /// The place of the package.
    Place,
    /// Who or what the package is about.
    Target,
}

/// How far from nowhere in particular somebody may stop, in game units.
pub const USUAL_RADIUS: f32 = 128.0;

impl Action {
    /// Where somebody goes in a step, if they go anywhere. Steps count from 0, and after the last one is nothing.
    pub const fn goal(self, step: u32) -> Option<Goal> {
        let goal = match (self, step) {
            (
                Self::Travel
                | Self::Wander
                | Self::FindAndActivate
                | Self::Acquire
                | Self::Sleep
                | Self::Eat
                | Self::AmbushFollow
                | Self::Dialogue
                | Self::TalkToDead
                | Self::FindPerson
                | Self::Mount
                | Self::AcquireAny
                | Self::Ambush
                | Self::Sandbox,
                0,
            )
            | (Self::UseItemAt | Self::UseWeapon, 1)
            | (Self::UseWeapon, 2) => Goal::Place,
            (
                Self::FollowWithEscort
                | Self::EscortObject
                | Self::Alarm
                | Self::Activate
                | Self::Trespass
                | Self::Accompany
                | Self::UseItemAt
                | Self::UseWeapon
                | Self::Follow,
                0,
            )
            | (
                Self::Wander
                | Self::FindAndActivate
                | Self::Acquire
                | Self::FollowWithEscort
                | Self::AmbushFollow
                | Self::EscortPerson
                | Self::EscortObject
                | Self::Alarm
                | Self::Activate
                | Self::FindPerson
                | Self::AcquireAny
                | Self::Ambush,
                1,
            )
            | (
                Self::Sleep | Self::Eat | Self::AmbushFollow | Self::EscortPerson | Self::FindPerson | Self::AcquireAny,
                2,
            )
            | (Self::EscortPerson, 3) => Goal::Target,
            _ => return None,
        };
        Some(goal)
    }

    /// Whether somebody walks around in a step, as they do while they wait for a bed or for food too.
    pub const fn wanders(self, step: u32) -> bool {
        matches!((self, step), (Self::Wander, 1) | (Self::Sleep | Self::Eat | Self::AcquireAny, 2))
    }

    /// How near to their goal somebody has to come in a step, in game units. `place` and `target` say it for both goals,
    /// if the package has them.
    pub fn goal_radius(
        self,
        step: u32,
        place: impl FnOnce() -> Option<f32>,
        target: impl FnOnce() -> Option<f32>,
    ) -> f32 {
        let radius = match self.goal(step) {
            Some(Goal::Place) => place(),
            Some(Goal::Target) => target(),
            None => None,
        };
        radius.unwrap_or(USUAL_RADIUS)
    }
}

impl Kind {
    /// Whether somebody with a package of this kind looks for whoever attacked them, in a step of what they do.
    pub fn searches_for_attacker(self, action: Action, step: u32) -> bool {
        self == Self::SearchForAttacker && action == Action::Search && step == 0
    }
}
