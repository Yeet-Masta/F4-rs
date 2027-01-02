//! Which parts run together, by who or what moves somebody.

use f4_navigation::walk::{correction::Correction, player::Control};

use super::parts::{Part, Stage};

/// The parts that somebody has, whether they run or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Detail {
    /// Everything that walks. That is for those who are close to the player.
    Near,
    /// Only what gets them along a path that nobody sees.
    Far,
}

impl Detail {
    /// All parts that somebody has, in the order of saves.
    pub fn parts(self, can_fly: bool) -> impl Iterator<Item = Part> {
        const NEAR: [Part; 29] = [
            Part::Sprint,
            Part::PlayerActions,
            Part::PlannedMotion,
            Part::PlannedTurn,
            Part::PlannedSpeed,
            Part::PlannedDirection,
            Part::Follower,
            Part::Gaze,
            Part::Flyer,
            Part::FlightTurn,
            Part::Animation,
            Part::Ahead,
            Part::Player,
            Part::Bounds,
            Part::Progress,
            Part::Others,
            Part::Clearance,
            Part::Glide,
            Part::Attached,
            Part::Forced,
            Part::Ordered,
            Part::SeenUncorrected,
            Part::SeenOnPath,
            Part::Stairs,
            Part::Warp,
            Part::Approach,
            Part::AddedAnimation,
            Part::Planned,
            Part::Steering,
        ];
        const FAR: [Part; 2] = [Part::Traveler, Part::Flyer];
        let all: &[Part] = if self == Self::Near { &NEAR } else { &FAR };
        let flies = |part: Part| matches!(part, Part::PlannedMotion | Part::Flyer | Part::FlightTurn);
        all.iter().copied().filter(move |&part| can_fly || !flies(part))
    }

    /// The stages that run these parts, in the order of saves.
    pub const fn stages(self) -> &'static [Stage] {
        match self {
            Self::Near => &[Stage::Paths, Stage::Plans, Stage::Steps, Stage::Nudges, Stage::Last],
            Self::Far => &[Stage::Paths, Stage::Plans],
        }
    }
}

/// The parts that run together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Set {
    /// Somebody walks by themselves, along a path if there is one.
    Walks,
    /// Somebody follows a path that is given, and looks after nothing else.
    FollowsFixedPath,
    /// Somebody flies.
    Flies,
    /// Somebody goes where a script says.
    Ordered,
    /// Somebody steps as a script says.
    Forced,
    /// Somebody is carried along by something else.
    Attached,
    /// The hands of the player move somebody.
    Played,
    /// The same, while the end of an animation is still corrected.
    PlayedAfterAnimation,
    /// An animation moves somebody, and is corrected so that it ends at a place.
    Animated,
    /// The same, but they look at something meanwhile.
    AnimatedFacing,
    /// An animation moves somebody, and is corrected by a fixed way.
    AnimatedByWay,
    /// An animation moves the player.
    PlayerAnimated,
    /// An animation moves somebody, and they turn by themselves.
    AnimatedTurning,
    /// An animation moves the player, and their hands turn them.
    PlayerAnimatedTurning,
    /// An animation moves somebody, and they turn as a script says.
    ForcedAnimatedTurning,
    /// Somebody far away follows a path.
    Travels,
    /// Somebody far away follows a path in the air.
    FliesFar,
}

/// As whom a part sees somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Seen {
    /// As they are.
    #[default]
    AsTheyAre,
    /// Without the correction of their animation: [`Part::SeenUncorrected`].
    Uncorrected,
    /// At the closest place of their path, and without the correction: [`Part::SeenOnPath`].
    OnPath,
}

impl Set {
    /// All of them.
    pub const ALL: [Self; 17] = [
        Self::Walks,
        Self::FollowsFixedPath,
        Self::Flies,
        Self::Ordered,
        Self::Forced,
        Self::Attached,
        Self::Played,
        Self::PlayedAfterAnimation,
        Self::Animated,
        Self::AnimatedFacing,
        Self::AnimatedByWay,
        Self::PlayerAnimated,
        Self::AnimatedTurning,
        Self::PlayerAnimatedTurning,
        Self::ForcedAnimatedTurning,
        Self::Travels,
        Self::FliesFar,
    ];

    /// The set for somebody whom an animation moves completely, by how it is corrected.
    pub fn animated(correction: Option<&Correction>) -> Self {
        match correction {
            Some(Correction::ToGoal { keeps_facing: true, .. }) => Self::AnimatedFacing,
            Some(Correction::By { .. }) => Self::AnimatedByWay,
            Some(Correction::ToGoal { keeps_facing: false, .. }) | None => Self::Animated,
        }
    }

    /// The parts that run in a stage, in their order.
    ///
    /// In the original, those that look after the path and those that plan run in an order that depends on the sets that
    /// somebody had before. Nothing that comes out of them depends on it.
    pub const fn parts(self, stage: Stage) -> &'static [Part] {
        match stage {
            Stage::Paths => self.keepers(),
            Stage::Plans => self.planners(),
            Stage::Steps => self.steps(),
            Stage::Nudges => self.nudgers(),
            Stage::Last => &[],
        }
    }

    const fn keepers(self) -> &'static [Part] {
        use Part::{Ahead, Bounds, Clearance, Flyer, Follower, Others, Progress, Traveler};
        match self {
            Self::Walks => &[Follower, Others, Bounds, Progress, Clearance, Ahead],
            Self::FollowsFixedPath => &[Follower],
            Self::Flies | Self::FliesFar => &[Flyer],
            Self::Travels => &[Traveler],
            Self::Animated | Self::AnimatedFacing | Self::AnimatedByWay => &[Clearance, Others],
            Self::AnimatedTurning => &[Follower, Others, Ahead, Clearance],
            Self::Ordered
            | Self::Forced
            | Self::Attached
            | Self::Played
            | Self::PlayedAfterAnimation
            | Self::PlayerAnimated
            | Self::PlayerAnimatedTurning
            | Self::ForcedAnimatedTurning => &[],
        }
    }

    const fn planners(self) -> &'static [Part] {
        use Part::{Bounds, Flyer, Follower, Gaze, Ordered, Others, Traveler, Warp};
        match self {
            Self::Walks => &[Follower, Others, Bounds, Gaze, Warp],
            Self::FollowsFixedPath => &[Follower],
            Self::Flies | Self::FliesFar => &[Flyer],
            Self::Travels => &[Traveler],
            Self::Ordered => &[Ordered],
            Self::Animated | Self::AnimatedFacing | Self::AnimatedByWay => &[Gaze, Others, Warp],
            Self::AnimatedTurning => &[Follower, Gaze, Others, Warp],
            Self::Forced
            | Self::Attached
            | Self::Played
            | Self::PlayedAfterAnimation
            | Self::PlayerAnimated
            | Self::PlayerAnimatedTurning
            | Self::ForcedAnimatedTurning => &[],
        }
    }

    const fn steps(self) -> &'static [Part] {
        use Part::{
            Animation, FlightTurn, Flyer, Follower, Forced, Planned, PlannedMotion, Player, PlayerActions, Sprint,
            Stairs, Steering,
        };
        match self {
            Self::Walks => &[Planned, Follower, Stairs, Sprint, Steering],
            Self::FollowsFixedPath => &[Follower, Stairs, Steering],
            Self::Flies => &[Planned, Flyer, FlightTurn, PlannedMotion],
            Self::Ordered => &[Planned, Stairs, Sprint, Steering],
            Self::Forced => &[Forced],
            Self::Played | Self::PlayedAfterAnimation => &[Player, PlayerActions],
            Self::Animated | Self::AnimatedFacing | Self::AnimatedByWay => &[Planned, Sprint, Animation],
            Self::AnimatedTurning => &[Planned, Follower, Sprint, Animation, Steering],
            Self::PlayerAnimated | Self::PlayerAnimatedTurning => &[Player, PlayerActions, Animation],
            Self::ForcedAnimatedTurning => &[Forced, Animation],
            Self::Attached | Self::Travels | Self::FliesFar => &[],
        }
    }

    const fn nudgers(self) -> &'static [Part] {
        use Part::{Approach, Attached, Follower, Glide, Player, Steering};
        match self {
            Self::Walks | Self::FollowsFixedPath | Self::AnimatedTurning => &[Follower, Steering],
            Self::Ordered => &[Steering],
            Self::Attached => &[Attached],
            Self::Animated | Self::AnimatedFacing => &[Approach],
            Self::PlayerAnimated => &[Approach, Player],
            Self::AnimatedByWay => &[Glide],
            Self::Played | Self::PlayerAnimatedTurning => &[Player],
            Self::PlayedAfterAnimation => &[Player, Glide],
            Self::Flies | Self::Forced | Self::ForcedAnimatedTurning | Self::Travels | Self::FliesFar => &[],
        }
    }

    /// Whether a part runs in any stage, or changes how others see somebody.
    pub fn has(self, part: Part) -> bool {
        match part {
            Part::SeenOnPath => self == Self::AnimatedTurning,
            Part::SeenUncorrected => {
                self.is_animated()
                    || matches!(self, Self::AnimatedTurning | Self::PlayerAnimatedTurning)
                    || self == Self::ForcedAnimatedTurning
            }
            _ => Stage::ALL.into_iter().any(|stage| self.parts(stage).contains(&part)),
        }
    }

    /// Whether an animation moves somebody, and they do not turn by themselves.
    const fn is_animated(self) -> bool {
        matches!(self, Self::Animated | Self::AnimatedFacing | Self::AnimatedByWay | Self::PlayerAnimated)
    }

    /// Whether somebody is moved by an animation, whoever turns them. Then they do not sprint, only go around others
    /// with their next path, and look at their target however they go.
    pub const fn lets_animation_move(self) -> bool {
        self.is_animated()
            || matches!(self, Self::AnimatedTurning | Self::PlayerAnimatedTurning | Self::ForcedAnimatedTurning)
    }

    /// Whether somebody is far away.
    pub const fn is_far(self) -> bool {
        matches!(self, Self::Travels | Self::FliesFar)
    }

    /// As whom somebody is seen by a part that runs. The stage of plans sees them like who follows their path, and the
    /// stage of steps like who steers.
    pub fn seen_by(self, part: Part) -> Seen {
        match (self, part) {
            (Self::AnimatedTurning, Part::Follower | Part::Gaze) => Seen::OnPath,
            (Self::PlayerAnimated, Part::Player | Part::PlayerActions)
            | (Self::PlayerAnimatedTurning, Part::Player)
            | (Self::ForcedAnimatedTurning, Part::Forced) => Seen::Uncorrected,
            _ => Seen::AsTheyAre,
        }
    }

    /// What the hands of the player decide.
    pub const fn control(self) -> Option<Control> {
        match self {
            Self::Played | Self::PlayedAfterAnimation => Some(Control::Whole),
            Self::PlayerAnimatedTurning => Some(Control::Looking),
            Self::PlayerAnimated => Some(Control::Pitch),
            _ => None,
        }
    }

    /// Whether somebody has all of its parts.
    pub const fn is_possible(self, detail: Detail, can_fly: bool) -> bool {
        let is_far = matches!(detail, Detail::Far);
        let is_flight = matches!(self, Self::Flies | Self::FliesFar);
        // Who can fly has what a far flight needs also while they are near.
        if matches!(self, Self::FliesFar) {
            can_fly && is_far
        } else {
            is_far == self.is_far() && (can_fly || !is_flight)
        }
    }
}
