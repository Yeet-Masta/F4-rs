//! Everything that somebody who moves can have: the five stages of a frame, and the parts that take part in them.
//!
//! Saves know all of them by number, and the original also by name.

/// A stage of a frame, in the order in which they run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stage {
    /// Looks after the path.
    Paths,
    /// Makes one plan out of what the parts want.
    Plans,
    /// Makes a step out of the plan.
    Steps,
    /// Moves somebody beside their own steps.
    Nudges,
    /// Remembers the step.
    Last,
}

impl Stage {
    /// All of them, in their order.
    pub const ALL: [Self; 5] = [Self::Paths, Self::Plans, Self::Steps, Self::Nudges, Self::Last];

    /// The name that it has in the original.
    pub const fn name(self) -> &'static str {
        self.identity().1
    }

    /// The number that it has in saves.
    pub const fn number(self) -> u8 {
        self.identity().0
    }

    /// The stage with a number in saves.
    pub fn from_number(number: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|stage| stage.number() == number)
    }

    const fn identity(self) -> (u8, &'static str) {
        match self {
            Self::Steps => (0, "Handler Arbiter"),
            Self::Paths => (1, "Path Manager Arbiter"),
            Self::Plans => (2, "Planner Arbiter"),
            Self::Last => (3, "Post Update Arbiter"),
            Self::Nudges => (4, "Tweener Arbiter"),
        }
    }
}

/// A part of somebody who moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
    /// Lets others see somebody at the closest place of their path. That is for who follows it while an animation moves
    /// them, and leaves out the correction of that.
    SeenOnPath,
    /// Lets others see somebody without the correction of their animation.
    SeenUncorrected,
    /// Turns what flies.
    FlightTurn,
    /// Turns somebody at once to where they are to look. No set has it.
    PlannedTurn,
    /// Lets somebody go at once as planned.
    PlannedMotion,
    /// Gives somebody the planned speed at once. No set has it.
    PlannedSpeed,
    /// Turns the direction of walking at once. No set has it.
    PlannedDirection,
    /// Looks at what somebody is told to look at.
    Gaze,
    /// Keeps out of the way of others.
    Others,
    /// Follows a path in the air.
    Flyer,
    /// Follows a path on the ground or in water.
    Follower,
    /// Follows a path where nothing is loaded.
    Traveler,
    /// Keeps somebody on the meshes.
    Bounds,
    /// Looks whether there is room ahead, and opens doors.
    Clearance,
    /// Asks for another path once more of the way is loaded.
    Ahead,
    /// Notices when somebody does not get ahead.
    Progress,
    /// Corrects an animation by a fixed way.
    Glide,
    /// Corrects an animation so that it ends at a place.
    Approach,
    /// Remembers the plan for who chooses animations.
    Planned,
    /// Gets faster, slower and turns as legs can.
    Steering,
    /// Steers as the hands of the player want.
    Player,
    /// Adds the movement of an animation to the step. No set has it.
    AddedAnimation,
    /// Lets an animation move somebody.
    Animation,
    /// Moves somebody as a script says, seen from their body.
    Forced,
    /// Sprints and jumps as the hands of the player want.
    PlayerActions,
    /// Begins and stops to sprint.
    Sprint,
    /// Gets somebody over stairs.
    Stairs,
    /// Goes and looks as a script says, in the world.
    Ordered,
    /// Puts somebody elsewhere who cannot get through.
    Warp,
    /// Moves somebody along with a part of something else.
    Attached,
}

impl Part {
    /// All of them, in the order of their numbers.
    pub const ALL: [Self; 30] = [
        Self::SeenOnPath,
        Self::SeenUncorrected,
        Self::FlightTurn,
        Self::PlannedTurn,
        Self::PlannedMotion,
        Self::PlannedSpeed,
        Self::PlannedDirection,
        Self::Gaze,
        Self::Others,
        Self::Flyer,
        Self::Follower,
        Self::Traveler,
        Self::Bounds,
        Self::Clearance,
        Self::Ahead,
        Self::Progress,
        Self::Glide,
        Self::Approach,
        Self::Planned,
        Self::Steering,
        Self::Player,
        Self::AddedAnimation,
        Self::Animation,
        Self::Forced,
        Self::PlayerActions,
        Self::Sprint,
        Self::Stairs,
        Self::Ordered,
        Self::Warp,
        Self::Attached,
    ];

    /// The name that it has in the original.
    pub const fn name(self) -> &'static str {
        self.identity().1
    }

    /// The number that it has in saves. From 128 on, they are for actors only.
    pub const fn number(self) -> u8 {
        self.identity().0
    }

    /// The part with a number in saves.
    pub fn from_number(number: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|part| part.number() == number)
    }

    const fn identity(self) -> (u8, &'static str) {
        match self {
            Self::SeenOnPath => (0, "Path Following Movement State"),
            Self::SeenUncorrected => (1, "Untweened Movement State"),
            Self::FlightTurn => (3, "Angle Gain"),
            Self::PlannedTurn => (4, "Angle Pass Through"),
            Self::PlannedMotion => (5, "Direction Pass Through"),
            Self::PlannedSpeed => (7, "Speed Pass Through"),
            Self::PlannedDirection => (8, "Strafing Controller"),
            Self::Gaze => (10, "Actor State"),
            Self::Others => (11, "Actor Avoider"),
            Self::Flyer => (12, "Path Follower Flight"),
            Self::Follower => (13, "Path Follower"),
            Self::Traveler => (14, "Virtual Path Follower"),
            Self::Bounds => (15, "NavMesh Bounds"),
            Self::Clearance => (16, "Avoid Box"),
            Self::Ahead => (17, "Loaded Area Monitor"),
            Self::Progress => (18, "Static Avoider"),
            Self::Glide => (19, "Fixed Delta"),
            Self::Approach => (20, "Target Pos and Vel"),
            Self::Planned => (21, "Store Planner Output"),
            Self::Steering => (22, "Standard Handler Agent"),
            Self::AddedAnimation => (130, "Animation Driven Handler Agent"),
            Self::Animation => (131, "Graph Driven Animation Driven Handler Agent"),
            Self::Player => (128, "Player Controls"),
            Self::Forced => (132, "Direct Control"),
            Self::PlayerActions => (133, "Player Controls Actions Trigger"),
            Self::Sprint => (134, "Sprint Action Trigger"),
            Self::Stairs => (135, "Stairs Helper"),
            Self::Ordered => (136, "Planner Direct Control"),
            Self::Warp => (139, "FailSafe Warp"),
            Self::Attached => (141, "Node Follower"),
        }
    }
}

/// A part that the game does not have any more. Old saves can have its numbers, which nobody needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OldPart {
    /// Turned somebody.
    AngleController,
    /// Played an animation after a large change.
    LargeDelta,
    /// Moved somebody.
    TranslationController,
    /// Steered a horse.
    HorseControls,
    /// Kept somebody at a distance from another one.
    KeepOffset,
}

impl OldPart {
    /// All of them.
    pub const ALL: [Self; 5] =
        [Self::AngleController, Self::LargeDelta, Self::TranslationController, Self::HorseControls, Self::KeepOffset];

    /// The name that it has in the original.
    pub const fn name(self) -> &'static str {
        self.identity().1
    }

    /// The number that it has in saves.
    pub const fn number(self) -> u8 {
        self.identity().0
    }

    /// The part with a number in saves.
    pub fn from_number(number: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|part| part.number() == number)
    }

    const fn identity(self) -> (u8, &'static str) {
        match self {
            Self::AngleController => (2, "Angle Controller"),
            Self::LargeDelta => (6, "Large Delta Idle"),
            Self::TranslationController => (9, "Translation Controller"),
            Self::HorseControls => (137, "Planner Horse Controls"),
            Self::KeepOffset => (138, "Planner Keep Offset"),
        }
    }
}
