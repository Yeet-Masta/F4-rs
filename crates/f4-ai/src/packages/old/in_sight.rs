//! People follow somebody for [`Follow`](super::steps::Step::Follow) while the player can see them.

use f4_core::{formulas::following::Following, settings};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    deeds::Deed,
    follow::Pursuit,
    going::{Arrival, Avoids, Goer, Move, Pace, Tempo, Way},
    trail::{Footing, OnMesh, Trail},
};
use crate::{
    life::Movement,
    packages::tree::walk::order::{Order, Where},
};

settings! {
    /// How people follow others in sight.
    pub struct Nearness {
        /// So far from somebody they stay if their package says nothing, in game units.
        usual: f32 = Game("fAIDistanceRadiusMinLocation", 100.0),
        /// Further away than this, who pursues somebody has to see them.
        sight: f32 = Game("fAIPursueDistanceLineOfSight", 2500.0),
    }
}

/// Somebody whom others follow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    /// Who or what it is.
    pub reference: ReferenceKey,
    /// Where it is.
    pub place: Where,
    /// Which way it looks, as an angle around the vertical axis.
    pub heading: f32,
    /// Whether it is gone for good.
    pub is_deleted: bool,
    /// Whether it is not there for now.
    pub is_disabled: bool,
    /// Whether somebody carries it.
    pub is_carried: bool,
    /// Whether it is dead, or destroyed.
    pub is_dead: bool,
    /// What only people have.
    pub person: Option<Leader>,
}

/// Somebody who leads others.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leader {
    /// Whether they swim.
    pub swims: bool,
    /// Whether they are in water.
    pub is_in_water: bool,
    /// Whether they stand on the ground.
    pub is_on_ground: bool,
    /// Whether they are where nothing is loaded.
    pub is_far_away: bool,
    /// Whether they died, or lie there and cannot die.
    pub is_down: bool,
    /// Whether their model is on the screen.
    pub is_drawn: bool,
    /// Whether they move.
    pub is_moving: bool,
    /// How they move.
    pub movement: Movement,
    /// How high they are, in game units.
    pub height: f32,
    /// The height of the water around them.
    pub water: f32,
    /// Where they are on a navigation mesh, or close to one.
    pub on_mesh: Option<OnMesh>,
}

impl Leader {
    fn is_wet(&self) -> bool {
        self.swims || self.is_in_water
    }

    /// On what they move. Nothing if they are in the air.
    fn footing(&self) -> Option<Footing> {
        if self.is_wet() { Some(Footing::Water) } else { self.is_on_ground.then_some(Footing::Ground) }
    }
}

/// Somebody in sight who follows others.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Companion {
    /// Who they are.
    pub key: ReferenceKey,
    /// Where they are.
    pub place: Where,
    /// What their package says.
    pub package: Errand,
    /// Whether their package says that they wait.
    pub is_waiting: bool,
    /// Whether they follow the player closely, without any package that says so.
    pub is_with_player: bool,
    /// Whether they can swim at all.
    pub can_swim: bool,
    /// Whether they may swim now.
    pub may_swim: bool,
    /// Whether they never leave the water.
    pub only_swims: bool,
    /// Whether they swim.
    pub swims: bool,
    /// Whether they are in water.
    pub is_in_water: bool,
    /// Whether they stand on the ground.
    pub is_on_ground: bool,
    /// Whether they fly.
    pub flies: bool,
    /// Whether their model is on the screen.
    pub is_drawn: bool,
    /// Whether they sit or sleep.
    pub is_on_furniture: bool,
    /// Whether they turn.
    pub is_turning: bool,
    /// Whether they fight.
    pub fights: bool,
    /// How much further away they stay, as [others come first](crate::packages::tree::walk::follow::distance::behind_others).
    pub behind_others: f32,
    /// The navigation mesh that they are on or close to, if there is any.
    pub mesh: Option<OnMesh>,
    /// What they have to say to the player, if they wait to go on with something for them.
    pub reminder: Option<Reminder>,
}

/// What a package says for who follows somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Errand {
    /// Whether the game made it, so that nobody has it again.
    pub is_made: bool,
    /// Whether an alarm is the reason.
    pub is_alarm: bool,
    /// Whether it can be about somebody else as well, such as anybody of a kind.
    pub finds_others: bool,
    /// Whether it is one to follow somebody to a place, and they are there.
    pub is_at_goal: bool,
    /// Whether they are in a room of their own, and the package lets them greet the player there. Then they come only as
    /// far as they have to.
    pub stays_home: bool,
    /// Whether it is about somebody in particular, and not only about whom they happen to follow.
    pub has_target: bool,
    /// How far from whom they follow they want to be, in game units.
    pub distance: f32,
}

/// Whether somebody reminds the player that it is time to go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reminder {
    /// Whether there is anything to say.
    pub has_words: bool,
}

/// What somebody remembers while they follow in sight.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Memory {
    /// Where the one was whom they follow when they last set out.
    pub last_seen: Vec3,
    /// For how many seconds they did not see somebody whom they pursue.
    pub unseen: f32,
    /// How the player got into water and out of it.
    pub trail: Trail,
}

/// How somebody follows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Manner {
    /// Whether they go on with the next step once there is nothing more to do.
    pub ends: bool,
    /// How they move, if that does not depend on the distance.
    pub movement: Option<Movement>,
    /// Whether they pursue somebody, and do not only follow.
    pub pursues: bool,
}

/// Who pursues somebody gives up after so many seconds without seeing them.
const PATIENCE: f32 = 30.0;

/// What is known after the first half of a frame.
struct Chase<'a> {
    me: &'a Companion,
    target: &'a Target,
    manner: Manner,
    /// The square of how far the target is.
    distance_squared: f32,
    /// How far from it they want to be.
    radius: f32,
    /// So near they stop.
    stop: f32,
    /// So near they begin to get slower.
    slow: f32,
    /// Whether they have to come closer to see the player.
    has_to_come: bool,
}

/// What follows from a part of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    /// The frame is over.
    Nothing,
    /// They go on.
    GoOn,
}

impl Companion {
    /// Goes on for a frame.
    ///
    /// `target` finds whom they follow. It is asked again after they [looked](Deed::FindTarget) for it. `seconds` is how
    /// long the frame takes.
    pub fn follow(
        &self,
        target: impl Fn() -> Option<Target>,
        player: ReferenceKey,
        manner: Manner,
        seconds: f32,
        memory: &mut Memory,
        them: &mut impl Goer,
    ) {
        if self.is_waiting {
            return;
        }
        if self.is_with_player {
            them.go(Move::Join { leader: player, distance: self.package.distance });
        }
        let found = target().or_else(|| {
            them.act(Deed::FindTarget);
            target()
        });
        let Some(target) = found.filter(|target| !target.is_disabled) else {
            if manner.ends {
                them.act(Deed::GoOn(1));
            }
            return;
        };
        if self.without_target(&target, manner, them) == Next::Nothing {
            return;
        }
        if target.person.is_some_and(|leader| self.cannot_follow(&leader)) {
            return;
        }
        if target.person.is_some_and(|leader| self.is_left_behind(&target, &leader, player)) {
            them.go(Move::Appear(Arrival { place: target.place, heading: target.heading }));
            return;
        }
        let Some(has_to_come) = self.comes_from_home(&target, player, them) else { return };
        let zones = Following::default();
        let usual = Nearness::default().usual;
        let Errand { distance, has_target, .. } = self.package;
        let counts = (target.reference == player || has_target) && distance >= 1.0;
        let radius = if counts { distance } else { usual } + self.behind_others;
        let stop = zones.stop(radius);
        let is_leader_moving = target.person.is_some_and(|leader| leader.is_moving);
        let chase = Chase {
            me: self,
            target: &target,
            manner,
            distance_squared: self.place.position.distance_squared(target.place.position),
            radius,
            stop,
            slow: if is_leader_moving { stop } else { radius },
            has_to_come,
        };
        let is_on_trail = if self.package.is_at_goal {
            if manner.ends {
                them.act(Deed::GoOn(1));
                if self.package.is_made {
                    them.act(Deed::Drop);
                    return;
                }
            }
            false
        } else {
            match chase.come_closer(player, seconds, memory, them) {
                Some(is_on_trail) => is_on_trail,
                None => return,
            }
        };
        them.go(Move::KeepPace(Tempo {
            leader: target.person.map(|_| target.reference),
            radius,
            distance_squared: chase.distance_squared,
        }));
        if !is_on_trail {
            chase.remind(player, them);
        }
    }

    /// What happens if the one is gone whom they follow.
    fn without_target(&self, target: &Target, manner: Manner, them: &mut impl Goer) -> Next {
        if target.is_deleted && !target.is_carried {
            them.go(Move::NeverAgain(target.reference));
            if manner.ends {
                them.act(Deed::GoOn(1));
            }
            return Next::Nothing;
        }
        if !target.is_dead {
            return Next::GoOn;
        }
        if self.package.is_made {
            them.act(Deed::EndInterruption);
            them.act(Deed::Finish);
        } else if self.package.finds_others {
            them.go(Move::Restart);
        } else {
            them.go(Move::NeverAgain(target.reference));
        }
        Next::Nothing
    }

    /// Whether the one is in water, and they cannot get there, or the other way round.
    fn cannot_follow(&self, leader: &Leader) -> bool {
        if leader.swims { !self.can_swim || !self.may_swim } else { self.only_swims }
    }

    /// Whether the one is so far away that they are put beside them, as long as nobody sees either of them.
    fn is_left_behind(&self, target: &Target, leader: &Leader, player: ReferenceKey) -> bool {
        let is_other = target.reference != self.key && target.reference != player;
        leader.is_far_away && !leader.is_down && is_other && !leader.is_drawn && !self.is_drawn
    }

    /// What people do in a room of their own. Nothing is given back if that is all, and otherwise whether they have to set
    /// out at once.
    fn comes_from_home(&self, target: &Target, player: ReferenceKey, them: &mut impl Goer) -> Option<bool> {
        if !self.package.stays_home {
            return Some(false);
        }
        them.act(Deed::Watch(player));
        if target.person.is_some() && them.sees(target.reference) {
            return None;
        }
        if !them.is_moving() && !them.on_way().waits {
            return Some(true);
        }
        if self.is_on_furniture {
            them.act(Deed::GetUp);
            return None;
        }
        Some(false)
    }

    /// Whether they are on the same side of the water as the player, or can get there by themselves.
    fn has_passed(&self, footing: Option<Footing>) -> bool {
        self.flies
            || self.is_in_water
            || match footing {
                Some(Footing::Water) => self.swims,
                Some(Footing::Ground) => self.is_on_ground,
                None => false,
            }
    }
}

impl Chase<'_> {
    /// Goes to whom they follow, if they are too far away, and moves. Says whether they are on the [trail](Trail) of the
    /// player, or nothing if they give up.
    fn come_closer(
        &self,
        player: ReferenceKey,
        seconds: f32,
        memory: &mut Memory,
        them: &mut impl Goer,
    ) -> Option<bool> {
        let mut goal = self.target.place.position;
        let has_gone = memory.last_seen.distance(goal);
        if let Some(leader) = self.target.person.filter(Leader::is_wet) {
            goal.z += leader.height;
            if goal.z >= leader.water {
                goal.z = leader.water;
            }
        }
        let is_on_trail = self.target.reference == player && self.follow_trail(&mut memory.trail, them);
        let start = Following::default().start(self.radius);
        if !is_on_trail
            && (them.is_moving() || self.distance_squared > start * start)
            && self.needs_way(goal, has_gone, them)
        {
            if self.manner.pursues && self.loses_sight(seconds, memory, them) {
                return None;
            }
            self.set_out(Where { position: goal, ..self.target.place }, self.slow, them);
            memory.last_seen = self.target.place.position;
        }
        if !them.on_way().is_done {
            self.choose_pace(them);
        }
        Some(is_on_trail)
    }

    /// Whether the last way is not good any more.
    fn needs_way(&self, goal: Vec3, has_gone: f32, them: &impl Goer) -> bool {
        /// How much more somebody can be away who does not fight, in game units.
        const TOLERANCE: f32 = 50.0;
        /// What part of their distance the other one can go meanwhile.
        const PART: f32 = 0.75;

        let far = self.slow * PART;
        let most = Pursuit::default().new_way_distance;
        if self.has_to_come || has_gone > if most < far { most } else { far } {
            return true;
        }
        let tolerance = if self.me.fights { 0.0 } else { TOLERANCE };
        let stands = !self.target.person.is_some_and(|leader| leader.is_moving);
        !(stands && them.is_at(goal, tolerance + self.slow) || them.on_way().walks)
    }

    /// Whether they give up somebody whom they pursue and have not seen for long.
    fn loses_sight(&self, seconds: f32, memory: &mut Memory, them: &mut impl Goer) -> bool {
        let sight = Nearness::default().sight;
        if self.distance_squared <= sight * sight || them.sees(self.target.reference) {
            memory.unseen = 0.0;
            return false;
        }
        memory.unseen += seconds;
        if memory.unseen < PATIENCE {
            return false;
        }
        them.act(Deed::GoOn(3));
        memory.unseen = 0.0;
        true
    }

    /// Follows the player into the water or out of it. Says whether there still is a place ahead where they do that.
    fn follow_trail(&self, trail: &mut Trail, them: &mut impl Goer) -> bool {
        /// So near to such a place somebody does there what the player did, in game units.
        const NEAR: f32 = 100.0;

        let Some(leader) = &self.target.person else { return false };
        if let Some(place) = leader.on_mesh {
            let footing = leader.footing();
            trail.note(footing, place);
            let is_reached = || self.me.mesh.is_some_and(|mine| mine.mesh == place.mesh);
            if trail.next().is_some() && self.me.has_passed(footing) && is_reached() {
                trail.clear();
            }
        }
        let Some(&step) = trail.next() else { return false };
        if !them.on_way().is_done {
            return true;
        }
        let way = self.me.place.position - step.start.position;
        let mesh = step.start.mesh.and_then(|mesh| them.place_of_mesh(mesh));
        let is_here = mesh.is_none_or(|mesh| mesh.is_in_own_cell);
        if is_here && way.truncate().length_squared() < NEAR * NEAR && way.z.abs() < NEAR {
            them.act(Deed::Halt);
            if !self.me.flies {
                them.go(Move::Change(step.to));
            }
            trail.advance();
            return trail.next().is_some();
        }
        let space = mesh.map_or(self.me.place.space, |mesh| Some(mesh.space));
        self.set_out(Where { position: step.start.position, space }, NEAR, them);
        true
    }

    fn set_out(&self, goal: Where, radius: f32, them: &mut impl Goer) {
        let mut way = Way::new(Order::new(goal, radius));
        if self.manner.pursues {
            (way.runs, way.avoids) = (true, Avoids::Nobody);
        }
        them.go(Move::Go(way));
    }

    /// Walks or runs.
    fn choose_pace(&self, them: &mut impl Goer) {
        /// How somebody walks. The lowest bit goes with each way to go.
        const WALK: Movement = Movement::WALKS.union(Movement::from_bits_retain(1));

        let near = self.slow * self.slow;
        let pace = match self.manner.movement {
            Some(movement) => Pace::As(movement),
            None if self.me.package.stays_home => Pace::As(WALK),
            None => Pace::ByDistance {
                distance: self.distance_squared,
                near,
                far: near * 4.0,
                is_alarmed: self.me.package.is_alarm,
                only_travels: false,
            },
        };
        // Who always runs walks with a leader who does.
        let may_always_run = self.target.person.is_none_or(|leader| leader.movement.contains(Movement::RUNS));
        them.go(Move::Move { pace, may_always_run });
    }

    /// Reminds the player that it is time to go, if they are near and wait to go on.
    fn remind(&self, player: ReferenceKey, them: &mut impl Goer) {
        if self.distance_squared >= self.stop * self.stop
            || self.target.reference == player && !them.sees(player)
            || them.on_way().is_done
            || self.me.is_turning
        {
            return;
        }
        if let Some(reminder) = self.me.reminder {
            them.go(Move::AddressPlayer);
            if reminder.has_words {
                them.go(Move::Remind);
            }
        }
    }
}
