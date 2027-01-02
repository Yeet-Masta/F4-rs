//! People follow somebody for [`Follow`](super::steps::Step::Follow), as long as the player does not look at them closely.

use f4_core::settings;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::deeds::Deed;

settings! {
    /// How people follow others.
    pub struct Pursuit {
        /// So many people may follow the player at once. Others wait.
        most_followers: i32 = Game("iNumberActorsAllowedToFollowPlayer", 6),
        /// Who is followed has to go so far, in game units, before the others look for a new way.
        new_way_distance: f32 = Game("fAIMoveDistanceToRecalcFollowPath", 300.0),
    }
}

/// Whom somebody follows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Followed {
    /// Who it is.
    pub reference: ReferenceKey,
    /// Where they are.
    pub position: Vec3,
    /// The square of how far they are, in game units.
    pub distance_squared: f32,
    /// Whether they are in the same world. Rooms are in none, and so they count as the same one.
    pub is_in_same_world: bool,
}

/// What somebody is like who follows others.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Follower {
    /// Whether their package says that they wait. Nobody goes on with it as long as too many follow the player.
    pub is_waiting: bool,
    /// Whether they count as one who follows the player.
    pub is_with_player: bool,
    /// How many follow the player.
    pub followers_of_player: i32,
    /// Whether they knew whom they follow before they looked for it in this frame, and that one was not deleted.
    pub had_target: bool,
    /// Whom they follow.
    pub target: Option<Followed>,
    /// How near is near enough, in game units.
    pub radius: f32,
    /// Whether the package is one to follow somebody to a place, and they are there.
    pub is_at_goal: bool,
    /// Whether the game made the package, so that nobody has it again.
    pub is_made: bool,
    /// Whether they are on a way.
    pub is_on_way: bool,
    /// Whether they arrived, or never set out.
    pub has_arrived: bool,
}

impl Follower {
    /// Whether they go on, and what they do first. Who has to wait does nothing at all.
    fn begin(&self, pursuit: &Pursuit) -> Option<Vec<Deed>> {
        if !self.is_waiting {
            return Some(Vec::new());
        }
        let has_room = !self.is_with_player && self.followers_of_player < pursuit.most_followers;
        has_room.then(|| vec![Deed::StopWaiting])
    }

    /// What they do if they are done.
    fn end(&self, deeds: &mut Vec<Deed>) {
        deeds.push(Deed::GoOn(1));
        if self.is_made {
            deeds.push(Deed::Drop);
        }
    }

    /// Goes on for a turn, if they are far from the player.
    pub fn follow_far(&self, pursuit: &Pursuit) -> Vec<Deed> {
        let Some(mut deeds) = self.begin(pursuit) else { return Vec::new() };
        if !self.had_target {
            deeds.push(Deed::FindTarget);
        }
        match self.target {
            Some(target) if !self.is_at_goal => {
                let is_far = !target.is_in_same_world || target.distance_squared > self.radius * self.radius;
                if !self.is_on_way && is_far {
                    deeds.push(Deed::Approach(target.reference, self.radius));
                }
            }
            _ => self.end(&mut deeds),
        }
        deeds
    }

    /// Goes on for a frame, if they are near the player and not seen.
    ///
    /// `last_seen` is where the one was whom they follow when they last set out, or nobody knew of them before. `ends` says
    /// that they go on with the next step once they are there, and `runs` how they go. `sets_out` lets them go to somebody,
    /// after what is given back so far, and says whether there is a way.
    pub fn follow_near(
        &self,
        last_seen: &mut Vec3,
        ends: bool,
        runs: bool,
        pursuit: &Pursuit,
        sets_out: impl FnOnce(ReferenceKey) -> bool,
    ) -> Vec<Deed> {
        let Some(mut deeds) = self.begin(pursuit) else { return Vec::new() };
        if !self.had_target {
            deeds.push(Deed::FindTarget);
            if let Some(target) = self.target {
                *last_seen = target.position;
            }
        }
        let Some(target) = self.target else {
            if ends {
                deeds.push(Deed::GoOn(1));
            }
            return deeds;
        };
        if self.is_at_goal {
            if ends {
                self.end(&mut deeds);
            }
            return deeds;
        }
        let has_gone = last_seen.distance_squared(target.position);
        let is_far = target.distance_squared > self.radius * self.radius;
        if has_gone > pursuit.new_way_distance * pursuit.new_way_distance || is_far && self.has_arrived {
            deeds.push(if runs { Deed::Run } else { Deed::WalkOn });
            if sets_out(target.reference) {
                *last_seen = target.position;
            }
        }
        deeds
    }
}
