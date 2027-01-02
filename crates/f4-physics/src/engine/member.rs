//! Bodies come into the world, go out of it, and are put together.

use f4_core::maths::Transform;
use glam::{Mat3, Vec3};
use slotmap::Key;

use super::{
    Engine, Group, MotionKey, Mover, Start, Waking,
    body::{Activity, Body, Place},
    grid::Box16,
    joint::Held,
    motion::Motion,
    packed::PackedRotation,
    properties::Properties,
    quality::Quality,
    reach::{self, TOLERANCE},
    rotation,
    weight::Weight,
};
use crate::{
    BodyKey, METER, SystemKey,
    body::{self as description, Joint, Mass, Pose, System},
    shape::Bounds,
};

/// What happens to the weight of a motion when bodies are put together or taken apart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Weighing {
    /// It stays as it is.
    Keep,
    /// It is worked out from the weights of all its bodies. For what is put together, that waits for the next step.
    #[default]
    Anew,
}

impl Engine {
    /// Adds bodies with their joints, as [`add`](crate::Physics::add) does, and says how they begin.
    pub fn add_as(&mut self, system: &System, place: &Transform, start: Start) -> SystemKey {
        let key = self.world.add(system, place);
        let bodies = self.world.bodies(key).to_vec();
        for (&body, description) in bodies.iter().zip(&system.bodies) {
            self.create(body, description, place.scale);
        }
        for (&body, description) in bodies.iter().zip(&system.bodies) {
            let pose = description.pose;
            let rotation = place.rotation * rotation::matrix(pose.rotation);
            let place = Place { rotation, position: place.point(pose.position) / METER };
            self.put(body, place, Waking::All);
        }
        self.enter(&bodies, start);
        let keys = |joint: &Joint| {
            let (first, second) = joint.bodies;
            let second = second.map(|second| bodies.get(second).copied());
            // How far a joint lets things slide stays the same in any size, as in the original.
            let frames = joint.frames.map(|frame| Pose { position: frame.position * place.scale, ..frame });
            let joint = Joint { frames, ..*joint };
            // A joint whose bodies do not exist holds nothing.
            second.is_none_or(|second| second.is_some()).then_some(((*bodies.get(first)?, second.flatten()), joint))
        };
        let joints = system.joints.iter().enumerate().filter_map(|(place, joint)| Some((place, keys(joint)?)));
        let joints = joints.zip(self.joints_made..);
        let joints: Vec<_> =
            joints.map(|((place, (bodies, joint)), age)| Held::new(bodies, joint, place, age)).collect();
        self.joints_made += joints.len() as u64;
        for held in &joints {
            if let (first, Some(second)) = held.bodies {
                self.tie([first, second]);
            }
        }
        self.groups.insert(key, Group { joints, drive: None });
        key
    }

    /// Makes a body at its place in the system, and its motion.
    fn create(&mut self, key: BodyKey, description: &description::Body, scale: f32) {
        let weight = weight(description, scale);
        let properties = Properties::of(description.damping, description.top_speed);
        let body = Body::new(Place::new(description.pose), weight, properties);
        self.bodies.insert(key, Body { shape_mass: description.shape_mass, ..body });
        if description.is_trigger {
            self.triggers.push(key);
        }
        let motion = match description.motion {
            Mover::Fixed => return,
            Mover::Keyframed => self.add_motion(key, &weight.held(), Properties::KEYFRAMED),
            Mover::Dynamic => self.add_motion(key, &weight, Properties::of(description.damping, description.top_speed)),
        };
        if let Some(body) = self.bodies.get_mut(key) {
            body.quality = Quality::Moving;
        }
        self.hold_together(key, motion);
        // What was worked out from the motion has lost some digits on the way through the world.
        if let Some(body) = self.bodies.get_mut(key) {
            body.axes = PackedRotation::new(weight.axes);
        }
    }

    /// Makes a motion for something with a weight in a body, without giving it to the body.
    ///
    /// What weighs nothing that is known is only moved by the game.
    pub(super) fn add_motion(&mut self, key: BodyKey, weight: &Weight, properties: Properties) -> MotionKey {
        let weight = self.bodies.get(key).map_or(*weight, |body| weight.at(&body.place));
        let mut motion = Motion::new(&weight, properties);
        motion.cell = self.cells.nearest(motion.center);
        self.motions.insert_with_key(|key| {
            motion.rest.steps = (number(key) & 3) as u8;
            motion
        })
    }

    /// Gives a body to a motion.
    pub(super) fn hold_together(&mut self, key: BodyKey, motion_key: MotionKey) {
        /// The smallest turn in a step that a body is limited to, in radians.
        const SMALLEST_TURN: f32 = 0.05;

        let bounds = self.own_bounds(key);
        let (Some(body), Some(motion)) = (self.bodies.get_mut(key), self.motions.get_mut(motion_key)) else { return };
        body.motion = Some(motion_key);
        // After the first one, as if the bodies stood in a ring and the new one came in behind it.
        motion.bodies.insert(motion.bodies.len().min(1), key);
        if body.quality.care().limits_turns {
            motion.largest_turn = motion.largest_turn.min(SMALLEST_TURN);
        }
        if body.margin > 0.0 {
            motion.longest_push = motion.longest_push.min(body.margin);
        }
        body.follow(motion);
        body.drift.moved = super::body::Drift::steps(motion.velocity.length() * self.seconds);
        // The cells are made with the radius that it had before.
        if body.is_added {
            self.update_reach(key);
        }
        if let (Some(body), Some(motion)) = (self.bodies.get_mut(key), self.motions.get(motion_key)) {
            body.measure(motion, &bounds);
        }
    }

    /// Takes a body from its motion. A motion without bodies is gone.
    pub(super) fn let_go(&mut self, key: BodyKey) {
        let Some(motion_key) = self.bodies.get_mut(key).and_then(|body| body.motion.take()) else { return };
        let Some(motion) = self.motions.get_mut(motion_key) else { return };
        if let Some(place) = motion.bodies.iter().position(|body| *body == key) {
            motion.bodies.remove(place);
            // The one before it in the ring is the first now.
            let before = place.checked_sub(1).unwrap_or(motion.bodies.len().saturating_sub(1));
            motion.bodies.rotate_left(before);
        }
        if motion.bodies.is_empty() {
            self.still(motion_key);
            self.gone.push(motion_key);
        } else {
            self.still_if_alone(motion_key);
        }
    }

    /// Lets bodies that were made into the world.
    fn enter(&mut self, bodies: &[BodyKey], start: Start) {
        for &key in bodies {
            if self.bodies.get(key).is_some_and(|body| !body.is_added && body.is_resting()) {
                // It was hidden while it rested, and its island has not woken since.
                self.mark(key);
                self.wake_marked();
            }
            let Some(body) = self.bodies.get_mut(key).filter(|body| !body.is_added) else { continue };
            body.is_added = true;
            body.last_bounds = Box16::EMPTY;
            let is_fixed = body.motion.is_none();
            // A step may have forgotten that while it was hidden.
            body.needs_contacts |= !is_fixed;
            if is_fixed {
                self.todo_for(key).contacts = true;
            } else if start == Start::Awake {
                self.wake_one(key);
            }
            self.update_reach(key);
            if is_fixed {
                self.renew_resting_beside(key);
            }
            self.world.show(key);
        }
        if start == Start::Resting {
            for &key in bodies {
                self.lay_down(key);
            }
        }
    }

    /// Lets contacts of what rests beside something new be found anew when it wakes. It does not wake it.
    fn renew_resting_beside(&mut self, key: BodyKey) {
        let Some(bounds) = self.bodies.get(key).map(|body| body.bounds) else { return };
        for other in self.resting_in(&bounds) {
            if !self.collide(key, other) {
                continue;
            }
            if let Some(other) = self.bodies.get_mut(other)
                && let Activity::Resting(island) = other.activity
                && !self.islands.is_marked(island)
            {
                other.needs_contacts = true;
                other.last_bounds = Box16::EMPTY;
            }
        }
    }

    /// Adds the bodies of a motion to what rests. If they touch something that is awake, they become awake instead.
    fn lay_down(&mut self, key: BodyKey) {
        let Some((motion_key, motion)) = self.motion_of(key) else { return };
        if self.bodies.get(key).is_none_or(|body| body.activity != Activity::None) {
            return;
        }
        let bodies = motion.bodies.clone();
        let (mut island, mut touches_awake) = (None, false);
        for &body in &bodies {
            let Some(bounds) = self.bodies.get(body).map(|body| body.bounds) else { continue };
            for other in self.resting_in(&bounds) {
                let Some(Activity::Resting(other)) = self.bodies.get(other).map(|other| other.activity) else {
                    continue;
                };
                touches_awake |= self.islands.is_marked(other);
                match island {
                    Some(island) => self.islands.connect(island, other),
                    None => island = Some(self.islands.first(other)),
                }
            }
            // A trigger has to notice what is in it, so nothing rests there.
            self.surroundings.visit(&bounds, |key| {
                let Some(other) = self.bodies.get(key).filter(|other| other.bounds.touches(&bounds)) else { return };
                let notices = matches!(other.activity, Activity::Awake(_)) || self.triggers.contains(&key);
                touches_awake |= notices && self.can_touch(body, key);
            });
        }
        if island.is_none() && touches_awake {
            self.disturb(motion_key, key);
            self.start(motion_key);
            for body in self.ring_from(key) {
                self.list_awake(body, true);
            }
            return;
        }
        let island = island.unwrap_or_else(|| self.islands.add());
        self.islands.join(island, &bodies);
        for body in bodies {
            if let Some(body) = self.bodies.get_mut(body) {
                body.activity = Activity::Resting(island);
            }
        }
        if touches_awake {
            self.islands.mark(island);
        }
    }

    /// Takes a system out of the world for good.
    pub(super) fn remove_system(&mut self, system: SystemKey) {
        let bodies = self.world.bodies(system).to_vec();
        self.leave(&bodies);
        for &key in &bodies {
            self.let_go(key);
            self.bodies.remove(key);
            self.rulebook.forget(key);
            self.todo_for(key).is_gone = true;
        }
        self.world.take_out(system);
        self.groups.remove(system);
        self.triggers.retain(|body| self.bodies.contains_key(*body));
        self.woken.retain(|body| self.bodies.contains_key(*body));
        self.tired.retain(|body| self.bodies.contains_key(*body));
        self.roused.retain(|body| self.bodies.contains_key(*body));
        self.rested.retain(|body| self.bodies.contains_key(*body));
    }

    /// Takes the bodies of a system out of the world, but keeps them, so that they can [come back](Self::show).
    ///
    /// What rested together with them wakes. What rested on something that never moves goes on resting in the air, as in
    /// the original.
    pub fn hide(&mut self, system: SystemKey) {
        let bodies = self.world.bodies(system).to_vec();
        self.leave(&bodies);
    }

    /// Lets the bodies of a system that were [hidden](Self::hide) into the world again.
    pub fn show(&mut self, system: SystemKey, start: Start) {
        let bodies = self.world.bodies(system).to_vec();
        self.enter(&bodies, start);
    }

    /// Takes some bodies out of the world, but keeps them, as [`hide`](Self::hide) does with a system.
    pub fn hide_bodies(&mut self, bodies: &[BodyKey]) {
        self.leave(bodies);
    }

    /// The bodies that joints hold to one, also by way of others, in the order of their system.
    pub fn joined_with(&self, body: BodyKey) -> Vec<BodyKey> {
        let Some((system, group)) = self.groups.iter().find(|(key, _)| self.world.bodies(*key).contains(&body)) else {
            return Vec::new();
        };
        let mut found = vec![body];
        let mut next = 0;
        while let Some(&body) = found.get(next) {
            for &Held { bodies: (first, second), .. } in &group.joints {
                let Some(second) = second else { continue };
                let other = if first == body { second } else { first };
                if (first == body || second == body) && !found.contains(&other) {
                    found.push(other);
                }
            }
            next += 1;
        }
        self.world.bodies(system).iter().copied().filter(|other| *other != body && found.contains(other)).collect()
    }

    fn leave(&mut self, bodies: &[BodyKey]) {
        for &key in bodies {
            let Some(body) = self.bodies.get(key).filter(|body| body.is_added) else { continue };
            match body.activity {
                Activity::Resting(island) => self.islands.mark(island),
                Activity::Awake(_) => self.stop_one(key),
                Activity::None => {}
            }
            self.world.hide(key);
        }
        for &key in bodies {
            let Some(body) = self.bodies.get_mut(key) else { continue };
            body.is_added = false;
            body.needs_contacts = true;
            self.surroundings.take(key);
            if let Some(motion) = body.motion {
                self.still_if_alone(motion);
            }
        }
    }

    /// Holds bodies together with another one for good, so that they move as one.
    ///
    /// Nothing happens to those that are held together with it already.
    pub fn attach(&mut self, target: BodyKey, bodies: &[BodyKey], weighing: Weighing) {
        let Some(target_motion) = self.bodies.get(target).map(|body| body.motion) else { return };
        for &key in bodies {
            let Some(body) = self.bodies.get(key).filter(|body| body.motion != target_motion) else { continue };
            let is_added = body.is_added;
            if [key, target].iter().any(|key| self.bodies.get(*key).is_some_and(Body::is_resting)) {
                self.mark(key);
                self.mark(target);
                self.wake_marked();
            }
            self.stop_one(key);
            self.let_go(key);
            match target_motion {
                Some(motion) => self.hold_together(key, motion),
                None => self.fix(key),
            }
            if is_added && target_motion.is_some() {
                self.wake_one(key);
            }
            if is_added {
                self.renew_contacts(key);
            }
        }
        let Some(motion) = target_motion.and_then(|motion| self.motions.get(motion)) else { return };
        let inside = |pair: &[BodyKey; 2]| pair.iter().all(|body| motion.bodies.contains(body));
        // From behind, so that the last pair takes the place of each that goes.
        for index in (0..self.new_pairs.len()).rev() {
            if inside(&self.new_pairs[index]) {
                self.new_pairs.swap_remove(index);
            }
        }
        if weighing == Weighing::Anew
            && !motion.is_keyframed()
            && let Some(&first) = motion.bodies.first()
        {
            self.todo_for(first).weight = true;
        }
    }

    /// Lets a body move by itself that was [held together](Self::attach) with others.
    pub fn detach(&mut self, key: BodyKey, weighing: Weighing) {
        let Some((old_key, old)) = self.motion_of(key).filter(|(_, motion)| motion.bodies.len() > 1) else { return };
        let (speed, old_center, others) = (old.speed(), old.center, old.clone());
        if self.bodies.get(key).is_some_and(Body::is_resting) {
            self.mark(key);
            self.wake_marked();
        }
        let Some(is_awake) = self.bodies.get(key).map(|body| matches!(body.activity, Activity::Awake(_))) else {
            return;
        };
        let properties = if others.is_keyframed() { Properties::MOVING } else { others.properties };
        self.let_go(key);
        let Some(weight) = self.weight_among(key, &others) else { return };
        let new_key = self.add_motion(key, &weight, properties);
        let bounds = self.own_bounds(key);
        if let (Some(body), Some(new)) = (self.bodies.get_mut(key), self.motions.get_mut(new_key)) {
            // The center of what comes off moves on as it did while it was held.
            let linear = speed.linear + speed.angular.cross(new.center - old_center);
            new.set_speed(crate::Velocity { linear, ..speed });
            new.last_velocity = speed.linear;
            new.bodies.push(key);
            new.cell = others.cell;
            new.heaviness = others.heaviness;
            body.motion = Some(new_key);
            body.follow(new);
            body.measure(new, &bounds);
        }
        if weighing == Weighing::Anew && !others.is_keyframed() {
            self.weigh_motion(old_key);
            if let Some(old) = self.motions.get_mut(old_key) {
                old.velocity += speed.angular.cross(old.center - old_center);
            }
        }
        self.update_cell(new_key);
        if is_awake {
            self.start(new_key);
        }
        self.pair_with_neighbors(key, old_key);
        if let Some(body) = self.bodies.get_mut(key) {
            body.drops_contacts = true;
        }
    }

    /// Asks for contacts between a body and those of a motion, as far as they were near each other in the last step.
    fn pair_with_neighbors(&mut self, key: BodyKey, motion: MotionKey) {
        let Some(bounds) = self.bodies.get(key).map(|body| body.last_bounds) else { return };
        let others = self.motions.get(motion).map(|motion| motion.bodies.clone()).unwrap_or_default();
        for other in others {
            if self.bodies.get(other).is_some_and(|other| other.last_bounds.touches(&bounds)) {
                self.ask_for_contacts(key, other);
            }
        }
    }

    /// Asks for contacts between two bodies, if they can collide.
    pub(super) fn ask_for_contacts(&mut self, one: BodyKey, other: BodyKey) {
        let is_there = |key| self.bodies.get(key).is_some_and(|body: &Body| body.is_added);
        if is_there(one) && is_there(other) && self.collide(one, other) {
            self.new_pairs.push([one, other]);
        }
    }

    /// Lets the bodies of a motion know its new center and axes.
    pub(super) fn follow_weight(&mut self, key: MotionKey) {
        for body in self.motions.get(key).map(|motion| motion.bodies.clone()).unwrap_or_default() {
            let bounds = self.own_bounds(body);
            if let (Some(body), Some(motion)) = (self.bodies.get_mut(body), self.motions.get(key)) {
                body.follow(motion);
                body.measure(motion, &bounds);
            }
        }
    }

    /// Works out the weight of the motion of a body anew at once, without waiting for the next step.
    pub fn weigh(&mut self, key: BodyKey) {
        if let Some((motion, _)) = self.motion_of(key) {
            self.weigh_motion(motion);
        }
    }

    fn weigh_motion(&mut self, key: MotionKey) {
        let Some(motion) = self.motions.get(key).filter(|motion| !motion.is_keyframed()) else { return };
        let bodies = motion.bodies.clone();
        let weights = bodies.iter().filter_map(|key| {
            let weight = self.weight_among(*key, motion)?;
            Some(weight.at(&self.bodies.get(*key)?.place))
        });
        let Some(weight) = Weight::of_all(&weights.collect::<Vec<_>>()) else { return };
        let Some(motion) = self.motions.get_mut(key) else { return };
        let (last_velocity, last_spin) = (motion.last_velocity, motion.last_spin);
        motion.set_weight(&weight);
        (motion.last_velocity, motion.last_spin) = (last_velocity, last_spin);
        self.follow_weight(key);
    }

    /// What the shape of a body weighs in its size, in the body, if a cubic meter of it weighs 1 kg. The center and the
    /// inertia of what is [held together](Self::attach) follow from this, and not from what the body has by itself.
    pub(super) fn weight_of_shape(&self, key: BodyKey) -> Option<Weight> {
        let (shape, scale) = self.world.shape(key)?;
        let known = self.bodies.get(key)?.shape_mass.or_else(|| Mass::of(shape))?;
        Some(Weight::from(known).scaled(scale))
    }

    /// What a cubic meter of a body weighs, if that is known.
    fn density(&self, key: BodyKey) -> Option<f32> {
        let weight = self.bodies.get(key)?.weight;
        weight.is_known().then_some(weight.kilograms / self.weight_of_shape(key)?.kilograms)
    }

    /// What one of the bodies of a motion weighs, in the body. One of which no weight is known is as dense as the first of
    /// which it is.
    fn weight_among(&self, key: BodyKey, motion: &Motion) -> Option<Weight> {
        let density = self.density(key).or_else(|| motion.bodies.iter().find_map(|other| self.density(*other)));
        // Nothing at all is known of bodies that only the game ever moved.
        Some(self.weight_of_shape(key)?.times(density.unwrap_or(1.0) * motion.heaviness))
    }

    /// The motion of a body, if it can move.
    pub(super) fn motion_of(&self, body: BodyKey) -> Option<(MotionKey, &Motion)> {
        let key = self.bodies.get(body)?.motion?;
        self.motions.get(key).map(|motion| (key, motion))
    }

    /// The bodies that are held together with one, beginning with it.
    pub(super) fn ring_from(&self, body: BodyKey) -> Vec<BodyKey> {
        let Some((_, motion)) = self.motion_of(body) else { return vec![body] };
        let mut bodies = motion.bodies.clone();
        bodies.rotate_left(motion.bodies.iter().position(|other| *other == body).unwrap_or(0));
        bodies
    }

    /// Whether two bodies collide, if they touch.
    pub(super) fn collide(&self, one: BodyKey, other: BodyKey) -> bool {
        let filters = self.world.filter(one).zip(self.world.filter(other));
        filters.is_some_and(|(one, other)| self.world.layers().collide(one, other))
    }

    /// Whether contacts are looked for between a body that could move and one that does. There are none between two that
    /// only the game moves.
    pub(super) fn can_touch(&self, one: BodyKey, other: BodyKey) -> bool {
        let is_held = |key| self.motion_of(key).is_none_or(|(_, motion)| motion.is_keyframed());
        !(is_held(one) && is_held(other)) && self.collide(one, other)
    }

    /// The bodies that rest in some cells, in the order of their islands and then of their keys.
    pub(super) fn resting_in(&self, bounds: &Box16) -> Vec<BodyKey> {
        let mut found = Vec::new();
        self.surroundings.visit(bounds, |key| {
            if let Some(body) = self.bodies.get(key).filter(|body| body.is_resting() && body.bounds.touches(bounds))
                && let Activity::Resting(island) = body.activity
            {
                found.push((island, key));
            }
        });
        found.sort_unstable();
        found.into_iter().map(|(_, key)| key).collect()
    }

    /// The box around the shape of a body, seen from the body.
    pub(super) fn own_bounds(&self, body: BodyKey) -> Bounds {
        self.bounds_at(body, &Place { rotation: Mat3::IDENTITY, position: Vec3::ZERO })
    }

    /// The box that is around the shape of a body at a place, in meters.
    fn bounds_at(&self, body: BodyKey, place: &Place) -> Bounds {
        let Bounds { min, max } = self.world.bounds_at(body, place.pose());
        Bounds { min: min / METER, max: max / METER }
    }

    /// The cells that a body can come into during a step.
    pub(super) fn reach_of(&mut self, key: BodyKey) -> Box16 {
        let Some(body) = self.bodies.get(key) else { return Box16::EMPTY };
        let Some(motion) = body.motion.and_then(|motion| self.motions.get(motion)) else {
            return self.grid.cells(&self.bounds_at(key, &body.place).grown(TOLERANCE * 0.5));
        };
        let reach = reach::of_motion(body, motion, self.seconds, |place| self.bounds_at(key, place));
        if let Some(body) = self.bodies.get_mut(key) {
            body.drift.reach = reach.way;
        }
        self.grid.cells(&reach.bounds)
    }

    /// Looks again which cells a body can come into.
    pub(super) fn update_reach(&mut self, key: BodyKey) {
        let bounds = self.reach_of(key);
        if let Some(body) = self.bodies.get_mut(key) {
            body.bounds = bounds;
        }
        self.surround(key);
    }

    /// Lets a body be awake that is in the world, and its motion too.
    pub(super) fn wake_one(&mut self, key: BodyKey) {
        let Some((motion, _)) = self.motion_of(key) else { return };
        self.disturb(motion, key);
        self.start(motion);
        self.list_awake(key, true);
    }

    fn disturb(&mut self, motion: MotionKey, by: BodyKey) {
        if let Some(motion) = self.motions.get_mut(motion) {
            motion.rest.steps = (number(by) & 3) as u8;
            motion.rest.disturb();
        }
    }

    fn list_awake(&mut self, key: BodyKey, is_new: bool) {
        if let Some(body) = self.bodies.get_mut(key) {
            body.activity = Activity::Awake(self.awake.len());
            body.has_new_bounds |= is_new;
            self.awake.push(key);
        }
    }

    /// Takes a body from those that are awake, if it is.
    pub(super) fn stop_one(&mut self, key: BodyKey) {
        let Some(body) = self.bodies.get_mut(key) else { return };
        let Activity::Awake(place) = body.activity else { return };
        body.activity = Activity::None;
        body.has_new_bounds = true;
        let motion = body.motion;
        self.awake.swap_remove(place);
        if let Some(moved) = self.awake.get(place).and_then(|moved| self.bodies.get_mut(*moved)) {
            moved.activity = Activity::Awake(place);
        }
        if let Some(motion) = motion.filter(|key| self.motions.get(*key).is_some_and(|motion| motion.bodies.len() == 1))
        {
            self.still(motion);
        }
    }

    /// Takes a motion and all its bodies from those that are awake.
    pub(super) fn stop_motion(&mut self, key: MotionKey) {
        for body in self.motions.get(key).map(|motion| motion.bodies.clone()).unwrap_or_default() {
            self.stop_one(body);
        }
        self.still(key);
    }

    /// Lets the solver move a motion.
    fn start(&mut self, key: MotionKey) {
        let Some(motion) = self.motions.get_mut(key).filter(|motion| motion.place.is_none()) else { return };
        let cell = &mut self.moving[usize::from(motion.cell)];
        motion.place = Some(cell.len());
        cell.push(key);
    }

    /// Lets the solver not move a motion any more.
    fn still(&mut self, key: MotionKey) {
        let Some(motion) = self.motions.get_mut(key) else { return };
        let Some(place) = motion.place.take() else { return };
        let cell = &mut self.moving[usize::from(motion.cell)];
        cell.swap_remove(place);
        if let Some(moved) = cell.get(place).and_then(|moved| self.motions.get_mut(*moved)) {
            moved.place = Some(place);
        }
    }

    /// The same if none of its bodies is in the world.
    fn still_if_alone(&mut self, key: MotionKey) {
        let is_added = |body: &BodyKey| self.bodies.get(*body).is_some_and(|body| body.is_added);
        if self.motions.get(key).is_some_and(|motion| !motion.bodies.iter().any(is_added)) {
            self.still(key);
        }
    }

    /// Puts a motion into the cell that is nearest to it.
    pub(super) fn update_cell(&mut self, key: MotionKey) {
        if let Some(motion) = self.motions.get(key) {
            self.move_to_cell(key, self.cells.nearest(motion.center));
        }
    }

    /// Puts a motion into another cell.
    pub(super) fn move_to_cell(&mut self, key: MotionKey, cell: u8) {
        let Some(motion) = self.motions.get(key).filter(|motion| motion.cell != cell) else { return };
        let is_awake = motion.place.is_some();
        self.still(key);
        let Some(motion) = self.motions.get_mut(key) else { return };
        motion.cell = cell;
        for body in &motion.bodies {
            if let Some(body) = self.bodies.get_mut(*body) {
                body.has_new_bounds = true;
            }
        }
        if is_awake {
            self.start(key);
        }
    }

    /// Says that a body has to wake, with all that rests together with it. One that is awake does not come to rest soon.
    pub(super) fn mark(&mut self, key: BodyKey) {
        let Some(body) = self.bodies.get(key) else { return };
        match body.activity {
            Activity::Resting(island) => self.islands.mark(island),
            Activity::Awake(_) => {
                if let Some(motion) = body.motion.and_then(|motion| self.motions.get_mut(motion)) {
                    motion.rest.disturb();
                }
            }
            Activity::None => {}
        }
    }

    /// Wakes all islands that are marked.
    pub(super) fn wake_marked(&mut self) {
        for island in self.islands.take_marked() {
            let (mut count, mut bounds) = (0, Bounds::EMPTY);
            for key in island {
                let Some(body) = self.bodies.get_mut(key) else { continue };
                if body.motion.is_none() || !body.is_added {
                    body.activity = Activity::None;
                    continue;
                }
                self.woken.push(key);
                if body.is_resting()
                    && let Some(center) = self.wake_ring(key)
                {
                    bounds = bounds.with(Bounds { min: center, max: center });
                    count += 1;
                }
            }
            self.cells.woke(count, &bounds);
        }
    }

    /// Lets all bodies of a resting motion be awake, and returns the center of the motion.
    fn wake_ring(&mut self, key: BodyKey) -> Option<Vec3> {
        for body in self.ring_from(key) {
            let Some(other) = self.bodies.get_mut(body) else { continue };
            other.activity = Activity::None;
            if other.is_added {
                self.list_awake(body, false);
            }
        }
        let motion_key = self.bodies.get(key)?.motion?;
        self.start(motion_key);
        let motion = self.motions.get_mut(motion_key)?;
        motion.rest.disturb();
        Some(motion.center)
    }
}

/// The number of a key, which the original has instead.
fn number(key: impl Key) -> u32 {
    key.data().as_ffi() as u32
}

/// How heavy a body is by its description, in meters.
fn weight(body: &description::Body, scale: f32) -> Weight {
    let known = Weight::from(body.mass);
    if body.mass.kilograms <= 0.0 {
        return Weight { center: known.center * scale, ..known.held() };
    }
    let weight = match body.mass.inertia {
        Some(_) => known,
        None => Mass::of(&body.shape).map_or(known, |mass| Weight::from(mass).weighing(known.kilograms)),
    };
    weight.scaled(scale)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use glam::Quat;

    use super::*;
    use crate::{
        Filter, Layers, Physics, Shape,
        body::{Damping, TopSpeed},
        engine::Space,
    };

    /// The least that is off to one side is cut off to a whole step to that side, so the last digits have to stay.
    #[test]
    fn axes_are_packed_as_they_are_described() {
        let axes = Quat::from_xyzw(-1e-9, 1e-9, -1e-9, 1.0);
        let mut engine = Engine::new(Layers { collides: [0; 64], triggers: 0 }, Space::EXTERIOR);
        for turn in 0..50 {
            let rotation = Quat::from_scaled_axis(Vec3::new(0.3, 0.7, -0.2) * turn as f32);
            let body = description::Body {
                pose: Pose { rotation, ..Pose::default() },
                shape: Arc::new(Shape::block(Vec3::ONE * METER)),
                materials: Vec::new(),
                motion: Mover::Dynamic,
                mass: Mass { kilograms: 1.0, center: Vec3::ZERO, inertia: Some(Vec3::ONE), axes },
                shape_mass: None,
                damping: Damping::default(),
                top_speed: TopSpeed::default(),
                filter: Filter::default(),
                is_trigger: false,
                reports_hits: false,
                starts_held: false,
            };
            let system = engine.add(&System { bodies: vec![body], joints: Vec::new() }, &Transform::IDENTITY);
            let body = Physics::bodies(&engine, system)[0];
            assert_eq!(engine.bodies[body].axes, PackedRotation::new(axes), "{rotation}");
        }
    }
}
