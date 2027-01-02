//! Cover: where somebody is protected from an enemy, and how they fight from there.
//!
//! Meshes of the navigation have [edges](Edge) behind which one can hide, each made of pieces with a height. For a
//! [`Seeker`], some [stretches](Stretch) of an edge are high enough to stand, to crouch, or to lean out at an end.
//! A [`CoverSearch`] finds the best place behind one while the fighter looks for a way there, and takes it in the
//! [`Reservations`], so that nobody else goes to the same one. What comes out is a [`CoverPlace`].
//!
//! Left and right are always those of somebody who hides behind an edge and faces it.

mod edges;
mod place;
mod reservations;
mod search;
mod seeker;
mod stretches;
#[cfg(test)]
mod tests;

use f4_core::settings::settings;

pub use self::{
    edges::{Edge, MeshEdge, heights_on_way},
    place::{CoverPlace, Enemy, Hidden, Leaner, PlaceFlags, PlaceKey, Stance},
    reservations::{Claim, Free, Reservations},
    search::{Candidate, Connected, CoverGround, CoverSearch, CoverWorld},
    seeker::{Build, Heights, Quarry, Seeker, Wishes, height_in_steps},
    stretches::{Offset, Stretch, StretchFlags},
};

settings! {
    /// When something is good cover.
    pub struct CoverSettings {
        /// How much room others leave to each side of somebody in cover.
        room: f32 = Game("fCombatCoverReservationRadius", 24.0),
        /// How far from an edge somebody stands, in addition to their radius.
        from_edge: f32 = Game("fCombatCoverEdgeOffsetDistance", 12.0),
        /// The same for who crouches without leaning on it.
        from_edge_crouched: f32 = Game("fCombatCoverCrouchEdgeOffsetDistance", 24.0),
        /// How far somebody steps back from a ledge to hide.
        from_ledge: f32 = Game("fCombatCoverLedgeOffsetDistance", 128.0),
        /// If that is not enough, so much of the distance hides at least a part of them.
        ledge_part: f32 = Game("fCombatCoverLedgePartialHeightMult", 0.5),
        /// The part of their height that a ledge has to hide then.
        ledge_part_height: f32 = Game("fCombatCoverLedgePartialCheckHeightMult", 0.8),
        /// Who leans out steps aside, and the farthest if the enemy is at so many degrees on the other side.
        lean_outer_angle: f32 = Game("fCombatCoverAttackOffsetOuterAngle", 45.0),
        /// The same for an enemy on the side to which they lean.
        lean_inner_angle: f32 = Game("fCombatCoverAttackOffsetInnerAngle", 30.0),
        /// How much lower than the top of the cover the line to the enemy can pass.
        height_margin: f32 = Game("fCombatCoverCheckCoverHeightOffset", 32.0),
        /// Lower cover counts as if it were so high.
        least_height: f32 = Game("fCombatCoverCheckCoverHeightMin", 64.0),
        /// By how many degrees an enemy can be farther to the side before cover that is in use is no good any more.
        angle_in_use: f32 = Game("fCombatCoverCheckCoverAngleOffset", -10.0),
        /// The same for narrow cover that hides only a part.
        angle_in_use_partial: f32 = Game("fCombatCoverCheckCoverPartialNarrowCoverAngleOffset", -5.0),
        /// How much farther cover reaches at an end where the edge goes on in another direction.
        extended_end: f32 = Game("fCombatCoverCheckExtendEdgeDistance", 64.0),
        /// How far above and below a place the ground is looked for.
        ground_height: f32 = Game("fCombatCoverCheckGroundHeightOffset", 32.0),
        /// A triangle can be so much too far away and still have cover that is not.
        triangle_range: f32 = Game("fCombatCoverCheckCoverMaxRangeBuffer", 384.0),
        /// The same for the middle of an edge.
        edge_range: f32 = Game("fCombatCoverMidPointMaxRangeBuffer", 256.0),
        /// The enemy has to be so nearly straight behind the middle of an edge, in degrees.
        edge_angle: f32 = Game("fCombatCoverMidPointMaxThreatAngle", 75.0),
        /// For so many seconds nobody hides behind something that has moved.
        moved_time: f32 = Game("fCombatCoverObstacleMovedTime", 1.0),
        /// How far away all other enemies have to be.
        other_threats: f32 = Game("fCombatCoverSecondaryThreatMinDistance", 512.0),
        /// Other enemies count if they were seen at most so many seconds ago.
        others_time: f32 = Game("fCombatCoverSecondaryThreatLastSeenTime", 5.0),
        /// Fighters aim at a part of the enemy that was seen at most so many seconds ago.
        aim_time: f32 = Game("fCombatCoverLastVisibleLocationTime", 7.5),
        /// That part has to be so near to where the enemy is now.
        aim_distance: f32 = Game("fCombatCoverLastVisibleLocationDistance", 128.0),
        /// By how many degrees the enemy has to be farther in front than they have to be for cover in use.
        angle_margin: f32 = Game("fCombatCoverSearchCheckAngleOffset", 5.0),
        /// Cover that protects somebody who crouches has at least this part of their height.
        least_part: f32 = Game("fCombatCoverMinHeightMult", 0.5),
        /// The part of the height of low cover that is enough for narrow cover.
        narrow_part: f32 = Game("fCombatCoverLowNarrowCoverHeightMult", 0.875),
        /// How many degrees somebody who stands too far behind an end can aim across their cover. This is negative: they have to
        /// aim away from it.
        aim_hidden_angle: f32 = Game("fCombatCoverEdgeAimHeadingInnerAngleMin", -30.0),
        /// The same for who stands just right.
        aim_usual_angle: f32 = Game("fCombatCoverEdgeAimHeadingInnerAngleMid", 10.0),
        /// The same for who stands beyond it.
        aim_inner_angle: f32 = Game("fCombatCoverEdgeAimHeadingInnerAngleMax", 30.0),
        /// The same away from it.
        aim_outer_angle: f32 = Game("fCombatCoverEdgeAimHeadingOuterAngle", 60.0),
        /// The same to both sides, for who shoots over their cover.
        aim_angle: f32 = Game("fCombatCoverAimHeadingAngle", 65.0),
        /// An edge that was moved by less than this is still the same.
        same_edge: f32 = Game("fCombatCoverCheckCoverEdgeVertexThreshold", 4.0),
        /// Only at cover that is narrower than so many times their radius do fighters change the side.
        side_change_width: f32 = Game("fCombatCoverLocationUpdateActorRadiusMult", 4.0),
    }
}

impl CoverSettings {
    /// How old what the group saw of other enemies can be, in seconds.
    pub fn others_time(&self) -> f32 {
        self.others_time
    }

    /// How old what somebody saw of the enemy can be, in seconds, for others to aim there.
    pub fn aim_time(&self) -> f32 {
        self.aim_time
    }
}

/// An end of an edge, as seen by who hides there and faces it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    /// The left one.
    Left,
    /// The right one.
    Right,
}

impl Side {
    /// Both, in the order in which the game looks at them.
    pub const BOTH: [Self; 2] = [Self::Left, Self::Right];

    /// Its place in a list for both.
    fn index(self) -> usize {
        match self {
            Self::Left => 0,
            Self::Right => 1,
        }
    }

    /// The other one.
    #[must_use]
    pub fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

/// How one hides behind a stretch of an edge. Saves have these numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u32)]
pub enum Kind {
    /// Behind a ledge, by stepping back from it.
    Ledge = 1,
    /// Crouched, without leaning on the cover.
    Crouch,
    /// Leaning on very low cover, over which one can shoot.
    VeryLow,
    /// Leaning on low cover, from which one has to rise to shoot.
    Low,
    /// Leaning on something that is at least low, and shooting past an end of it.
    Mid,
    /// Standing behind something that is as high as oneself, and shooting past an end of it.
    High,
}

impl Kind {
    /// Whether one shoots past an end of it, and not over it.
    pub fn is_past_end(self) -> bool {
        self >= Self::Mid
    }

    /// How good it is for who shoots over it.
    fn rank(self) -> u32 {
        match self {
            Self::Ledge | Self::Crouch => 1,
            Self::High => 3,
            Self::Mid => 2,
            Self::Low => 4,
            Self::VeryLow => 5,
        }
    }
}
