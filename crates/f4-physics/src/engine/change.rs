//! What can be changed about a body while no time passes.

use glam::{Quat, Vec3};

use super::{
    Engine, Mover, Waking,
    body::{Activity, Body, Drift, Place},
    grid::Box16,
    motion::Motion,
    properties::Properties,
    quality::Quality,
    weight::Weight,
};
use crate::{
    BodyKey, Filter, METER, Material, Velocity,
    body::{BodyState, Change, Pose},
    shape::Bounds,
};

/// What stays where it is when a body is [turned](Engine::turn_to).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Pivot {
    /// Its origin.
    #[default]
    Origin,
    /// Its center of mass.
    Center,
}

impl Engine {
    /// Changes one thing about a body, as [`change`](crate::Physics::change) says.
    pub(super) fn make(&mut self, body: BodyKey, change: Change) {
        match change {
            Change::Pose(pose) => self.put(body, Place::new(pose), Waking::All),
            Change::Velocity(velocity) => self.set_speed(body, in_meters(velocity)),
            Change::MoveTo { pose, seconds } => {
                if let Some(speed) = self.speed_to(body, &Place::new(pose), seconds) {
                    self.set_speed(body, speed);
                }
            }
            Change::Push { impulse, at: None } => self.hit(body, |motion| motion.push(impulse / METER)),
            Change::Push { impulse, at: Some(point) } => {
                self.hit(body, |motion| motion.push_at(impulse / METER, point / METER));
            }
            // A torque has the square of a length in it.
            Change::Turn(impulse) => self.hit(body, |motion| motion.turn(impulse / METER / METER)),
            Change::Motion(motion) => self.set_mover(body, motion),
            Change::Mass(kilograms) => self.set_mass(body, kilograms),
            Change::Filter(filter) => self.set_filter(body, filter),
            Change::Scale(scale) => self.set_scale(body, scale),
            Change::Wake => self.mark(body),
            Change::Sleep => {
                if self.bodies.get(body).is_some_and(|body| matches!(body.activity, Activity::Awake(_))) {
                    self.tired.push(body);
                }
            }
        }
    }

    /// Where a body is and what it does, in units of the game.
    pub(super) fn state(&self, key: BodyKey) -> Option<BodyState> {
        let body = self.bodies.get(key)?;
        let motion = body.motion.and_then(|motion| self.motions.get(motion));
        let speed = motion.map(Motion::speed).unwrap_or_default();
        let mover = match motion {
            None => Mover::Fixed,
            Some(motion) if motion.is_keyframed() => Mover::Keyframed,
            Some(_) => Mover::Dynamic,
        };
        let kilograms = motion.filter(|motion| !motion.is_keyframed()).map(|motion| motion.inverse_mass.recip());
        Some(BodyState {
            pose: body.place.pose(),
            velocity: Velocity { linear: speed.linear * METER, ..speed },
            motion: mover,
            kilograms: kilograms.unwrap_or(if body.weight.is_known() { body.weight.kilograms } else { 0.0 }),
            center: motion.map_or(body.place.position, |motion| motion.center) * METER,
            filter: self.world.filter(key)?,
            bounds: self.world.bounds(key)?,
            is_awake: match body.activity {
                Activity::Awake(_) => true,
                Activity::Resting(island) => motion.is_some() && self.islands.is_marked(island),
                Activity::None => false,
            },
        })
    }

    /// Puts a body somewhere else at once.
    pub(super) fn put(&mut self, key: BodyKey, place: Place, waking: Waking) {
        let Some(body) = self.bodies.get_mut(key) else { return };
        if !body.place.is_close(&place) {
            body.place = place;
            self.place_changed(key, Some(Quat::from_mat3(&place.rotation)), Pivot::Origin, waking);
        }
    }

    /// Puts a body somewhere else at once, and says what that does to bodies that rest beside it.
    pub fn put_quietly(&mut self, body: BodyKey, pose: Pose, waking: Waking) {
        self.put(body, Place::new(pose), waking);
    }

    /// Turns a body at once, which is then turned as `rotation` says.
    pub fn turn_to(&mut self, key: BodyKey, rotation: Quat, pivot: Pivot, waking: Waking) {
        let Some(center) = self.bodies.get(key).map(|body| match body.motion.and_then(|key| self.motions.get(key)) {
            Some(motion) if pivot == Pivot::Center => motion.center,
            _ => body.place.point(body.center),
        }) else {
            return;
        };
        let Some(body) = self.bodies.get_mut(key) else { return };
        let mut place = Place::new(Pose { rotation, ..Pose::default() });
        place.position = body.place.position;
        if body.place.rotation.abs_diff_eq(place.rotation, f32::EPSILON) {
            return;
        }
        if pivot == Pivot::Center {
            place.position -= place.point(body.center) - center;
        }
        body.place = place;
        self.place_changed(key, Some(rotation), pivot, waking);
    }

    /// Takes the motion of a body and the other bodies of it along, after the body was put somewhere.
    fn place_changed(&mut self, key: BodyKey, rotation: Option<Quat>, pivot: Pivot, waking: Waking) {
        let Some(body) = self.bodies.get(key) else { return };
        let Some((motion_key, _)) = self.motion_of(key) else {
            self.fixed_changed(key, waking);
            return;
        };
        let (center, axes) = (body.place.point(body.center), body.axes.get());
        let Some(motion) = self.motions.get_mut(motion_key) else { return };
        let (mut moved, mut turned) = (0.0, 0.0);
        if pivot == Pivot::Origin {
            moved = center.distance(motion.center);
            motion.center = center;
        }
        if let Some(rotation) = rotation {
            let axes = rotation * axes;
            turned = 2.0 * (motion.axes.conjugate() * axes).xyz().length();
            motion.axes = axes;
        }
        self.update_cell(motion_key);
        self.follow_motion(key, moved, turned);
        if self.bodies.get(key).is_some_and(|body| body.is_added) {
            self.mark(key);
        }
    }

    /// Puts the bodies of a motion to where it is, after it went some meters and turned by some radians.
    fn follow_motion(&mut self, first: BodyKey, moved: f32, turned: f32) {
        let (moved, turned) = (Drift::steps(moved), Drift::angle(turned));
        for key in self.ring_from(first) {
            self.follow_step(key);
            if let Some(body) = self.bodies.get_mut(key) {
                body.drift.add(moved, turned);
            }
        }
    }

    /// Puts a body to where its motion is, and works out how far it got in the last step and can get in the next one.
    pub(super) fn follow_step(&mut self, key: BodyKey) {
        let Some((_, motion)) = self.motion_of(key) else { return };
        let (center, axes) = (motion.center, motion.axes);
        let angle = motion.last_spin.length() * self.seconds;
        let way = motion.last_velocity.length() * self.seconds;
        let Some(body) = self.bodies.get_mut(key) else { return };
        body.place = body.place_at(center, axes);
        body.drift.turned = Drift::angle(angle).min(u8::MAX.into()) as u8;
        body.drift.moved = Drift::steps_up(angle * body.radius + way);
        let pose = body.place.pose();
        self.world.put(key, pose);
        self.update_reach_if_new(key);
    }

    /// Looks again which cells a body can come into, and remembers whether they are others than before.
    fn update_reach_if_new(&mut self, key: BodyKey) {
        let bounds = self.reach_of(key);
        if let Some(body) = self.bodies.get_mut(key).filter(|body| body.bounds != bounds) {
            body.bounds = bounds;
            body.has_new_bounds = true;
            self.surround(key);
        }
    }

    /// Wakes what rests beside something that never moves and was put somewhere else.
    fn fixed_changed(&mut self, key: BodyKey, waking: Waking) {
        let Some(body) = self.bodies.get_mut(key) else { return };
        body.follow_nothing();
        let (pose, is_added, old) = (body.place.pose(), body.is_added, body.bounds);
        if is_added {
            body.drift.lose();
            self.todo_for(key).contacts = true;
        }
        self.world.put(key, pose);
        let new = self.reach_of(key);
        if new == old {
            return;
        }
        let Some(body) = self.bodies.get_mut(key) else { return };
        body.bounds = new;
        let last = body.last_bounds;
        self.surround(key);
        if !is_added || waking == Waking::Nobody {
            return;
        }
        for other in self.resting_in(&old) {
            let is_left = self.bodies.get(other).is_some_and(|other| !other.bounds.touches(&new));
            if waking == Waking::All || is_left {
                self.mark(other);
            }
        }
        for other in self.resting_in(&new) {
            let is_new = self.bodies.get(other).is_some_and(|other| !other.last_bounds.touches(&last));
            if waking == Waking::All || is_new {
                self.mark(other);
            }
        }
    }

    /// Lets a body move in another way. Nothing that never moves does.
    pub(super) fn set_speed(&mut self, key: BodyKey, speed: Velocity) {
        let Some((_, motion)) = self.motion_of(key) else { return };
        let now = motion.speed();
        let is_same = |one: Vec3, other: Vec3| one.abs_diff_eq(other, f32::EPSILON);
        if !is_same(now.linear, speed.linear) || !is_same(now.angular, speed.angular) {
            self.hit(key, |motion| motion.set_speed(speed));
        }
    }

    /// Lets something change how a body moves. It wakes, as does all that rests together with it.
    pub(super) fn hit(&mut self, key: BodyKey, change: impl FnOnce(&mut Motion)) {
        let Some(body) = self.bodies.get(key) else { return };
        let Some(motion) = body.motion.and_then(|motion| self.motions.get_mut(motion)) else { return };
        change(motion);
        if body.is_resting() {
            self.mark(key);
        }
        for body in self.ring_from(key) {
            self.update_reach(body);
        }
    }

    /// Hits a body so that a point of it moves with a velocity afterwards, both in units of the game.
    pub fn set_velocity_at(&mut self, body: BodyKey, velocity: Vec3, point: Vec3) {
        self.hit(body, |motion| motion.set_velocity_at(velocity / METER, point / METER));
    }

    /// The velocity that brings a body somewhere after some seconds, in units of the game. Nothing that never moves has one.
    pub fn velocity_to(&self, body: BodyKey, pose: Pose, seconds: f32) -> Option<Velocity> {
        let speed = self.speed_to(body, &Place::new(pose), seconds)?;
        Some(Velocity { linear: speed.linear * METER, ..speed })
    }

    /// The speed that brings a body somewhere after some seconds.
    pub(super) fn speed_to(&self, key: BodyKey, place: &Place, seconds: f32) -> Option<Velocity> {
        let (_, motion) = self.motion_of(key)?;
        let body = self.bodies.get(key)?;
        let linear = (place.point(body.center) - motion.center) / seconds;
        let turn = Quat::from_mat3(&place.rotation) * Quat::from_mat3(&body.place.rotation).conjugate();
        Some(Velocity { linear, angular: shortest_turn(turn) / seconds })
    }

    /// Where a body will be after some seconds if nothing touches it, or was before, in units of the game.
    ///
    /// This is for drawing between two steps. Speeds are those of the next step for what will be, and those of the last
    /// one for what was.
    pub fn predicted(&self, key: BodyKey, seconds: f32) -> Option<Pose> {
        let body = self.bodies.get(key)?;
        let Some((_, motion)) = self.motion_of(key) else { return Some(body.place.pose()) };
        let (velocity, spin) =
            if seconds > 0.0 { (motion.velocity, motion.spin) } else { (motion.last_velocity, motion.last_spin) };
        let (center, axes) = motion.after(seconds, velocity, spin);
        Some(body.place_at(center, axes).pose())
    }

    /// Takes back all of the last step of a body but a part, as if it had met something on its way.
    pub fn take_back(&mut self, key: BodyKey, part: f32) {
        let seconds = self.seconds;
        let Some(motion) = self.bodies.get(key).and_then(|body| self.motions.get_mut(body.motion?)) else { return };
        motion.take_back(part, seconds);
        self.follow_motion(key, 0.0, 0.0);
    }

    /// Lets something else move a body.
    fn set_mover(&mut self, key: BodyKey, mover: Mover) {
        let Some(body) = self.bodies.get(key) else { return };
        let (weight, properties) = (body.weight, body.properties);
        match (mover, self.motion_of(key).map(|(_, motion)| motion.is_keyframed())) {
            (Mover::Fixed, Some(_)) => self.hold_still(key),
            (Mover::Keyframed, Some(false)) => self.set_mass(key, 0.0),
            (Mover::Keyframed, None) => {
                // What the file says of its motion is not asked, and no file has that for something that never moves.
                let shape = self.weight_of_shape(key).unwrap_or(weight);
                let weight = Weight { center: shape.center, ..Weight::NONE };
                self.let_move(key, &weight, Properties::KEYFRAMED);
            }
            // What has no weight cannot be moved by anything else than the game.
            (Mover::Dynamic, Some(true)) => {
                if weight.is_known() {
                    self.set_mass(key, weight.kilograms);
                }
            }
            (Mover::Dynamic, None) if weight.is_known() => self.let_move(key, &weight, properties),
            (Mover::Fixed, None) | (Mover::Keyframed, Some(true)) | (Mover::Dynamic, None | Some(false)) => {}
        }
    }

    /// Lets a body move that never did.
    fn let_move(&mut self, key: BodyKey, weight: &Weight, properties: Properties) {
        let motion = self.add_motion(key, weight, properties);
        self.hold_together(key, motion);
        if self.bodies.get(key).is_some_and(|body| body.is_added) {
            self.wake_one(key);
            self.renew_contacts(key);
        }
    }

    /// Lets a body never move again.
    fn hold_still(&mut self, key: BodyKey) {
        let Some(body) = self.bodies.get(key) else { return };
        let is_added = body.is_added;
        // What rested with it wakes before the next step.
        self.mark(key);
        self.stop_one(key);
        self.let_go(key);
        self.fix(key);
        if is_added {
            self.renew_contacts(key);
        }
    }

    /// Lets a body without a motion be one of those that never move.
    pub(super) fn fix(&mut self, key: BodyKey) {
        if let Some(body) = self.bodies.get_mut(key) {
            body.follow_nothing();
            self.update_reach(key);
        }
    }

    /// Gives a body another mass. Without one, only the game moves it from then on.
    fn set_mass(&mut self, key: BodyKey, kilograms: f32) {
        let Some((motion_key, motion)) = self.motion_of(key) else { return };
        let (is_held, others) = (motion.is_keyframed(), self.ring_from(key));
        let Some(body) = self.bodies.get(key) else { return };
        let (weight, place, center) = (body.weight, body.place, body.center);
        // What the game lets go of again is as hard to turn as its shape, whatever its file says.
        let shape = if is_held { self.weight_of_shape(key).unwrap_or(weight) } else { weight };
        let Some(motion) = self.motions.get_mut(motion_key) else { return };
        if kilograms <= 0.0 {
            if !is_held {
                motion.hold();
                for body in others {
                    self.renew_contacts(body);
                }
            }
            return;
        }
        let factor = if weight.is_known() { kilograms / weight.kilograms } else { 1.0 };
        if !is_held {
            motion.set_mass(kilograms);
        } else if weight.is_known() {
            motion.set_weight(&Weight { center, ..shape.weighing(kilograms) }.at(&place));
            motion.properties = Properties::MOVING;
            self.renew_contacts(key);
        }
        if let Some(motion) = self.motions.get_mut(motion_key) {
            motion.heaviness = factor;
        }
        if is_held {
            // The axes may be others now. The original forgets that, and what is held together jumps when it is moved next.
            self.follow_weight(motion_key);
        }
    }

    /// Puts the center of mass of a body somewhere else in the world, in units of the game.
    pub fn set_center(&mut self, key: BodyKey, center: Vec3) {
        let Some((motion_key, _)) = self.motion_of(key) else { return };
        if self.bodies.get(key).is_some_and(Body::is_resting) {
            self.mark(key);
        }
        if let Some(motion) = self.motions.get_mut(motion_key) {
            motion.center = center / METER;
        }
        for key in self.ring_from(key) {
            let bounds = self.own_bounds(key);
            if let (Some(body), Some(motion)) = (self.bodies.get_mut(key), self.motions.get(motion_key)) {
                body.follow_center(motion);
                body.measure(motion, &bounds);
            }
        }
    }

    /// Changes what a motion does by itself, such as how fast it can be.
    pub fn set_properties(&mut self, body: BodyKey, properties: Properties) {
        if let Some(motion) = self.bodies.get(body).and_then(|body| self.motions.get_mut(body.motion?)) {
            motion.properties = properties;
        }
    }

    /// Lets a body collide with other things.
    fn set_filter(&mut self, key: BodyKey, filter: Filter) {
        if self.world.filter(key).is_none_or(|known| known == filter) {
            return;
        }
        self.world.set_filter(key, filter);
        if self.bodies.get(key).is_some_and(|body| body.is_added) {
            self.renew_contacts(key);
        }
    }

    /// Changes one of the materials of a body, by its place in the [description](crate::Body::materials).
    pub fn set_material(&mut self, key: BodyKey, index: usize, material: Material) {
        if self.world.materials(key).get(index).is_some_and(|known| *known != material) {
            self.world.set_material(key, index, material);
            self.renew_contacts(key);
        }
    }

    /// Takes more or less care with the contacts of a body.
    pub fn set_quality(&mut self, key: BodyKey, quality: Quality) {
        if let Some(body) = self.bodies.get_mut(key).filter(|body| body.quality != quality) {
            body.quality = quality;
            self.renew_contacts(key);
        }
    }

    /// Notices things that are farther away from a body, in units of the game, as if it could soon have a velocity.
    ///
    /// Without a margin, only the cells of the next step have room for the velocity.
    pub fn look_ahead(&mut self, key: BodyKey, margin: f32, velocity: Vec3) {
        let (margin, velocity, seconds) = (margin / METER, velocity / METER, self.seconds);
        let Some(body) = self.bodies.get_mut(key) else { return };
        let Some(motion) = body.motion.and_then(|motion| self.motions.get_mut(motion)) else { return };
        if margin == body.margin && velocity == Vec3::ZERO {
            return;
        }
        if margin > 0.0 {
            body.margin = margin;
            motion.longest_push = super::packed::rounded(margin);
            motion.expected_velocity = velocity.to_array().map(super::packed::cut).into();
        }
        if self.bodies.get(key).is_some_and(Body::is_resting) {
            self.mark(key);
        }
        for body in self.ring_from(key) {
            if margin > 0.0 {
                self.update_reach(body);
            } else {
                self.widen(body, velocity * seconds);
            }
        }
    }

    /// Makes room for a way in the cells of a body.
    fn widen(&mut self, key: BodyKey, way: Vec3) {
        let Some(body) = self.bodies.get_mut(key) else { return };
        let bounds = self.grid.bounds(&body.bounds);
        let moved = Bounds { min: bounds.min + way, max: bounds.max + way };
        body.bounds = self.grid.cells(&bounds.with(moved));
        self.surround(key);
    }

    /// Gives a body another size. Its weight stays as it is, as in the original.
    fn set_scale(&mut self, key: BodyKey, scale: f32) {
        self.world.set_scale(key, scale);
        if self.bodies.get(key).is_some_and(Body::is_resting) {
            self.mark(key);
        }
        self.renew_contacts(key);
        let bounds = self.own_bounds(key);
        let Some(body) = self.bodies.get_mut(key) else { return };
        match body.motion.and_then(|motion| self.motions.get(motion)) {
            Some(motion) => {
                body.measure(motion, &bounds);
                for body in self.ring_from(key) {
                    self.update_reach(body);
                }
            }
            None => self.fixed_changed(key, Waking::All),
        }
    }

    /// Whether the motion of a body may come to rest. Nothing that may not can be put to rest either.
    pub fn allow_rest(&mut self, key: BodyKey, is_allowed: bool) {
        let Some(motion) = self.bodies.get(key).and_then(|body| self.motions.get_mut(body.motion?)) else { return };
        if is_allowed {
            motion.rest.sights = motion.rest.sights.or(Some(0));
            return;
        }
        motion.rest.sights = None;
        if self.bodies.get(key).is_some_and(Body::is_resting) {
            self.mark(key);
        }
    }

    /// Lets a body go through everything that it comes near from now on, or not any more.
    ///
    /// This only counts when two bodies come near each other. What touches already goes on doing so until both part, and
    /// what the body is in when it stops going through things does not push it out. So a limb can be taken out of a wall.
    pub fn let_through(&mut self, key: BodyKey, goes_through: bool) {
        if let Some(body) = self.bodies.get_mut(key) {
            body.goes_through = goes_through;
        }
    }

    /// Lets all contacts of a body be found anew, and wakes it, or what rests beside it if it never moves.
    pub(super) fn renew_contacts(&mut self, key: BodyKey) {
        let Some(body) = self.bodies.get(key) else { return };
        let (bounds, is_fixed, is_added) = (body.bounds, body.motion.is_none(), body.is_added);
        if is_fixed {
            for other in self.resting_in(&bounds) {
                self.mark(other);
            }
        } else {
            self.mark(key);
        }
        let Some(body) = self.bodies.get_mut(key) else { return };
        body.needs_contacts = true;
        if body.last_bounds != Box16::EMPTY {
            body.last_bounds = Box16::EMPTY;
            if is_fixed && is_added {
                self.todo_for(key).contacts = true;
            }
        }
    }
}

/// The shortest way to turn as `turn` does: the axis, as long as the angle in radians.
fn shortest_turn(turn: Quat) -> Vec3 {
    /// What is smaller is an error of rounding, in radians.
    const SMALLEST: f32 = 7e-5;
    let turn = if turn.w < 0.0 { -turn } else { turn };
    let axis = turn.normalize().to_scaled_axis();
    if axis.length() < SMALLEST { Vec3::ZERO } else { axis }
}

fn in_meters(velocity: Velocity) -> Velocity {
    Velocity { linear: velocity.linear / METER, ..velocity }
}
