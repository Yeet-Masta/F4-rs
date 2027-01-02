//! Which waypoint people go to while they range.
//!
//! Waypoints are in navigation meshes. People choose the one with the highest score near their leader, and look for
//! another one after a while.

use f4_core::settings::settings;
use f4_forms::navmesh::Waypoint;
use glam::{Vec2, Vec3};

settings! {
    /// What makes a waypoint a good one, and when people leave it.
    pub struct Scoring {
        /// How far from the leader they look for waypoints, without height, in game units.
        reach: f32 = Game("fRangingSearchDistanceSC", 760.0),
        /// How far above and below the leader they look.
        height: f32 = Game("fRangingearchHeightSC", 64.0),
        /// The score of the one that they go to already.
        current: f32 = Game("fRangingStickyHScaleSC", 2.0),
        /// The highest score for not being too near to the leader.
        not_too_near: f32 = Game("fRangingComfortZoneNearHScaleSC", 5.0),
        /// The highest score for not being too far from the leader.
        not_too_far: f32 = Game("fRangingComfortZoneFarHScaleSC", 2.0),
        /// The score if the leader can see them there.
        seen_by_leader: f32 = Game("fRangingLeaderLOSHScaleSC", 1.5),
        /// The score if it is on the screen.
        on_screen: f32 = Game("fRangingTargetInCameraFrustumHScaleSC", 2.5),
        /// The score if it is on the side of the leader on which they are.
        same_side: f32 = Game("fRangingTargetDirDoesNotCrossLeaderHScaleSC", 4.0),
        /// Nearer than this is too near.
        near: f32 = Game("fRangingComfortZoneStartSC", 256.0),
        /// Farther than this is too far.
        far: f32 = Game("fRangingComfortZoneEndSC", 640.0),
        /// So much nearer or farther, nothing is left of the score for the distance.
        falloff: f32 = Game("fRangingComfortZoneFalloffDistanceSC", 64.0),
        /// How many seconds they stay with a waypoint while the leader moves.
        patience: f32 = Game("fRangingRetainCurrentWaypointTimeoutSC", 1.5),
        /// How near to a waypoint is near enough, in game units.
        near_enough: f32 = Game("fRangingGoalRadiusSC", 32.0),
        /// How many frames they look ahead to see where the leader will be.
        foresight: f32 = Game("fAIRangeWaypointVelocityFactor", 2.0),
    }
}

/// The leader, as far as it matters for waypoints.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leader {
    /// Where they are.
    pub position: Vec3,
    /// How fast they move, in game units for each second.
    pub velocity: Vec3,
    /// How high their eyes are above the ground.
    pub eyes: f32,
    /// The direction to their right.
    pub right: Vec2,
}

/// Somebody who ranges around a leader.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Follower {
    /// Where they are.
    pub position: Vec3,
    /// How high their eyes are above the ground.
    pub eyes: f32,
    /// Whether they are on their way to a waypoint, or have arrived there.
    pub is_on_way: bool,
    /// Whether there was no way to where they wanted to go last. If that was no waypoint, the last one is avoided
    /// nevertheless, as in the original.
    pub has_failed: bool,
}

/// What can be seen and walked between two places.
pub trait Surroundings {
    /// Whether the leader can go straight to a position.
    fn is_way_clear(&mut self, to: Vec3) -> bool;

    /// Whether nothing stands between two positions that the leader could not see through.
    fn is_view_clear(&mut self, from: Vec3, to: Vec3) -> bool;

    /// Whether a position is on the screen.
    fn is_on_screen(&mut self, position: Vec3) -> bool;
}

/// How fast people go to a waypoint at most, in the measure of [speeds](super::speed).
pub const MOST_SPEED: f32 = 2.5;

/// What decides to which waypoint somebody goes.
#[derive(Clone, Copy, Debug)]
pub struct Scene {
    /// What the settings say.
    pub scoring: Scoring,
    /// Whom they follow.
    pub leader: Leader,
    /// They themselves.
    pub follower: Follower,
    /// How long the game runs, in seconds.
    pub now: f32,
    /// How many seconds the frame takes.
    pub frame: f32,
}

/// Where somebody goes next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    /// To no waypoint.
    Nowhere,
    /// To the same one as before.
    Same,
    /// To this one, until they are [near enough](Scoring::near_enough), and not faster than [`MOST_SPEED`].
    New(Waypoint),
}

/// The waypoints that somebody knows of.
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    /// Where they go.
    current: Option<Waypoint>,
    /// When they last looked for one, in seconds.
    looked_at: f32,
    /// Those to which there was no way, and since when, in seconds.
    avoided: Vec<(Waypoint, f32)>,
}

impl Default for Known {
    fn default() -> Self {
        Self { current: None, looked_at: f32::MIN, avoided: Vec::new() }
    }
}

/// Waypoints at the same place, or nearly, are the same.
fn is_same(one: &Waypoint, other: &Waypoint) -> bool {
    const NEARLY: f32 = 0.01;
    one.triangle == other.triangle && Vec3::from(one.position).distance_squared(Vec3::from(other.position)) < NEARLY
}

impl Known {
    /// Makes somebody look for a waypoint again at once, as they do something else now.
    pub fn stop(&mut self) {
        self.looked_at = f32::MIN;
    }

    /// Chooses where somebody goes. `waypoints` are all that are loaded.
    pub fn choose<'w>(
        &mut self,
        scene: &Scene,
        waypoints: impl IntoIterator<Item = &'w Waypoint>,
        world: &mut impl Surroundings,
    ) -> Choice {
        /// Longer than this, nobody stays with a waypoint without looking again, in seconds.
        const LONGEST: f32 = 3.0;
        /// Above this square of the speed, a leader moves.
        const MOVES: f32 = 0.01;
        /// How many seconds people avoid a waypoint.
        const AVOIDS: f32 = 15.0;

        let &Scene { scoring, leader, follower, now, frame } = scene;
        let soon = leader.position + leader.velocity * (frame * scoring.foresight);
        if (soon - follower.position).length_squared() >= 4.0 * scoring.reach * scoring.reach {
            self.stop();
            return Choice::Nowhere;
        }
        self.avoided.retain(|(_, since)| now - since < AVOIDS);
        if let Some(current) = self.current.filter(|_| follower.has_failed)
            && !self.is_avoided(&current)
        {
            self.avoided.push((current, now));
        }

        let waited = now - self.looked_at;
        let is_restless = leader.velocity.length_squared() > MOVES && waited > scoring.patience;
        if self.current.is_some() && follower.is_on_way && !is_restless && waited < LONGEST {
            return Choice::Same;
        }
        self.looked_at = now;
        let best = self.best(scene, waypoints, world);
        let before = std::mem::replace(&mut self.current, best);
        match (best, before) {
            (None, _) => {
                self.stop();
                Choice::Nowhere
            }
            (Some(best), Some(before)) if is_same(&best, &before) && follower.is_on_way => {
                // It stays exactly where it was.
                self.current = Some(before);
                Choice::Same
            }
            (Some(best), _) => Choice::New(best),
        }
    }

    fn is_avoided(&self, waypoint: &Waypoint) -> bool {
        self.avoided.iter().any(|(avoided, _)| is_same(avoided, waypoint))
    }

    /// The one with the highest score, and the first of them if there are several.
    fn best<'w>(
        &self,
        scene: &Scene,
        waypoints: impl IntoIterator<Item = &'w Waypoint>,
        world: &mut impl Surroundings,
    ) -> Option<Waypoint> {
        let Scene { scoring, leader, .. } = scene;
        let (mut best, mut highest) = (None, 0.0);
        for waypoint in waypoints {
            let offset = Vec3::from(waypoint.position) - leader.position;
            let is_near =
                offset.z.abs() <= scoring.height && offset.truncate().length_squared() <= scoring.reach * scoring.reach;
            if !is_near || self.is_avoided(waypoint) {
                continue;
            }
            let score = self.score(scene, waypoint, world);
            if score > highest {
                (best, highest) = (Some(*waypoint), score);
            }
        }
        best
    }

    /// How good a waypoint is. It is 0 if the leader cannot go there straight.
    fn score(&self, scene: &Scene, waypoint: &Waypoint, world: &mut impl Surroundings) -> f32 {
        let Scene { scoring, leader, follower, .. } = scene;
        let position = Vec3::from(waypoint.position);
        if !world.is_way_clear(position) {
            return 0.0;
        }
        let offset = position - leader.position;
        let distance = offset.length();
        let per_unit = 1.0 / scoring.falloff;
        let too_near = ((scoring.near - distance) * per_unit).clamp(0.0, 1.0);
        let too_far = ((distance - scoring.far) * per_unit).clamp(0.0, 1.0);

        let eyes = |position: Vec3, height: f32| position + Vec3::Z * height;
        let is_seen = world.is_view_clear(eyes(leader.position, leader.eyes), eyes(position, follower.eyes));
        let right = leader.side();
        let is_right = |offset: Vec3| offset.truncate().dot(right) >= 0.0;

        let mut score = (1.0 - too_near) * scoring.not_too_near + (1.0 - too_far) * scoring.not_too_far;
        let extras = [
            (self.current.is_some_and(|current| is_same(waypoint, &current)), scoring.current),
            (is_seen, scoring.seen_by_leader),
            (world.is_on_screen(position), scoring.on_screen),
            (is_right(follower.position - leader.position) == is_right(offset), scoring.same_side),
        ];
        for (_, extra) in extras.iter().filter(|(counts, _)| *counts) {
            score += extra;
        }
        score
    }
}

impl Leader {
    /// The direction to the right of where they go, or of where they look if they hardly move.
    fn side(&self) -> Vec2 {
        const MOVES: f32 = 1.0;
        /// Shorter than this is no direction.
        const LEAST: f32 = 1e-6;

        let direction = if self.velocity.length_squared() > MOVES {
            Vec2::new(self.velocity.y, -self.velocity.x)
        } else {
            self.right
        };
        let length = direction.length();
        if length > LEAST { direction * (1.0 / length) } else { Vec2::ZERO }
    }
}
