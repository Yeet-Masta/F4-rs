//! What an actor can do, and what ways cost.

use bitflags::bitflags;
use f4_core::settings::settings;

use crate::surroundings::Passage;

bitflags! {
    /// What a triangle is like to walk on.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Surface: u8 {
        /// Too narrow for large actors.
        const NOT_FOR_LARGE = 1;
        /// Actors like to walk here: roads, for example.
        const PREFERRED = 1 << 1;
        /// Under water.
        const WATER = 1 << 2;
        /// There is a closed door.
        const CLOSED_DOOR = 1 << 3;
        /// Only those who float get over it.
        const FLOATING_ONLY = 1 << 4;
    }
}

bitflags! {
    /// How an actor gets ahead.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Moves: u8 {
        /// On the ground.
        const WALK = 1;
        /// Through water.
        const SWIM = 1 << 1;
        /// In the air.
        const FLY = 1 << 2;
        /// A little above the ground, or the water.
        const FLOAT = 1 << 3;
        /// It counts as large, whatever its radius is.
        const LARGE = 1 << 4;
    }
}

impl Moves {
    /// Whether the actor can be on a triangle. Doors do not count, and neither does whether it can walk.
    pub(crate) fn can_be_on(self, surface: Surface) -> bool {
        let needs = |flag, moves| !surface.contains(flag) || self.intersects(moves);
        needs(Surface::FLOATING_ONLY, Self::FLOAT)
            && needs(Surface::WATER, Self::SWIM | Self::FLOAT)
            && !(surface.contains(Surface::NOT_FOR_LARGE) && self.contains(Self::LARGE))
    }
}

/// What an actor does about closed doors on its way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClosedDoors {
    /// It finds another way.
    Avoid,
    /// It opens them, whatever their locks say.
    #[default]
    Open,
    /// It opens those for which [`Surroundings::passage`](crate::Surroundings::passage) lets it.
    IfAllowed,
}

/// Who wants to go somewhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walker {
    /// Half of its width.
    pub radius: f32,
    /// How tall it is.
    pub height: f32,
    /// How it gets ahead.
    pub moves: Moves,
    /// What it does about closed doors.
    pub closed_doors: ClosedDoors,
}

impl Walker {
    /// Whether it takes only ways for large actors.
    pub(crate) fn is_large(&self, settings: &PathSettings) -> bool {
        self.moves.contains(Moves::LARGE) || self.radius >= settings.large_radius
    }
}

impl Default for Walker {
    /// A person, as the original assumes if nobody says otherwise.
    fn default() -> Self {
        Self { radius: 35.0, height: 128.0, moves: Moves::WALK | Moves::SWIM, closed_doors: ClosedDoors::default() }
    }
}

/// What an actor thinks of [preferred](Surface::PREFERRED) triangles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Preference {
    /// It likes to go there.
    #[default]
    Seek,
    /// It does not like to go there, and even less to cross them.
    Avoid,
}

settings! {
    /// What ways cost, and how close actors follow them.
    pub struct PathSettings {
        /// The radius from which an actor counts as large.
        large_radius: f32 = Ini("fPathingLargeActorRadius:Pathfinding", 80.0),
        /// Factor for the cost of preferred triangles. The estimate of what is left has it too.
        preferred: f32 = Ini("fPreferredTriangleMultiplier:Pathfinding", 0.01),
        /// Factor for the cost of preferred triangles if the actor avoids them.
        avoided: f32 = Ini("fAvoidPreferredTriangleMultiplier:Pathfinding", 3.0),
        /// Factor for stepping on or off a preferred triangle if the actor avoids them.
        avoided_crossing: f32 = Ini("fAvoidPreferredTriangleCrossingMultiplier:Pathfinding", 10.0),
        /// Factor for edges that were too narrow before.
        narrow: f32 = Ini("fBadTriangleMultiplier:Pathfinding", 100.0),
        /// Factor for the cost of water.
        water: f32 = Ini("fWaterTriangleCostMultiplier:Pathfinding", 4.0),
        /// Factor for getting into water or out of it.
        water_crossing: f32 = Ini("fWaterTriangleCrossingCostMultiplier:Pathfinding", 5.0),
        /// Edges cost less the longer they are, up to this length.
        longest_edge: f32 = Ini("fMaxEdgeLength:Pathfinding", 512.0),
        /// Factor for preferred triangles while the way through the triangles is straightened.
        preferred_in_line: f32 = Ini("fDefaultPreferredFactor:Pathfinding", 0.5),
        /// Ways that cost more than this, times the distance from the start to the goal, are tried last.
        patience: f32 = Ini("fMaxFitnessMultiplier:Pathfinding", 2.0),
        /// The smallest obstacle beside its way that a large actor looks for.
        obstacle_width: f32 = Ini("fPseudoSweptSegmentMinObstacleWidth:BSPathing", 30.0),
        /// A step of this height is always possible, however short it is.
        step_height: f32 = Ini("fSmoothingStepHeight:Pathfinding", 25.0),
        /// How far the line can be from the ground, as part of the actor's height.
        ground_distance: f32 = Ini("fMaxDistanceFromNavmeshMult:Pathfinding", 0.25),
        /// Whether a straight way is tried before a search.
        straight_first: bool = Ini("bUseStraightLineCheckFirst:Pathfinding", true),
        /// A way over at most so many meshes can use those along roads around its ends, too.
        short_way: u32 = Ini("uiSmallNavmeshInfoPathSC:Pathfinding", 3),
        /// How far an edge can be from a goal beside the meshes.
        closest_edges: f32 = Ini("fFindClosestEdgesRadius:BSPathing", 512.0),
        /// What it costs to go through a door that is only the [last resort](Passage::LastResort).
        last_resort: f32 = Ini("fMinimalUsePathingCost:Pathfinding", 409_600.0),
        /// What it costs to go to another place through a door that is [expensive](crate::Gateway::is_expensive).
        expensive_door: f32 = Ini("fExpensiveDoorCost:Pathfinding", 30_000.0),
    }
}

impl PathSettings {
    /// What it costs to open a door, if that is possible.
    pub(crate) fn toll(&self, passage: Passage) -> Option<f32> {
        match passage {
            Passage::Open => Some(1.0),
            Passage::LastResort => Some(self.last_resort),
            Passage::Locked => None,
        }
    }
}
