//! A piece of debris, and how it moves through a part of a step.

use std::{iter, ops::Range, sync::Arc};

use glam::{Mat3, Quat, Vec3};

use super::{
    Balls, PieceKey, Push, Rules, State,
    contact::{self, Contact, Probe},
    grains::Grains,
    obstacle::{Form, Obstacle, ObstacleId, Placed},
};
use crate::{
    body::{Pose, Velocity},
    shape::Bounds,
};

/// A piece of debris.
#[derive(Clone, Debug)]
pub(super) struct Piece {
    pub key: PieceKey,
    pub grains: Arc<Grains>,
    /// Where the center of its balls is.
    center: Vec3,
    rotation: Quat,
    velocity: Vec3,
    /// The axis that it turns around, as long as the angle of each second.
    spin: Vec3,
    rest: Rest,
    /// The obstacles that it touches.
    pub lies_on: Vec<ObstacleId>,
    /// The pieces that it touches.
    pub leans_on: Vec<PieceKey>,
}

/// Whether a piece moves.
#[derive(Clone, Copy, Debug)]
enum Rest {
    /// It does, but for some seconds it has not come far from this place.
    Awake {
        near: (Vec3, Quat),
        seconds: f32,
    },
    Asleep,
}

/// A piece that moves, during a step.
#[derive(Debug)]
pub(super) struct Mover {
    /// Its place in the list of pieces.
    pub piece: usize,
    near: Nearby,
    /// The pieces that it can come near to, by their places in the list.
    pub others: Vec<u32>,
    /// Where its balls begin in the list of all.
    pub first: usize,
    /// The speed with which it came into this part of the step.
    incoming: Velocity,
    /// Where it will be, seen from where it was.
    shift: Vec3,
    rotation: Quat,
    velocity: Velocity,
    /// Its balls, seen from where its center was.
    balls: Vec<Vec3>,
    contacts: Vec<Contact>,
    /// The obstacle of each contact, by its place in the list.
    obstacles: Vec<u32>,
    pairs: Vec<Pair>,
}

/// Everything solid that a piece can come near to.
#[derive(Debug, Default)]
pub(super) struct Nearby {
    /// Obstacles by their places in the list, with the part of `triangles` that belongs to each.
    obstacles: Vec<(u32, Range<usize>)>,
    triangles: Vec<u32>,
}

/// Where the balls of another piece are in the list of all.
#[derive(Clone, Copy, Debug)]
pub(super) struct Other {
    pub first: usize,
    pub is_awake: bool,
}

/// Two balls of different pieces that are close to each other.
#[derive(Clone, Copy, Debug)]
struct Pair {
    own: u32,
    /// The place of the other one in the list of all.
    other: u32,
    /// The place of its piece in the list of pieces.
    piece: u32,
    /// From the center of this piece to that of the other one.
    between: Vec3,
    /// Which part of the way apart this one goes.
    share: f32,
}

/// A place where a piece ran into something.
#[derive(Clone, Copy, Debug)]
struct Hit {
    /// Where that is, seen from the center of the piece.
    arm: Vec3,
    /// Where the surface faces.
    normal: Vec3,
    /// How fast the piece should go away from it after that.
    leaves: f32,
    /// How fast the surface moves.
    drift: Vec3,
}

/// What is not farther apart than this counts as touching.
const TOUCH: f32 = 0.1;

impl Piece {
    pub fn new(key: PieceKey, grains: Arc<Grains>, pose: Pose, velocity: Velocity) -> Self {
        let Pose { position, rotation } = pose;
        let center = position + rotation * grains.center();
        Self {
            key,
            grains,
            center,
            rotation,
            velocity: velocity.linear,
            spin: velocity.angular,
            rest: Rest::Awake { near: (center, rotation), seconds: 0.0 },
            lies_on: Vec::new(),
            leans_on: Vec::new(),
        }
    }

    pub fn state(&self) -> State {
        let position = self.center - self.rotation * self.grains.center();
        State {
            pose: Pose { position, rotation: self.rotation },
            velocity: Velocity { linear: self.velocity, angular: self.spin },
            is_awake: self.is_awake(),
        }
    }

    pub fn is_awake(&self) -> bool {
        matches!(self.rest, Rest::Awake { .. })
    }

    /// Whether it does not hold what leans on it.
    pub fn is_falling(&self) -> bool {
        /// Slower ones only settle.
        const SPEED: f32 = 20.0;
        self.is_awake() && self.velocity.length_squared() > SPEED * SPEED
    }

    pub fn wake(&mut self) {
        self.rest = Rest::Awake { near: (self.center, self.rotation), seconds: 0.0 };
    }

    pub fn fall_asleep(&mut self) {
        (self.velocity, self.spin) = (Vec3::ZERO, Vec3::ZERO);
        self.rest = Rest::Asleep;
    }

    /// Whether it lies on something or leans on another piece.
    pub fn touches_something(&self) -> bool {
        !self.lies_on.is_empty() || !self.leans_on.is_empty()
    }

    /// Its weight, where each ball weighs 1.
    pub fn mass(&self) -> f32 {
        self.grains.count() as f32
    }

    /// What its motion is worth.
    pub fn energy(&self) -> f32 {
        self.energy_of(Velocity { linear: self.velocity, angular: self.spin }, self.rotation)
    }

    fn energy_of(&self, velocity: Velocity, rotation: Quat) -> f32 {
        let spin = rotation.inverse() * velocity.angular;
        0.5 * self.mass() * (velocity.linear.length_squared() + spin.dot(self.grains.inertia * spin))
    }

    /// Its balls, seen from its center.
    pub fn balls(&self) -> impl Iterator<Item = Vec3> {
        let rotation = Mat3::from_quat(self.rotation);
        self.grains.points.iter().map(move |&point| rotation * point)
    }

    /// The box that it can come into in some seconds.
    pub fn reach(&self, rules: &Rules, seconds: f32) -> Bounds {
        /// For what pushes it aside.
        const MARGIN: f32 = 2.0;
        let size = self.grains.reach + rules.radius + MARGIN;
        if !self.is_awake() {
            return Bounds::around([self.center]).grown(size);
        }
        let way = (self.velocity + rules.gravity * seconds).clamp_length_max(rules.top_speed) * seconds;
        let first_way = self.velocity.clamp_length_max(rules.top_speed) * seconds;
        Bounds::around([self.center, self.center + first_way, self.center + way]).grown(size)
    }

    /// Makes it faster if a push reaches it.
    pub fn push(&mut self, push: &Push) {
        let away = self.center - push.center;
        let distance = away.length();
        if distance > push.radius || push.radius <= 0.0 {
            return;
        }
        let [at_border, at_center] = push.speeds;
        let count = self.mass();
        let (mut linear, mut turning) = (Vec3::ZERO, Vec3::ZERO);
        for ball in self.balls() {
            let away = away + ball;
            let part = (away.length() / push.radius).min(1.0);
            let way = (away.normalize_or_zero() + Vec3::Z * push.lift).normalize_or_zero();
            let speed = way * (at_center + (at_border - at_center) * part);
            linear += speed / count;
            turning += ball.cross(speed) / count;
        }
        if linear == Vec3::ZERO || !linear.is_finite() {
            return;
        }
        self.velocity += linear;
        self.spin += self.grains.turn_by(self.rotation, turning);
        self.wake();
    }

    /// Takes over where it has come to.
    pub fn follow(&mut self, mover: &Mover) {
        let center = self.center + mover.shift;
        let Velocity { linear, angular } = mover.velocity;
        if center.is_finite() && mover.rotation.is_finite() && linear.is_finite() && angular.is_finite() {
            (self.center, self.rotation) = (center, mover.rotation);
            (self.velocity, self.spin) = (linear, angular);
        } else {
            self.fall_asleep();
        }
    }

    pub fn touch(&mut self, obstacles: impl Iterator<Item = ObstacleId>) {
        self.lies_on.clear();
        for obstacle in obstacles {
            if !self.lies_on.contains(&obstacle) {
                self.lies_on.push(obstacle);
            }
        }
    }

    /// Falls asleep if it has hardly moved for a while and lies on something.
    pub fn settle(&mut self, rules: &Rules, seconds: f32) {
        const A_WHILE: f32 = 0.5;

        let Rest::Awake { near: (center, rotation), seconds: still } = &mut self.rest else { return };
        let turned = rotation.angle_between(self.rotation) * self.grains.reach.max(rules.radius);
        if self.center.distance(*center) + turned > rules.rest_speed * A_WHILE {
            (*center, *rotation, *still) = (self.center, self.rotation, 0.0);
            return;
        }
        *still += seconds;
        if *still >= A_WHILE && self.touches_something() {
            self.fall_asleep();
        }
    }
}

impl Hit {
    /// How fast a piece goes away from what it hit, at the place where it did.
    fn speed(&self, velocity: Velocity) -> f32 {
        self.normal.dot(velocity.linear + velocity.angular.cross(self.arm) - self.drift)
    }

    /// One that stands for several, or nothing if they are on opposite sides.
    fn middle(hits: &[Self]) -> Option<Self> {
        let part = 1.0 / hits.len() as f32;
        let normal = hits.iter().map(|hit| hit.normal).sum::<Vec3>().try_normalize()?;
        let arm = hits.iter().map(|hit| hit.arm * part).sum();
        let drift = hits.iter().map(|hit| hit.drift * part).sum();
        let leaves = hits.iter().map(|hit| hit.leaves * part).sum();
        Some(Self { arm, normal, leaves, drift })
    }
}

impl Nearby {
    /// Adds an obstacle, with its triangles in a box of the world.
    pub fn add(&mut self, index: u32, obstacle: &Obstacle, bounds: &Bounds) {
        let first = self.triangles.len();
        if let Form::Surface { surface, .. } = &obstacle.form {
            let back = obstacle.between(0.0, 1.0).back;
            let corners = back.iter().flat_map(|back| bounds.corners().map(|corner| back.point(corner)));
            surface.near(&Bounds::around(corners), &mut self.triangles);
            if self.triangles.len() == first {
                return;
            }
        }
        self.obstacles.push((index, first..self.triangles.len()));
    }

    fn iter(&self) -> impl Iterator<Item = (u32, &[u32])> {
        self.obstacles.iter().map(|(index, triangles)| (*index, &self.triangles[triangles.clone()]))
    }
}

impl Mover {
    pub fn new(piece: usize, near: Nearby, others: Vec<u32>) -> Self {
        Self {
            piece,
            near,
            others,
            first: 0,
            incoming: Velocity::default(),
            shift: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            velocity: Velocity::default(),
            balls: Vec::new(),
            contacts: Vec::new(),
            obstacles: Vec::new(),
            pairs: Vec::new(),
        }
    }

    /// Whether no other piece is near.
    pub fn is_alone(&self) -> bool {
        self.pairs.is_empty()
    }

    pub fn range(&self) -> Range<usize> {
        self.first..self.first + self.balls.len()
    }

    pub fn balls(&self) -> &[Vec3] {
        &self.balls
    }

    pub fn shift(&self) -> Vec3 {
        self.shift
    }

    /// The obstacles that it touches, maybe several times.
    pub fn touched(&self) -> impl Iterator<Item = u32> {
        iter::zip(&self.contacts, &self.obstacles).filter(|(contact, _)| self.is_at(contact)).map(|(_, &index)| index)
    }

    /// The pieces that it touches, by their places in the list.
    pub fn touched_pieces(&self) -> impl Iterator<Item = u32> {
        // Those of one piece come one after another.
        let mut last = None;
        self.pairs.iter().map(|pair| pair.piece).filter(move |&piece| last.replace(piece) != Some(piece))
    }

    /// Whether something that moves touches it.
    pub fn is_pushed(&self) -> bool {
        self.contacts.iter().any(|contact| contact.drift != Vec3::ZERO && self.is_at(contact))
    }

    fn is_at(&self, contact: &Contact) -> bool {
        contact.normal.dot(self.balls[contact.grain as usize]) < contact.distance + TOUCH
    }

    /// Moves it as if nothing was in its way.
    pub fn predict(&mut self, piece: &Piece, rules: &Rules, seconds: f32) {
        let kept = (1.0 - rules.damping * seconds).max(0.0);
        let linear = ((piece.velocity + rules.gravity * seconds) * kept).clamp_length_max(rules.top_speed);
        // Turning by more than this in one part cannot be told from turning the other way.
        let angular = (piece.spin * kept).clamp_length_max(2.0 / seconds);
        self.incoming = Velocity { linear, angular };
        self.shift = linear * seconds;
        self.rotation = (Quat::from_scaled_axis(angular * seconds) * piece.rotation).normalize();
        self.place_balls(piece);
    }

    fn place_balls(&mut self, piece: &Piece) {
        let rotation = Mat3::from_quat(self.rotation);
        self.balls.clear();
        self.balls.extend(piece.grains.points.iter().map(|&point| self.shift + rotation * point));
    }

    pub fn meet_obstacles(&mut self, piece: &Piece, obstacles: &[Placed<'_>], rules: &Rules) {
        self.contacts.clear();
        self.obstacles.clear();
        let probe = Probe { center: piece.center, grains: &self.balls, radius: rules.radius };
        for (index, triangles) in self.near.iter() {
            probe.meet(&obstacles[index as usize], triangles, &mut self.contacts);
            self.obstacles.resize(self.contacts.len(), index);
        }
    }

    /// Finds which balls are close to those of other pieces.
    pub fn meet_pieces(&mut self, piece: &Piece, others: &[(u32, &Piece, Other)], all: &Balls, rules: &Rules) {
        /// How much farther than touching still counts.
        const MARGIN: f32 = 0.5;

        self.pairs.clear();
        let limit = 2.0 * rules.radius + MARGIN;
        for &(index, other, Other { first, is_awake }) in others {
            let between = other.center - piece.center;
            let range = first..first + other.grains.count();
            // The first ball of each says enough about where they are.
            let gap = between + all.now[first] - self.balls[0];
            if gap.length() > limit + 2.0 * (piece.grains.reach + other.grains.reach) {
                continue;
            }
            for (own, ball) in (0..).zip(&self.balls) {
                for other in range.clone() {
                    if ball.distance_squared(between + all.now[other]) < limit * limit {
                        let share = if is_awake { 0.5 } else { 1.0 };
                        self.pairs.push(Pair { own, other: other as u32, piece: index, between, share });
                    }
                }
            }
        }
    }

    /// Pushes its balls out of what they are in, and then finds the place of the piece that fits them best.
    pub fn round(&mut self, piece: &Piece, all: &Balls, rules: &Rules) {
        /// Going farther than half of the way makes up for the others, which are only seen where they were. In piles of 80,
        /// pieces press 0.7 deep into each other with this, and 2 with 1.
        const EAGERNESS: f32 = 1.5;

        let start = &all.start[self.range()];
        // Of all pairs, each ball takes the middle, so that it does not jump out between two others.
        let mut pushed = vec![(Vec3::ZERO, 0_u32); if self.pairs.is_empty() { 0 } else { self.balls.len() }];
        for pair in &self.pairs {
            let (own, other) = (pair.own as usize, pair.other as usize);
            let apart = self.balls[own] - pair.between - all.now[other];
            let distance = apart.length();
            let depth = 2.0 * rules.radius - distance;
            if depth <= 0.0 {
                continue;
            }
            // Two in the same place go apart along the line between their pieces.
            let normal = apart.try_normalize().or_else(|| (-pair.between).try_normalize()).unwrap_or(Vec3::Z);
            let way = (self.balls[own] - start[own]) - (all.now[other] - all.start[other]);
            let limits = [rules.friction_between; 2];
            let (sum, count) = &mut pushed[own];
            *sum += (normal * depth + rub(way, normal, depth, limits)) * pair.share;
            *count += 1;
        }
        for (ball, (sum, count)) in iter::zip(&mut self.balls, pushed) {
            *ball += sum * EAGERNESS / count.max(1) as f32;
        }
        // Obstacles come last, as they do not give way.
        for contact in &self.contacts {
            let own = contact.grain as usize;
            let depth = contact.distance - contact.normal.dot(self.balls[own]);
            if depth > 0.0 {
                let ball = self.balls[own] + contact.normal * depth;
                let way = ball - start[own] - contact.drift;
                self.balls[own] = ball + rub(way, contact.normal, depth, rules.friction);
            }
        }
        self.fit(piece);
    }

    /// Finds the place of the piece whose balls are the nearest to where they were pushed, and puts them back into it.
    fn fit(&mut self, piece: &Piece) {
        /// It is found in steps, which soon become tiny, as it is almost there at the beginning.
        const STEPS: u8 = 4;

        let points = &piece.grains.points;
        self.shift = self.balls.iter().sum::<Vec3>() / points.len() as f32;
        let mut spread = Mat3::ZERO;
        for (&ball, &point) in iter::zip(&self.balls, points) {
            let ball = ball - self.shift;
            spread += Mat3::from_cols(ball * point.x, ball * point.y, ball * point.z);
        }
        for _ in 0..STEPS {
            let turned = Mat3::from_quat(self.rotation);
            let axes = [(turned.x_axis, spread.x_axis), (turned.y_axis, spread.y_axis), (turned.z_axis, spread.z_axis)];
            let turn: Vec3 = axes.iter().map(|(own, wanted)| own.cross(*wanted)).sum();
            let weight = axes.iter().map(|(own, wanted)| own.dot(*wanted)).sum::<f32>().abs();
            let turn = turn / (weight + 1e-6);
            if turn.length_squared() < 1e-14 {
                break;
            }
            self.rotation = (Quat::from_scaled_axis(turn) * self.rotation).normalize();
        }
        self.place_balls(piece);
    }

    /// Ends a part of a step: nothing is left inside of an obstacle, and the way of the piece becomes its speed.
    pub fn finish(&mut self, piece: &Piece, obstacles: &[Placed<'_>], rules: &Rules, seconds: f32) {
        let mut lifted = Vec3::ZERO;
        for _ in 0..2 {
            for contact in &self.contacts {
                let depth = contact.distance - contact.normal.dot(self.balls[contact.grain as usize] + lifted);
                lifted += contact.normal * depth.max(0.0);
            }
        }
        self.shift += lifted;
        self.stop_at_walls(piece, obstacles);
        self.place_balls(piece);

        let turn = self.rotation * piece.rotation.inverse();
        let turn = if turn.w < 0.0 { -turn } else { turn };
        self.velocity = Velocity { linear: self.shift / seconds, angular: turn.to_scaled_axis() / seconds };
        self.bounce(piece, rules, seconds);
    }

    /// Keeps the center on its side of walls. All that makes sure that no piece gets through one depends on that.
    fn stop_at_walls(&mut self, piece: &Piece, obstacles: &[Placed<'_>]) {
        /// How far it stays away, so that rounding cannot put it on the other side.
        const DISTANCE: f32 = 0.1;

        let free = self.near.iter().filter_map(|(index, triangles)| {
            contact::way_out(piece.center, self.shift, &obstacles[index as usize], triangles)
        });
        if let Some(free) = free.min_by(f32::total_cmp) {
            let length = self.shift.length();
            self.shift *= (free - DISTANCE / length).max(0.0);
        }
    }

    /// Gives it the speed that what it hit leaves it.
    fn bounce(&mut self, piece: &Piece, rules: &Rules, seconds: f32) {
        /// What is slower does not bounce.
        const FAST: f32 = 40.0;
        /// How often all contacts are gone through at the most. What lands has several, and each changes the others.
        const PASSES: u8 = 8;
        /// Smaller changes of the speed do not matter.
        const SMALL: f32 = 1.0;

        let hit = |contact: &Contact| {
            let arm = self.balls[contact.grain as usize] - self.shift;
            let hit = Hit { arm, normal: contact.normal, leaves: 0.0, drift: contact.drift / seconds };
            let before = hit.speed(self.incoming);
            let leaves = if before < -FAST { -before * rules.bounce } else { 0.0 };
            (self.is_at(contact) && before < 0.0).then_some(Hit { leaves, ..hit })
        };
        let hits: Vec<_> = self.contacts.iter().filter_map(hit).collect();
        // All of them as one come first, which is all that a piece needs that lands flat.
        let together = (hits.len() > 1).then(|| Hit::middle(&hits)).flatten();
        if let Some(together) = together {
            self.take(piece, &together);
        }
        for _ in 0..PASSES {
            let changes = hits.iter().map(|hit| self.take(piece, hit));
            if changes.fold(0.0, f32::max) < SMALL {
                break;
            }
        }
        self.velocity.linear = self.velocity.linear.clamp_length_max(rules.top_speed);
    }

    /// Changes the speed so that it leaves something as it should, and returns by how much.
    fn take(&mut self, piece: &Piece, hit: &Hit) -> f32 {
        let turning = piece.grains.turn_by(self.rotation, hit.arm.cross(hit.normal));
        let impulse = (hit.leaves - hit.speed(self.velocity)) / (1.0 + hit.normal.dot(turning.cross(hit.arm)));
        self.velocity.linear += hit.normal * impulse;
        self.velocity.angular += turning * impulse;
        impulse.abs()
    }

    /// What its motion is worth.
    pub fn energy(&self, piece: &Piece) -> f32 {
        piece.energy_of(self.velocity, self.rotation)
    }

    /// Lets it stop after a part of its way.
    pub fn go_back(&mut self, piece: &Piece, part: f32) {
        self.shift *= part;
        self.rotation = piece.rotation.slerp(self.rotation, part);
        self.velocity = Velocity::default();
        self.place_balls(piece);
    }

    pub fn slow_down(&mut self, part: f32) {
        self.velocity.linear *= part;
        self.velocity.angular *= part;
    }

    /// Adds the pieces to `hit` that rested until this one ran into them.
    pub fn add_hit(&self, pieces: &[Piece], hit: &mut Vec<usize>) {
        /// What is slower only comes to lie on them.
        const SPEED: f32 = 50.0;
        if self.incoming.linear.length_squared() > SPEED * SPEED {
            hit.extend(self.touched_pieces().map(|piece| piece as usize).filter(|&piece| !pieces[piece].is_awake()));
        }
    }
}

/// How far friction holds back something that has gone a `way` along a surface, if it was `depth` deep in it. Up to the
/// first limit it does not slide at all, and after that it is held by the second one.
fn rub(way: Vec3, normal: Vec3, depth: f32, [holds, slides]: [f32; 2]) -> Vec3 {
    let along = way - normal * normal.dot(way);
    let length = along.length();
    if length <= holds * depth { -along } else { -along * (slides * depth / length).min(1.0) }
}
