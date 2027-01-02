//! How fast people follow.

use f4_core::{formulas::following::Following, settings::settings};

use super::distance::Zones;
use crate::life::Movement;

settings! {
    /// How much faster or slower than their leader people can be.
    pub struct PaceSettings {
        /// Up to how many times the leader's speed, for who walks.
        fastest_walk: f32 = Game("fFollowWalkMaxSpeedupMultiplier", 1.5),
        /// Down to how many times the leader's speed, for who walks.
        slowest_walk: f32 = Game("fFollowWalkMinSlowdownMultiplier", 0.75),
        /// Up to how many times the leader's speed, for who runs.
        fastest_run: f32 = Game("fFollowRunMaxSpeedupMultiplier", 1.25),
        /// Down to how many times the leader's speed, for who runs.
        slowest_run: f32 = Game("fFollowRunMinSlowdownMultiplier", 0.9),
        /// By how much who is too far behind gets faster.
        catch_up: f32 = Game("fFollowExtraCatchUpSpeedMult", 0.2),
    }
}

/// Whether somebody who follows walks or runs from now on. `from` is how they move now.
pub(super) fn gait(
    from: Movement,
    zones: &Zones,
    leader: &LeaderGait,
    can_run: bool,
    settings: &Following,
) -> Movement {
    let walk_zone = settings.walk(zones.outset());
    if zones.squared < walk_zone * walk_zone {
        return from.difference(Movement::RUNS) | Movement::WALKS;
    }
    if !can_run {
        return from;
    }
    let match_zone = settings.match_speed(zones.outset());
    let is_far = zones.squared > match_zone * match_zone;
    let sneaks_fast = leader.sneaks && !leader.movement.contains(Movement::WALKS);
    if sneaks_fast || is_far || (leader.is_player && from.contains(Movement::SWIMS)) {
        from.difference(Movement::WALKS) | Movement::RUNS
    } else {
        from
    }
}

/// How the leader goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LeaderGait {
    /// How they move.
    pub movement: Movement,
    /// Whether they sneak.
    pub sneaks: bool,
    /// Whether they are the player.
    pub is_player: bool,
}

/// Somebody who keeps up with a leader, for [`PaceSettings::keep_up`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chase {
    /// How fast they usually go.
    pub usual: f32,
    /// Whether they run.
    pub runs: bool,
    /// How fast the leader goes. It counts more if that one is larger than they are.
    pub leader_speed: f32,
    /// How far they are from the leader.
    pub distance: f32,
    /// How far they want to be at least and at most.
    pub range: [f32; 2],
    /// How far they still get if they stop now.
    pub stop_distance: f32,
}

impl PaceSettings {
    /// How fast somebody goes to keep the right distance from a leader in the same space.
    ///
    /// In the nearer half of the range they get slower, and in the other half faster.
    pub fn keep_up(&self, chase: &Chase) -> f32 {
        /// By how much who runs is faster than the leader if they are too far away.
        const SPURT: f32 = 1.25;

        let &Chase { usual, runs, leader_speed, distance, range: [least, most], stop_distance } = chase;
        let least = least.max(stop_distance);
        let most = most.max(least);
        let middle = (least + most) * 0.5;
        let leader_speed = leader_speed.max(usual);
        let [slowest, fastest] =
            if runs { [self.slowest_run, self.fastest_run] } else { [self.slowest_walk, self.fastest_walk] }
                .map(|part| part * leader_speed);
        let speed = if distance < middle {
            let width = middle - least;
            if width > 0.0 { (distance - least).max(0.0) / width * usual.min(leader_speed) } else { slowest }
        } else if distance >= most && runs {
            leader_speed * SPURT
        } else {
            let width = most - middle;
            if width > 0.0 { ((distance - middle) / width * self.catch_up + 1.0) * leader_speed } else { leader_speed }
        };
        speed.max(slowest).min(fastest)
    }
}
