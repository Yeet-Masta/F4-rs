//! How somebody who fights looks for a place, and for a way there.
//!
//! A [`WayFinder`] takes a [`Request`] and gives a [`Way`]. It has two ways to work:
//!
//! - [`WayFinder::go_to`] looks for the best way to a place that is known.
//! - [`WayFinder::look_for`] asks a [`Purpose`] at each step whether this is a good place: one to hide, to shoot from, or
//!   far enough from a threat. So the place and the way there are found together.
//!
//! Both go from triangle to triangle with a [`Search`]. Each step has a price: its length, a detour around what the
//! fighter [keeps away from](f4_navigation::Hazard), less in [areas that they like](Areas), and whatever a [`Manner`] adds.
//! Then the way is straightened and made round, as every other path.

mod areas;
mod costs;
mod covered;
mod finder;
mod goals;
mod kinds;
mod search;
mod shooting;
#[cfg(test)]
mod tests;

use f4_core::settings::settings;
use f4_navigation::{Destination, Path};
use glam::Vec3;

use super::formulas::stretch;

pub use self::{
    areas::{Area, Areas},
    costs::Leg,
    covered::{AlongPath, CoveredWaySettings, CoversAlongPath, KeepOn},
    finder::{OffMeshes, PossibleGoal, WayFinder},
    goals::{GoTo, Judged, Manner, Purpose, Usual, Verdict},
    kinds::{Danger, DrawBack, EscapeSettings, Flee, GetBehind, KeepAway, KeepHeading, Known, LeaveDanger},
    search::{Found, Link, Search, Spot, Step},
    shooting::{Aim, Covered, Covers, FightingPlaceSettings, Range, Shoot, Shooter, TakeCover},
};

settings! {
    /// What ways cost in a fight, and how closely they are looked at.
    pub struct SearchSettings {
        /// How far behind an edge the next place is, as part of the way to the middle of the triangle.
        inside: f32 = Game("fCombatPathingLocationCenterOffsetMult", 0.02),
        /// Factor for the cost of steps to a place in an area that the fighter likes.
        preferred: f32 = Game("fCombatPathingPreferredAreaCostMult", 0.5),
        /// What it costs to leave such an area.
        leaving_preferred: f32 = Game("fCombatPathingPreferredAreaExitCost", 256.0),
        /// A way that does not get to the goal is only worth it if it leads further than this.
        shortest_incomplete: f32 = Game("fCombatPathingIncompletePathMinDistance", 64.0),
        /// Whether ways are straightened.
        straightens: bool = Ini("bCombatPathSmoothing:Combat", true),
        /// Somebody beside the meshes who is this close to the goal tries to go there straight.
        straight_beside_meshes: f32 = Game("fCombatPathingStraightRayCastPathDistance", 1024.0),
        /// How far somebody beside the meshes looks for an edge to get onto them.
        start_beside_meshes: f32 = Game("fCombatPathingStartRayCastPathDistance", 512.0),
        /// The same for a goal beside the meshes.
        goal_beside_meshes: f32 = Game("fCombatPathingGoalRayCastPathDistance", 512.0),
        /// What a tunnel to a far goal costs.
        tunnel_far: f32 = Game("fCombatPathingTunnelSearchCostMin", 384.0),
        /// What a tunnel to a close goal costs.
        tunnel_near: f32 = Game("fCombatPathingTunnelSearchCostMax", 1024.0),
        /// Up to this distance a goal is close.
        near: f32 = Game("fCombatPathingTunnelSearchCostDistanceMin", 256.0),
        /// From this distance on it is far.
        far: f32 = Game("fCombatPathingTunnelSearchCostDistanceMax", 768.0),
        /// What a tunnel costs for somebody who has dug one a short while ago.
        tunnel_again: f32 = Game("fCombatPathingTunnelRestrictedSearchCost", 1536.0),
        /// What it costs for somebody who is in the ground to come out somewhere.
        leaving_tunnel: f32 = Game("fCombatPathingTunnelExitSearchCost", 0.0),
        /// How high the points of a way in a tunnel are above its ends.
        tunnel_height: f32 = Game("fCombatPathingTeleportNodeHeightOffset", -1024.0),
        /// Factor for the cost of steps along the old way of a fighter who looks for a better one.
        on_old_way: f32 = Game("fCombatPathingUpdatePathCostMult", 0.67),
        /// No step along the old way costs more, even if it is not possible any more.
        most: f32 = Game("fCombatPathingAddNodeMaxCost", 1_073_741_800.0),
    }
}

impl SearchSettings {
    /// What a tunnel costs on the way to a goal, if the fighter digs. A goal that is not known counts as far away.
    fn tunnel_cost(&self, request: &Request, goal: Option<Vec3>) -> Option<f32> {
        Some(match request.digging {
            Digging::Never => return None,
            Digging::Gladly => {
                let start = request.path.start.position;
                let distance_squared = goal.map_or(f32::MAX, |goal| costs::distance_squared(start, goal));
                let distances = [self.near * self.near, self.far * self.far];
                stretch(distance_squared, distances, [self.tunnel_near, self.tunnel_far])
            }
            Digging::Again => self.tunnel_again,
            Digging::InTheGround => self.leaving_tunnel,
        })
    }
}

/// Whether a fighter gets to places under the ground, as molerats do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Digging {
    /// They never do.
    #[default]
    Never,
    /// They do if it is far enough.
    Gladly,
    /// They have just done it, and would rather not do it again.
    Again,
    /// They are in the ground, and come out again at the best place.
    InTheGround,
}

/// What a fighter asks for.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    /// What every path needs: where to start, how close to get to the goal, and what to keep away from.
    ///
    /// Whoever [looks for a place](WayFinder::look_for) does not know the goal yet. The position can still be that of
    /// somebody whom this is about.
    pub path: f4_navigation::Request,
    /// Whether the position of the goal says anything. Without it, only the rest of the goal counts.
    pub has_goal: bool,
    /// How tall whoever is at the goal is. One can be above or below them by that much without having to climb.
    pub target_height: f32,
    /// The way goes only to places that are at most so far from the start.
    pub farthest: f32,
    /// How long it can be.
    pub longest: f32,
    /// Where the fighter may be, and where they like to be. This counts for the triangles that the search goes through.
    /// Once the way is straightened, it can cut corners through other places, as in the original.
    pub areas: Areas,
    /// Whether the fighter takes a way with corners in any case, and does not check first whether they can go straight.
    pub never_straight: bool,
    /// Whether the fighter turns to the goal at the end.
    pub looks_at_goal: bool,
    /// Whether the way goes from triangle to triangle, and is not straightened. Then nobody goes through what is
    /// [blocked](f4_navigation::HazardKind::Blocked).
    pub keeps_to_triangles: bool,
    /// Whether the fighter digs.
    pub digging: Digging,
}

impl Request {
    /// A request without limits.
    pub fn new(path: f4_navigation::Request) -> Self {
        Self {
            path,
            has_goal: true,
            target_height: 0.0,
            farthest: f32::MAX,
            longest: f32::MAX,
            areas: Areas::default(),
            never_straight: false,
            looks_at_goal: false,
            keeps_to_triangles: false,
            digging: Digging::Never,
        }
    }
}

/// What was found.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    /// The path. Its outcome says whether there is one.
    pub path: Path,
    /// The goal. Whoever looks for a place gets there, as far as the fighter fits through on the whole way.
    /// Otherwise it can still be that of the request, if this [has one](Request::has_goal).
    pub goal: Destination,
    /// Which of the [other starts](f4_navigation::Request::other_starts) it begins at, if it is one of these.
    pub other_start: Option<usize>,
    /// The numbers of the points where the fighter digs in. The next two are under the ground, and at the one after them
    /// they come out.
    pub digs_in: Vec<usize>,
    /// The numbers of points that the way goes through exactly.
    pub stations: Vec<usize>,
    /// The steps of each try, if [`WayFinder::keeps_steps`] asks for them.
    pub tries: Vec<Vec<Step>>,
}
