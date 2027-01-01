//! Where people go who range around a leader without a waypoint.
//!
//! While the leader walks, they go ahead and to one side. After the leader has stood for a while, they stroll around,
//! and come back now and then.

use f4_core::random::Random;
use glam::Vec3;

use super::{Habits, Inputs, Moment, formations::Place};

/// What somebody does around a leader.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Pastime {
    /// They go ahead of a leader who walks.
    Ahead = 0,
    /// They stroll to a place near a leader who stands.
    Strolling = 1,
    /// They stand at such a place.
    #[default]
    Standing = 2,
    /// They turn to the leader.
    Turning = 3,
    /// They come back to the leader.
    Returning = 4,
    /// They stand with the leader.
    WithLeader = 5,
}

/// What somebody remembers of their course.
#[derive(Clone, Debug, PartialEq)]
pub struct Course {
    /// What they do.
    pub pastime: Pastime,
    /// When they do something else.
    pub until: Moment,
    /// Before this, they do not come back to the leader again.
    pub away_until: Moment,
    /// Before this, they do not change sides.
    pub side_until: Moment,
    /// Where they stroll.
    pub spot: Vec3,
    /// Whether they are on the right side of the leader.
    pub is_right: bool,
    /// Whether the leader has to be able to go straight to where they go.
    pub needs_straight_way: bool,
}

/// The leader, as far as it matters for a course.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leader {
    /// Where they are.
    pub position: Vec3,
    /// Where their body looks.
    pub forward: Vec3,
    /// Where they move.
    pub direction: Vec3,
    /// How fast they are, in the measure of the one who follows.
    pub speed: f32,
    /// Whether it is the player, who is in a conversation.
    pub is_talking_player: bool,
}

/// Somebody who ranges around a leader.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Follower {
    /// Where they are.
    pub position: Vec3,
    /// Whether they are outdoors.
    pub is_outdoors: bool,
    /// Their place in a formation, if they have one.
    pub place: Option<Place>,
    /// Whether the leader has stood for so long that they do other things.
    pub is_idle: bool,
    /// Where their last way leads, if it is a real one.
    pub way_to: Option<Vec3>,
    /// Whether they have arrived, or cannot go on.
    pub has_arrived: bool,
    /// Whether they are still on the last way that they wanted for this.
    pub is_on_way: bool,
}

/// What decides where somebody goes.
#[derive(Clone, Copy, Debug)]
pub struct Scene {
    /// What their package says.
    pub inputs: Inputs,
    /// What the settings say.
    pub habits: Habits,
    /// Whom they follow.
    pub leader: Leader,
    /// They themselves.
    pub follower: Follower,
    /// The time on the clock of the AI, in seconds.
    pub now: f32,
}

/// What somebody wants to do next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    /// Where they would like to be.
    pub goal: Vec3,
    /// What they do about it.
    pub action: Action,
    /// Whether they look at the leader.
    pub looks_at_leader: bool,
    /// Whether they begin to play idle animations, or stop it. Nothing if that stays as it is.
    pub plays_idles: Option<bool>,
    /// Whether their last way does not count any more.
    pub drops_way: bool,
}

/// What somebody does about their goal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// They are near enough, or go there already.
    Nothing,
    /// They look for a way.
    Go {
        /// Whether the goal has to be where the leader can go straight.
        straight: bool,
    },
    /// They turn to the leader, if they do not walk.
    Turn,
    /// They stop, if they walk.
    Stop,
}

/// How many seconds people stay somewhere, at least and at most.
const STAY: [f32; 2] = [1.0, 3.0];

impl Course {
    /// The course of somebody who begins to range.
    pub fn new(now: f32, random: &mut Random) -> Self {
        Self {
            pastime: Pastime::default(),
            until: stay(now, random),
            away_until: Moment::LONG_AGO,
            side_until: Moment::LONG_AGO,
            spot: Vec3::ZERO,
            is_right: true,
            needs_straight_way: false,
        }
    }

    /// Decides what somebody does next. They ask for this while they do not wait for a way.
    pub fn plan(&mut self, scene: &Scene, random: &mut Random) -> Plan {
        let Scene { leader, follower, .. } = scene;
        let has_arrived_at_spot =
            self.pastime == Pastime::Strolling && follower.is_idle && follower.way_to.is_some() && follower.has_arrived;
        // The side from before counts, also if they change it now.
        let side = follower.place.map_or(if self.is_right { 1.0 } else { -1.0 }, |place| place.side);
        let strolls = self.pass_time(scene, random);
        if strolls {
            self.stroll(scene, random);
        }

        let goal = match self.pastime {
            Pastime::Ahead => self.ahead(scene, side),
            Pastime::Turning => follower.position,
            Pastime::Returning | Pastime::WithLeader => leader.position,
            Pastime::Strolling | Pastime::Standing => self.spot,
        };
        let action = self.action(scene, goal, strolls, random);
        Plan {
            goal,
            action,
            looks_at_leader: matches!(self.pastime, Pastime::Turning | Pastime::Returning | Pastime::WithLeader),
            plays_idles: match self.pastime {
                Pastime::Ahead => Some(false),
                _ => has_arrived_at_spot.then_some(true),
            },
            drops_way: strolls,
        }
    }

    /// Makes somebody go ahead of the leader again. They do so after they went to a waypoint, and if there is no ground at
    /// the place for a stroll.
    pub fn go_ahead(&mut self) {
        (self.pastime, self.needs_straight_way) = (Pastime::Ahead, false);
    }

    /// Goes on with what somebody does, and tells whether they stroll somewhere else now.
    fn pass_time(&mut self, scene: &Scene, random: &mut Random) -> bool {
        /// How many seconds people stay away before they come back again.
        const AWAY: f32 = 60.0;

        let &Scene { inputs, leader, follower, now, .. } = scene;
        if !follower.is_idle {
            self.pastime = Pastime::Ahead;
            return false;
        }
        let is_over = self.until.seconds_left(now) < 0.0;
        let strolls = match self.pastime {
            Pastime::Ahead if inputs.returns => {
                let stays_away = self.away_until.seconds_left(now) > 0.0;
                if !stays_away {
                    (self.pastime, self.until) = (Pastime::Turning, stay(now, random));
                    self.away_until = Moment::after(now, AWAY);
                }
                stays_away
            }
            Pastime::Turning if is_over => {
                (self.pastime, self.needs_straight_way) = (Pastime::Returning, false);
                false
            }
            Pastime::Returning if is_over && follower.has_arrived => {
                (self.pastime, self.until) = (Pastime::WithLeader, stay(now, random));
                false
            }
            Pastime::Strolling if follower.way_to.is_some() && follower.has_arrived => {
                (self.pastime, self.until) = (Pastime::Standing, stay(now, random));
                false
            }
            Pastime::Standing | Pastime::WithLeader => is_over,
            Pastime::Ahead | Pastime::Turning | Pastime::Returning | Pastime::Strolling => false,
        };
        strolls && !leader.is_talking_player
    }

    /// Chooses a place near the leader to stroll to.
    fn stroll(&mut self, scene: &Scene, random: &mut Random) {
        let &Scene { inputs, leader, now, .. } = scene;
        self.until = Moment::after(now, 0.0);
        let (y, x) = random.angle().sin_cos();
        let [nearest, farthest] = inputs.stroll;
        self.spot = Vec3::new(x, y, 0.0) * random.between(nearest, farthest) + leader.position;
        (self.pastime, self.needs_straight_way) = (Pastime::Strolling, true);
    }

    /// The place ahead of the leader, or in the formation.
    fn ahead(&mut self, scene: &Scene, side: f32) -> Vec3 {
        let &Scene { inputs, habits, leader, follower, now } = scene;
        let forward = leader.forward;
        let right = Vec3::new(forward.y, -forward.x, 0.0);
        // Half the speed of a run counts half. Who walks backward counts as if they stood.
        let haste = ((leader.speed * 0.5) * ((leader.direction.dot(forward) + 1.0) * 0.5)).clamp(0.0, 1.0);
        let ahead = match follower.place {
            Some(place) => -place.behind,
            None => (inputs.most_ahead - inputs.least_ahead) * haste + inputs.least_ahead,
        };
        // In rooms there is no space to go aside.
        let aside = if follower.is_outdoors {
            if self.side_until.seconds_left(now) <= 0.0 {
                let is_right = (follower.position - leader.position).dot(right) >= 0.0;
                if is_right != self.is_right {
                    (self.is_right, self.side_until) = (is_right, Moment::after(now, habits.seconds_on_side));
                }
            }
            if follower.place.is_some() {
                self.is_right = side > 0.0;
            }
            side * inputs.aside
        } else {
            0.0
        };
        leader.position + forward * ahead + right * aside
    }

    /// What to do about the goal. A way from before does not count if somebody has just begun to stroll.
    fn action(&mut self, scene: &Scene, goal: Vec3, strolls: bool, random: &mut Random) -> Action {
        let &Scene { inputs, follower, now, .. } = scene;
        let near_enough = inputs.near_enough * inputs.near_enough;
        let is_near = |one: Vec3, other: Vec3| one.distance_squared(other) <= near_enough;
        match self.pastime {
            Pastime::Turning => Action::Turn,
            Pastime::Standing | Pastime::WithLeader => Action::Stop,
            Pastime::Ahead | Pastime::Strolling | Pastime::Returning => {
                if is_near(goal, follower.position) {
                    if self.pastime == Pastime::Strolling && (strolls || !follower.is_on_way) {
                        (self.pastime, self.until) = (Pastime::Standing, stay(now, random));
                    }
                    Action::Nothing
                } else if !strolls && follower.way_to.is_some_and(|way_to| is_near(goal, way_to)) {
                    Action::Nothing
                } else {
                    Action::Go { straight: std::mem::take(&mut self.needs_straight_way) }
                }
            }
        }
    }
}

fn stay(now: f32, random: &mut Random) -> Moment {
    let [least, most] = STAY;
    Moment::after(now, random.between(least, most))
}
