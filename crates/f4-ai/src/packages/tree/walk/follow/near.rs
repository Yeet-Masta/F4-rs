//! A frame of somebody who follows, close to the player.

use f4_core::{formulas::following::Following, random::Random};
use f4_navigation::{Facing, walk::speed};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    Companion, FACING, Follow, FollowSettings, Follower, InWater, Leader, LeadingPerson, Scene, aim_at,
    distance::Zones,
    pace::{self, Chase, LeaderGait, PaceSettings},
};
use crate::{
    life::Movement,
    packages::{
        places::Surroundings,
        tree::{
            Outcome, Turn,
            walk::order::{Order, Where},
        },
    },
};

/// What is known of a frame after its first half.
#[derive(Debug)]
pub(super) struct Frame<'a> {
    pub key: ReferenceKey,
    pub leader: &'a Leader,
    pub follower: &'a Follower,
    pub settings: &'a FollowSettings,
    pub seconds: f32,
    pub zones: Zones,
    /// Whether they go along with the leader, and do not only come closer.
    pub accompanies: bool,
    /// Where they want to go.
    pub target: Vec3,
    /// Whether they have arrived, or have no way.
    pub is_done: bool,
    /// Whether they are on a way that they have asked for, and not at its end.
    pub is_on_own_way: bool,
    /// Whether the last way is not good any more.
    pub needs_way: bool,
    /// Whether there is no answer yet to the request for a way, or it was not tried for long.
    pub waits: bool,
}

impl Frame<'_> {
    /// The place that they want to go to.
    pub fn target(&self) -> Where {
        Where { position: self.target, ..self.leader.place }
    }

    /// Whether they walk or run from now on.
    pub fn gait(&self, person: &LeadingPerson) -> Movement {
        let leader = LeaderGait {
            movement: person.movement,
            sneaks: person.sneaks,
            is_player: person.is_player && !person.rides,
        };
        let Self { follower, zones, .. } = self;
        pace::gait(follower.movement, zones, &leader, follower.can_run, &Following::default())
    }

    /// How fast they go to keep the right distance, if they usually go as fast as `usual`.
    fn speed(&self, person: &LeadingPerson, usual: f32, runs: bool) -> f32 {
        let Self { follower, leader, zones, .. } = self;
        if leader.place.space != follower.place.space {
            return usual;
        }
        PaceSettings::default().keep_up(&Chase {
            usual,
            runs,
            leader_speed: person.body.motion.speed * (person.scale / follower.scale),
            distance: zones.distance(),
            range: [zones.least, zones.most],
            stop_distance: follower.stop_distance,
        })
    }
}

/// What looking at the leader says for who only wants to see them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sight {
    /// They see the leader, or do not know. So nothing else happens.
    Enough,
    /// They have to go where they can see the leader.
    Blocked,
    /// They are on their way already, or do not care.
    Unimportant,
}

impl Follow {
    pub(super) fn go_on_near<W: Surroundings>(
        &mut self,
        scene: &Scene<'_, W>,
        (key, leader): (ReferenceKey, &Leader),
        turn: &mut Turn,
        companion: &mut impl Companion,
        random: &mut Random,
    ) -> Outcome {
        let follower = &companion.follower();
        if follower.is_on_furniture {
            companion.get_up();
            return Outcome::Continues;
        }
        self.make_room(follower, leader, scene.settings);
        self.forget_lost_way(companion);
        companion.set_target(key);
        let is_player = leader.person.as_ref().is_some_and(|person| person.is_player);
        if self.inputs.protects && is_player && companion.protect(key) {
            return Outcome::Continues;
        }
        if let Some(outcome) = self.without_leader(leader, turn) {
            return outcome;
        }
        companion.remember(leader.place.position);
        if let Some(person) = &leader.person {
            companion.join(key, (self.range[0] + self.range[1]) * 0.5);
            let stays_out = if person.is_swimming { InWater::Never } else { InWater::Always };
            if follower.water == stays_out {
                companion.stop();
                return Outcome::Continues;
            }
        }
        let sight = self.look(key, leader, follower, companion);
        if (self.has_places() || self.inputs.warns) && self.has_ended(scene, key) {
            if follower.is_moving {
                companion.stop();
            }
            return Outcome::Succeeded;
        }
        if sight == Sight::Enough {
            return Outcome::Continues;
        }
        self.keep_up(scene, (key, leader), follower, sight == Sight::Blocked, companion, random)
    }

    /// What happens if there is nobody to follow any more.
    fn without_leader(&self, leader: &Leader, turn: &mut Turn) -> Option<Outcome> {
        let has_end = self.has_places() || self.inputs.warns;
        let gives_up = if has_end { Outcome::Failed } else { Outcome::Continues };
        if leader.is_disabled {
            return Some(gives_up);
        }
        if leader.is_deleted && !leader.is_carried {
            turn.is_done = true;
            return Some(gives_up);
        }
        if leader.is_dead {
            return Some(Outcome::Failed);
        }
        (self.inputs.warns && !leader.is_unwelcome).then_some(Outcome::Succeeded)
    }

    /// Looks at the leader, for those who only want to see them.
    fn look(&self, key: ReferenceKey, leader: &Leader, follower: &Follower, companion: &mut impl Companion) -> Sight {
        if !self.inputs.until_seen {
            return Sight::Unimportant;
        }
        companion.look_at(key);
        if leader.person.is_none() {
            return Sight::Unimportant;
        }
        match companion.detects(key) {
            Some(true) => {
                if follower.is_moving && !follower.is_stopping {
                    companion.stop();
                }
                Sight::Enough
            }
            Some(false) => {
                let on_way = companion.on_way();
                if on_way.walks || on_way.waits { Sight::Unimportant } else { Sight::Blocked }
            }
            None => Sight::Enough,
        }
    }

    /// Goes to the leader, or along with them.
    fn keep_up<W: Surroundings>(
        &mut self,
        scene: &Scene<'_, W>,
        (key, leader): (ReferenceKey, &Leader),
        follower: &Follower,
        is_blocked: bool,
        companion: &mut impl Companion,
        random: &mut Random,
    ) -> Outcome {
        let settings = scene.settings;
        let person = leader.person.as_ref();
        let accompanies = self.inputs.accompanies && person.is_some_and(|person| person.leads_follower);
        let way_left = companion.way_left().filter(|_| companion.on_way().walks);
        let zones = self.zones(follower, leader, way_left, accompanies);
        let mut target = leader.place.position;
        if let Some(person) = person {
            if accompanies {
                target = person.way_end.unwrap_or(target);
                self.set_leader_free(person.way_end.is_none() && settings.leads_freely, companion);
            } else if person.is_swimming || person.is_under_water {
                // To the head, but not out of the water.
                target.z = (target.z + person.height).min(person.water.unwrap_or(f32::MIN));
            }
        }
        let mut frame = Frame {
            key,
            leader,
            follower,
            settings,
            seconds: scene.seconds,
            zones,
            accompanies,
            target,
            is_done: false,
            is_on_own_way: false,
            needs_way: true,
            waits: false,
        };
        self.judge_way(&mut frame, companion);
        if person.is_some_and(|person| person.is_player) && companion.catch_up(&mut self.patience) {
            self.way = None;
        }
        frame.is_done = companion.on_way().is_done;
        frame.is_on_own_way = self.way.is_some() && !frame.is_done;

        let mut is_ahead = false;
        let outset = zones.outset();
        let could_go = accompanies || zones.squared > outset * outset || follower.is_moving;
        if could_go && (is_blocked || frame.needs_way || self.is_leader_free) {
            if self.gives_up(&frame, companion) {
                return Outcome::Failed;
            }
            let goes_on = match person.filter(|_| accompanies) {
                Some(person) => self.accompany(&mut frame, person, &mut is_ahead, companion, random),
                None => !(is_blocked || frame.needs_way) || self.approach(&frame, companion),
            };
            if !goes_on {
                return Outcome::Continues;
            }
            companion.remember(leader.place.position);
        }
        if !frame.is_done {
            self.hurry(&frame, is_ahead, companion);
        }
        let is_close = zones.squared < self.range[0] * self.range[0];
        if !is_blocked && !accompanies && is_close && !companion.on_way().is_done && follower.is_moving {
            companion.stop();
        }
        if self.inputs.warns {
            self.warn(key, person, companion, random);
        }
        Outcome::Continues
    }

    /// Finds out whether the last way still leads to where the leader is.
    fn judge_way(&self, frame: &mut Frame<'_>, companion: &mut impl Companion) {
        let on_way = companion.on_way();
        if self.way.is_none() {
            return;
        }
        if on_way.waits || (on_way.walks && !companion.had_time()) {
            (frame.needs_way, frame.waits) = (false, true);
            return;
        }
        let Some(order) = companion.order_mut().copied() else { return };
        let Follower { place, body, .. } = frame.follower;
        let person = frame.leader.person.as_ref();
        let has_turned = person.filter(|_| !self.is_leader_free).is_some_and(|person| {
            let (from, to) = match order.aim.map(|aim| aim.at) {
                None => return false,
                Some(Facing::Heading(heading)) => (heading, person.body.motion.direction.z),
                Some(Facing::Toward(point)) => {
                    let heading = f4_core::maths::heading(point - place.position);
                    (heading.unwrap_or(body.angles.z), body.angles.z)
                }
            };
            angle_between(from, to) > FACING
        });
        let target = frame.target();
        let slack = frame.settings.slack.min((frame.zones.distance() - frame.zones.least) * 0.5);
        let fits = self.is_leader_free
            || (!has_turned && order.goal.is_close(&target, slack) && order.goal.is_same_cell(&target));
        frame.needs_way = if on_way.has_failed || !fits {
            true
        } else {
            // They are about to arrive, but the leader goes on.
            !frame.accompanies
                && person.is_some_and(|person| person.is_moving)
                && order.goal.is_close(place, frame.zones.least)
        };
    }

    /// Whether somebody gives up because they have not seen the leader for too long.
    fn gives_up(&mut self, frame: &Frame<'_>, companion: &mut impl Companion) -> bool {
        /// After so many seconds they give up.
        const PATIENCE: f32 = 30.0;

        if !self.inputs.needs_sight {
            return false;
        }
        let limit = frame.settings.sight_distance;
        let is_unseen =
            frame.zones.squared > limit * limit && frame.leader.person.is_some() && !companion.sees(frame.key);
        self.seconds_unseen = if is_unseen { self.seconds_unseen + frame.seconds } else { 0.0 };
        let gives_up = self.seconds_unseen >= PATIENCE;
        if gives_up {
            self.seconds_unseen = 0.0;
        }
        gives_up
    }

    /// Goes to the leader. Says whether they have asked for a way now, or had one before.
    fn approach(&mut self, frame: &Frame<'_>, companion: &mut impl Companion) -> bool {
        if !companion.mount(self.inputs.rides) && companion.may_search() {
            let person = frame.leader.person.as_ref();
            let order = Order {
                aim: person.map(aim_at),
                ignores: person.map(|person| person.mover),
                is_soft: person.is_some_and(|person| person.is_moving),
                start_heading: frame.follower.is_walking().then_some(frame.follower.body.angles.z),
                ..Order::new(frame.target(), self.range[0])
            };
            self.way = companion.go(&order);
            return true;
        }
        self.way.is_some()
    }

    /// Chooses how fast somebody goes on their way.
    fn hurry(&mut self, frame: &Frame<'_>, is_ahead: bool, companion: &mut impl Companion) {
        /// The pace of somebody who runs, and the least one for who sprints.
        const RUNNING: f32 = 2.0;

        let Frame { follower, zones, settings, .. } = frame;
        let person = frame.leader.person.as_ref();
        let mut movement = follower.movement;
        if let Some(person) = person {
            movement = frame.gait(person);
            companion.set_gait(movement);
        }
        let runs = movement.contains(Movement::RUNS);
        let speeds = &follower.body.speeds;
        let usual = if runs { speed::running(speeds) } else { speed::walking(speeds) };
        let keeps_up = person.filter(|_| runs || !is_ahead);
        let speed = keeps_up.map_or(usual, |person| frame.speed(person, usual, runs));

        let is_far = zones.distance() > settings.sprint_distance;
        let mut sprints = runs && person.is_some_and(|person| person.is_player && (person.is_sprinting || is_far));
        let mut end_pace = None;
        let next = self.next.as_ref().filter(|next| self.is_leader_free && next.path.is_some());
        if let Some(next) = next
            && let Some(own_end) = companion.order_mut().map(|order| order.end_pace)
        {
            if own_end == 0.0 {
                let fastest = person
                    .filter(|_| frame.is_on_own_way)
                    .and_then(|person| next.fastest_start(person, companion.points(), settings));
                if let Some((fastest, sprinting)) = fastest {
                    sprints &= fastest.is_some_and(|fastest| fastest > sprinting);
                    let fastest = fastest.unwrap_or(f32::MAX);
                    end_pace = Some(if sprints { RUNNING } else { speed::pace(speeds, speed.min(fastest)) });
                }
            } else {
                sprints &= own_end >= RUNNING;
            }
        }
        let pace = speed::pace(speeds, speed);
        let pace = if sprints { pace.max(RUNNING) } else { pace };
        if let Some(order) = companion.order_mut() {
            let end = if self.is_leader_free { end_pace.filter(|_| next.is_some()) } else { Some(pace) };
            if let Some(end) = end.filter(|_| order.is_soft) {
                (order.end_pace, order.goes_on) = (end, end >= 0.0);
            }
            companion.set_pace(pace);
        }
        companion.set_sprinting(sprints);
    }

    /// Tells the leader to leave, now and then.
    fn warn(
        &self,
        key: ReferenceKey,
        person: Option<&LeadingPerson>,
        companion: &mut impl Companion,
        random: &mut Random,
    ) {
        /// In one of so many frames they say it.
        const FRAMES: i32 = 4;

        let Some(person) = person.filter(|_| companion.may_warn() && companion.on_way().is_done) else { return };
        if person.is_player && !companion.sees(key) {
            return;
        }
        if companion.finds_warning(key) && random.integer_between(0, FRAMES) == 0 {
            companion.warn();
        }
    }
}

/// The angle between two headings, at most half a turn.
pub(super) fn angle_between(from: f32, to: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let angle = (to - from).abs();
    if angle > PI { (TAU - angle).abs() } else { angle }
}
