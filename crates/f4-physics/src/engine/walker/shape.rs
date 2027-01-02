//! Somebody who looks where they can go, and is then put there.

use std::sync::Arc;

use glam::{Quat, Vec3};

use super::{
    Ground, Hold, LEAST_RISE,
    surfaces::{Firmness, Friction, Surface, Wish, glide},
};
use crate::{
    BodyKey, Change, Layers, METER, Physics, Pose,
    body::Filter,
    engine::{Engine, Waking, contact::PieceKey},
    query::{Hit, Near, Sought, Sweep},
    shape::{Part, Shape},
};

/// A shape that is pushed through the world by its own rules.
///
/// In each [step](Self::step), it looks what is around it and in its way, [glides](glide) along all of that, and looks again
/// from there until its time is over. What it touched is remembered, so that standing still needs no luck.
#[derive(Clone, Debug)]
pub struct ShapeWalker {
    /// Its form. If it is a [`Compound`](Shape::Compound), touches say which [part](Touch::own_part) it was.
    pub shape: Arc<Shape>,
    /// What it collides with.
    pub filter: Filter,
    /// The body that others see in its place. Only the game moves it.
    pub body: Option<BodyKey>,
    /// Where its origin is, in meters.
    pub position: Vec3,
    /// How it is turned.
    pub rotation: Quat,
    /// How it wants to move, in meters a second. After a step, it is what came out of that.
    pub velocity: Vec3,
    /// What it can do.
    pub gait: Gait,
    touches: Vec<Touch>,
    triggers: Vec<BodyPiece>,
    /// A point and the front of each triangle that it touched where it last stood.
    fronts: Vec<[Vec3; 2]>,
    /// What it has to push yet.
    shoves: Vec<Shove>,
}

/// What a [`ShapeWalker`] can do, and how it goes about it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gait {
    /// The direction up.
    pub up: Vec3,
    /// How hard it is to slide along what it touches.
    pub friction: Friction,
    /// How much room it leaves before everything, in meters.
    pub gap: f32,
    /// What is so much farther away is still touched.
    pub reach: f32,
    /// How much it matters whether two touches have the same direction, when they are compared.
    pub angle_weight: f32,
    /// How fast surfaces can push it along any axis, in meters a second.
    pub top_speed: f32,
    /// How hard it can push, in newtons.
    pub strength: f32,
    /// How heavy it is on what it stands on, in kilograms.
    pub mass: f32,
    /// The cosine of the steepest slope that it can go up. What is steeper is a wall for it.
    pub steepest: f32,
    /// Which part of what is deep in it it leaves in a second.
    pub way_out: f32,
    /// How often it looks around in a step at most.
    pub looks: u32,
    /// Whether it goes through triangles from behind, and does not notice solids behind a triangle that it touches.
    pub is_one_sided: bool,
}

impl Default for Gait {
    /// The numbers that the original's engine takes if the game says nothing else, but for the direction up.
    fn default() -> Self {
        Self {
            up: Vec3::Z,
            friction: Friction { sliding: 1.0, ..Friction::default() },
            gap: 0.05,
            reach: 0.1,
            angle_weight: 10.0,
            top_speed: 10.0,
            strength: f32::MAX,
            mass: 0.0,
            steepest: 0.0,
            way_out: 1.0,
            looks: 10,
            is_one_sided: false,
        }
    }
}

/// Where a [`ShapeWalker`] touches something, or is about to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    /// The body.
    pub body: BodyKey,
    /// Where on its surface, in meters.
    pub point: Vec3,
    /// The direction away from it.
    pub normal: Vec3,
    /// How much room there is, in meters.
    pub distance: f32,
    /// Which part of the way is before it, if it is only about to touch it.
    pub fraction: f32,
    /// Which piece of the body it is.
    pub piece: PieceKey,
    /// The part of its own shape.
    pub own_part: Option<u32>,
    /// The number of the surface's [material](crate::shape::Material::surface).
    pub surface: u32,
}

/// A piece of a trigger.
type BodyPiece = (BodyKey, PieceKey);

/// Something that somebody pushes as they walk into it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shove {
    /// The body.
    pub body: BodyKey,
    /// Where it is pushed, in meters.
    pub point: Vec3,
    /// How hard, as kilograms times meters a second. 0 is not at all.
    pub impulse: Vec3,
}

/// What a step of a [`ShapeWalker`] has to tell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Notice {
    /// It touches something that it did not touch before.
    Touched(Touch),
    /// It does not touch it any more. A body that is gone has to be expected here.
    Left(Touch),
    /// It ran into somebody else who walks.
    Met(Met),
    /// It came into a trigger.
    Entered(BodyKey),
    /// It went out of one.
    Exited(BodyKey),
}

/// Somebody who walks and was run into.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Met {
    /// Their body.
    pub body: BodyKey,
    /// Where they touch, in meters.
    pub point: Vec3,
    /// The direction from them to whoever ran into them.
    pub normal: Vec3,
    /// How much room is between both, in meters.
    pub distance: f32,
}

/// When a [`ShapeWalker`] pushes what is in its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pushes {
    /// As soon as it is met, so that it is faster when it is met again.
    Now,
    Later,
}

/// What a [`ShapeWalker`] wants to know of the surfaces around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    /// Where it can go.
    Way,
    /// What it stands on. Its wish is a push down then.
    Ground,
}

/// What the game adds to the rules by which a [`ShapeWalker`] walks.
///
/// `()` adds nothing.
pub trait Manners {
    /// Changes what is in the way before somebody glides along it. The first surfaces are those of `touches`, one for each.
    /// After them come the walls in front of steep slopes. More can be added.
    fn arrange(
        &mut self,
        engine: &Engine,
        question: Question,
        touches: &[Touch],
        wish: &Wish,
        surfaces: &mut Vec<Surface>,
    );

    /// Changes how hard something is pushed.
    fn shove(&mut self, engine: &Engine, shove: &mut Shove);

    /// Whether a body belongs to somebody who walks. Those are [told](Notice::Met) and not pushed.
    fn is_walker(&self, engine: &Engine, body: BodyKey) -> bool;
}

/// Everybody walks as the engine alone would let them, and nobody else does.
impl Manners for () {
    fn arrange(&mut self, _: &Engine, _: Question, _: &[Touch], _: &Wish, _: &mut Vec<Surface>) {}

    fn shove(&mut self, _: &Engine, _: &mut Shove) {}

    fn is_walker(&self, _: &Engine, _: BodyKey) -> bool {
        false
    }
}

/// How alike two touches have to be to be one and the same. Less is more alike.
mod likeness {
    /// For one that was known before and one that is found now.
    pub const KNOWN: f32 = 1.1;
    /// For two that are there at the same time.
    pub const SAME: f32 = 0.1;
    /// Touches of two bodies are never alike.
    pub const OTHER_BODY: f32 = 1e5;
}

/// What a walker finds while it looks somewhere.
#[derive(Debug, Default)]
struct Found {
    touches: Vec<Touch>,
    /// Whether each of them is a triangle.
    triangles: Vec<bool>,
}

impl Found {
    /// Forgets solids that are behind a triangle that was found before them, or one of those at the `fronts`.
    ///
    /// As in the original, the one just before a solid does not count.
    fn hide(&mut self, fronts: &[[Vec3; 2]]) {
        let hides = |point: Vec3, front: Vec3, solid: &Touch| (point - solid.point).dot(front) > 0.0;
        for place in (0..self.touches.len()).rev().filter(|&place| !self.triangles[place]).collect::<Vec<_>>() {
            let Some(solid) = self.touches.get(place).copied() else { continue };
            let before = self.touches.iter().zip(&self.triangles).take(place.saturating_sub(1));
            let is_hidden =
                before.filter(|(_, is_triangle)| **is_triangle).any(|(it, _)| hides(it.point, it.normal, &solid))
                    || fronts.iter().any(|&[point, front]| hides(point, front, &solid));
            if is_hidden {
                self.touches.remove(place);
                self.triangles.remove(place);
            }
        }
    }
}

impl ShapeWalker {
    /// Somebody at the origin who stands still.
    pub fn new(shape: Arc<Shape>, filter: Filter, gait: Gait) -> Self {
        Self {
            shape,
            filter,
            body: None,
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            velocity: Vec3::ZERO,
            gait,
            touches: Vec::new(),
            triggers: Vec::new(),
            fronts: Vec::new(),
            shoves: Vec::new(),
        }
    }

    /// What it touches, or is about to.
    pub fn touches(&self) -> &[Touch] {
        &self.touches
    }

    /// The triggers that it is in, each as often as pieces of it are met.
    pub fn triggers(&self) -> impl ExactSizeIterator<Item = BodyKey> {
        self.triggers.iter().map(|(body, _)| *body)
    }

    /// Forgets what it touched, as after it was put somewhere else.
    pub fn forget(&mut self) {
        self.touches.clear();
    }

    /// Gives it another form. It touches nothing then until it looks again.
    pub fn set_shape(&mut self, shape: Arc<Shape>, notices: &mut Vec<Notice>) {
        self.shape = shape;
        notices.extend(self.touches.drain(..).map(Notice::Left));
    }

    /// Goes out of all triggers, as somebody does who leaves the world.
    pub fn leave_triggers(&mut self, notices: &mut Vec<Notice>) {
        notices.extend(self.triggers.drain(..).rev().map(|(body, _)| Notice::Exited(body)));
    }

    /// Goes on for some seconds with its [velocity](Self::velocity), pushes what is in the way, and takes its body along.
    pub fn step(&mut self, engine: &mut Engine, seconds: f32, manners: &mut impl Manners, notices: &mut Vec<Notice>) {
        self.follow(engine, seconds, Pushes::Now, manners, notices);
        self.settle(engine);
    }

    /// The same, but nothing else moves before it [settles](Self::settle). In a frame, the game lets everybody go first. So
    /// nobody sees what others have pushed or where they are by then, and the order of walkers does not count.
    pub fn go(&mut self, engine: &mut Engine, seconds: f32, manners: &mut impl Manners, notices: &mut Vec<Notice>) {
        self.follow(engine, seconds, Pushes::Later, manners, notices);
    }

    /// Stays where it is, and looks which triggers it is in. The game lets those do it who do not walk in a frame. People are
    /// not in each other's way then.
    pub fn stay(&mut self, engine: &mut Engine, seconds: f32, manners: &mut impl Manners, notices: &mut Vec<Notice>) {
        let (velocity, filter) = (self.velocity, self.filter);
        self.velocity = Vec3::ZERO;
        self.filter.is_linked |= filter.layer == Layers::CHARACTER;
        self.go(engine, seconds, manners, notices);
        (self.velocity, self.filter) = (velocity, filter);
    }

    /// Pushes what was in the way, and takes its body along.
    pub fn settle(&mut self, engine: &mut Engine) {
        self.push(engine);
        self.take_body_along(engine);
    }

    fn follow(
        &mut self,
        engine: &mut Engine,
        seconds: f32,
        pushes: Pushes,
        manners: &mut impl Manners,
        notices: &mut Vec<Notice>,
    ) {
        /// The square of a way that is nothing.
        const NOTHING: f32 = f32::EPSILON * f32::EPSILON;
        /// A way that differs by less along each axis is the same.
        const SAME_WAY: f32 = 1e-3;

        let mut left = seconds;
        let mut velocity = Vec3::ZERO;
        let mut seen: Vec<Seen> = Vec::new();
        // How far it went last, or wants to go. That is where it looks.
        let mut last_way = self.velocity * seconds;
        self.drop_gone(engine, notices);
        let mut looks = 0;
        while left > f32::EPSILON && looks < self.gait.looks {
            looks += 1;
            let around = self.look_around(engine);
            let (ahead, triggers) = self.look_ahead(engine, last_way);
            self.update_touches(engine, around, &ahead, notices);
            see(&mut seen, &triggers, ahead.first().map_or(f32::MAX, |touch| touch.fraction));

            let mut surfaces = self.surfaces(engine, seconds - left);
            let speed = self.velocity.length();
            let wish = Wish {
                velocity: self.velocity,
                up: self.gait.up,
                top_speed: self.gait.top_speed,
                seconds: left,
                least_seconds: if speed == 0.0 { 0.0 } else { self.gait.gap * 0.5 / speed },
            };
            manners.arrange(engine, Question::Way, &self.touches, &wish, &mut surfaces);
            let glide = glide(&surfaces, &wish);
            velocity = glide.velocity;
            self.meet_others(engine, seconds, manners, notices);
            if pushes == Pushes::Now {
                self.push(engine);
            }

            let way = glide.way;
            let is_new_way = way.length_squared() > NOTHING && !last_way.abs_diff_eq(way, SAME_WAY);
            let met = is_new_way.then(|| self.look_where_it_goes(engine, way, &mut seen, notices)).flatten();
            let part = met.map_or(1.0, |met| {
                let length = way.length();
                let steepness = -met.normal.dot(way) / length;
                (met.fraction - self.gait.gap / steepness / length).clamp(0.0, 1.0)
            });
            self.position += way * part;
            left -= glide.seconds * part;
            last_way = way;
        }
        self.velocity = velocity;
        self.tell_triggers(&seen, notices);
    }

    /// Finds out what it stands on, seen along a direction, which mostly is down. It looks at what it touched in the last step.
    pub fn ground(&mut self, engine: &Engine, down: Vec3, manners: &mut impl Manners) -> Ground {
        const STEP: f32 = 1.0 / 60.0;
        /// The square of a speed that is nothing, and also how much two speeds can differ along each axis.
        const NOTHING: f32 = 1e-3;

        self.drop_gone(engine, &mut Vec::new());
        if self.touches.is_empty() {
            return Ground::default();
        }
        let mut surfaces = self.surfaces(engine, 0.0);
        let wish = Wish {
            velocity: down,
            up: self.gait.up,
            top_speed: self.gait.top_speed,
            seconds: STEP,
            least_seconds: STEP,
        };
        manners.arrange(engine, Question::Ground, &self.touches, &wish, &mut surfaces);
        // Whether something carries them does not depend on how it moves.
        let velocities: Vec<_> = surfaces.iter_mut().map(|surface| std::mem::take(&mut surface.velocity)).collect();
        let glide = glide(&surfaces, &wish);
        if glide.velocity.abs_diff_eq(down, NOTHING) {
            return Ground::default();
        }
        let under = surfaces.iter().zip(&velocities).zip(&glide.touched);
        let under: Vec<_> = under
            .filter(|((surface, _), is_touched)| **is_touched && down.dot(surface.normal) < -LEAST_RISE)
            .map(|(ground, _)| ground)
            .collect();
        if under.is_empty() {
            return Ground::default();
        }
        let is_steep = glide.velocity.length_squared() >= NOTHING && {
            let sine = down.dot(glide.velocity.normalize());
            1.0 - sine * sine < self.gait.steepest * self.gait.steepest
        };
        Ground {
            hold: if is_steep { Hold::Slides } else { Hold::Stands },
            normal: under.iter().map(|(surface, _)| surface.normal).sum::<Vec3>().normalize_or_zero(),
            velocity: under.iter().map(|(_, velocity)| **velocity).sum::<Vec3>() / under.len() as f32,
            ..Ground::default()
        }
    }

    /// Where its origin will be after some seconds if nothing changes, in meters. This is for drawing between two steps, and
    /// only looks at what it touches already.
    pub fn predicted(&self, engine: &Engine, seconds: f32) -> Vec3 {
        let wish = Wish {
            velocity: self.velocity,
            up: self.gait.up,
            top_speed: self.gait.top_speed,
            seconds,
            least_seconds: 0.0,
        };
        self.position + glide(&self.surfaces(engine, 0.0), &wish).way
    }

    /// The parts of its shape with their numbers and places, so that touches can say which it was. Without parts, or if one
    /// has another size there, it is a single one without a number.
    fn parts(&self) -> Vec<(Option<u32>, &Shape, Pose)> {
        let pose = Pose { position: self.position * METER, rotation: self.rotation };
        let Shape::Compound(parts) = &*self.shape else { return vec![(None, &*self.shape, pose)] };
        if parts.iter().any(|part| part.place.scale != 1.0) {
            return vec![(None, &*self.shape, pose)];
        }
        let mut placed = Vec::with_capacity(parts.len());
        for (number, Part { shape, place, .. }) in (0..).zip(parts) {
            let position = pose.position + pose.rotation * place.translation;
            let rotation = pose.rotation * Quat::from_mat3(&place.rotation);
            placed.push((Some(number), &**shape, Pose { position, rotation }));
        }
        placed
    }

    fn sought(&self) -> Sought {
        Sought { filter: self.filter, layers: None }
    }

    /// What it meets on a way, the first before the others, and the triggers among that.
    fn look_ahead(&self, engine: &mut Engine, way: Vec3) -> (Vec<Touch>, Vec<Touch>) {
        let (mut touches, mut hits) = (Found::default(), Vec::new());
        let length = way.length();
        for (own_part, shape, from) in self.parts() {
            hits.clear();
            let to = from.position + way * METER;
            engine.world.sweep_all(&Sweep { shape, from, to, sought: self.sought() }, &mut hits);
            self.take(engine, own_part, &hits, &mut touches);
        }
        let mut touches = touches.touches;
        for touch in &mut touches {
            touch.fraction = if length == 0.0 { 0.0 } else { touch.distance / length };
            touch.distance = -touch.normal.dot(way) * touch.fraction;
        }
        touches.sort_by(|one, other| one.fraction.total_cmp(&other.fraction));
        touches.into_iter().partition(|touch| !engine.triggers.contains(&touch.body))
    }

    /// What is so near that it touches it where it stands. Triggers are not among that.
    fn look_around(&mut self, engine: &mut Engine) -> Vec<Touch> {
        self.fronts.clear();
        let (mut found, mut hits) = (Found::default(), Vec::new());
        let distance = (self.gait.gap + self.gait.reach) * METER;
        for (own_part, shape, pose) in self.parts() {
            hits.clear();
            engine.world.closest(&Near { shape, pose, distance, sought: self.sought() }, &mut hits);
            self.take(engine, own_part, &hits, &mut found);
        }
        let Found { mut touches, triangles } = found;
        let fronts = touches.iter().zip(triangles).filter(|(_, is_triangle)| *is_triangle);
        self.fronts.extend(fronts.map(|(touch, _)| [touch.point, touch.normal]));
        touches.retain(|touch| !engine.triggers.contains(&touch.body));
        touches
    }

    /// Turns hits of one of its parts, of which the nearest come first, into touches. Of two triangles that are one piece, only
    /// the nearer one counts, as the other one is only met at the line between them.
    fn take(&self, engine: &mut Engine, own_part: Option<u32>, hits: &[Hit], found: &mut Found) {
        let first = found.touches.len();
        for hit in hits.iter().filter(|hit| Some(hit.body) != self.body) {
            let Some((shape, _)) = engine.world.shape(hit.body) else { continue };
            let piece = engine.contacts.piece_of(shape, hit);
            if first < found.touches.len()
                && found.touches[first..].iter().any(|touch| (touch.body, touch.piece) == (hit.body, piece))
            {
                continue;
            }
            let is_triangle = hit.triangle.is_some();
            if self.gait.is_one_sided && is_triangle && engine.world.is_back(hit) {
                continue;
            }
            found.triangles.push(is_triangle);
            found.touches.push(Touch {
                body: hit.body,
                point: hit.point / METER,
                normal: hit.normal,
                distance: hit.distance / METER,
                fraction: 0.0,
                piece,
                own_part,
                surface: hit.surface,
            });
            if self.gait.is_one_sided && is_triangle {
                found.hide(&self.fronts);
            }
        }
    }

    /// Looks at a way that it did not look at before, and returns the first thing there that it does not touch yet.
    fn look_where_it_goes(
        &mut self,
        engine: &mut Engine,
        way: Vec3,
        seen: &mut Vec<Seen>,
        notices: &mut Vec<Notice>,
    ) -> Option<Touch> {
        let (ahead, triggers) = self.look_ahead(engine, way);
        let met = ahead.into_iter().find(|touch| self.find(engine, touch, &self.touches, likeness::SAME).is_none())?;
        notices.push(Notice::Touched(met));
        self.touches.push(met);
        see(seen, &triggers, met.fraction);
        Some(met)
    }

    /// Forgets what is not in the world any more.
    fn drop_gone(&mut self, engine: &Engine, notices: &mut Vec<Notice>) {
        self.touches.retain(|touch| {
            let is_there = engine.present(touch.body).is_some();
            if !is_there {
                notices.push(Notice::Left(*touch));
            }
            is_there
        });
    }

    /// How much two touches differ.
    fn difference(&self, engine: &Engine, one: &Touch, other: &Touch) -> f32 {
        const OF_SPEED: f32 = 0.1;
        const OF_ANGLE: f32 = 10.0;

        if one.body != other.body {
            return likeness::OTHER_BODY;
        }
        let angle = (1.0 - one.normal.dot(other.normal)) * (self.gait.angle_weight * self.gait.angle_weight);
        let distance = one.distance - other.distance;
        let [one, other] = [one, other].map(|touch| engine.velocity_at(touch.body, touch.point));
        one.distance_squared(other) * OF_SPEED + angle * OF_ANGLE + distance * distance
    }

    /// The touch among `others` that is most like one, if any is more alike than `limit`.
    fn find(&self, engine: &Engine, touch: &Touch, others: &[Touch], limit: f32) -> Option<usize> {
        let mut best = None;
        let mut least = limit;
        for (place, other) in others.iter().enumerate() {
            let difference = self.difference(engine, touch, other);
            if difference < least {
                (best, least) = (Some(place), difference);
            }
        }
        best
    }

    /// Takes over what was found: `around` it, and `ahead` of it.
    fn update_touches(&mut self, engine: &Engine, mut around: Vec<Touch>, ahead: &[Touch], notices: &mut Vec<Notice>) {
        for place in (0..self.touches.len()).rev() {
            if let Some(found) = self.find(engine, &self.touches[place], &around, likeness::KNOWN) {
                let new = around.swap_remove(found);
                self.replace(place, new, notices);
            } else {
                notices.push(Notice::Left(self.touches.swap_remove(place)));
            }
        }
        for touch in around {
            match self.find(engine, &touch, &self.touches, likeness::SAME) {
                // Of two floors that are close together, the upper one carries them. In the original, it depends on the order
                // in which its trees find them.
                Some(known)
                    if self.touches[known].own_part == touch.own_part
                        && self.touches[known].distance <= touch.distance => {}
                Some(known) => self.replace(known, touch, notices),
                None => self.add(touch, notices),
            }
        }
        for touch in ahead {
            if self.find(engine, touch, &self.touches, likeness::SAME).is_none() {
                self.add(*touch, notices);
            }
        }
        // Of two that became alike, the first one stays.
        for place in (1..self.touches.len()).rev() {
            let (others, touch) = (&self.touches[..place], &self.touches[place]);
            if others.iter().any(|other| self.difference(engine, touch, other) < likeness::SAME) {
                notices.push(Notice::Left(self.touches.swap_remove(place)));
            }
        }
    }

    fn add(&mut self, touch: Touch, notices: &mut Vec<Notice>) {
        notices.push(Notice::Touched(touch));
        self.touches.push(touch);
    }

    fn replace(&mut self, place: usize, new: Touch, notices: &mut Vec<Notice>) {
        let known = &mut self.touches[place];
        if (known.body, known.piece) != (new.body, new.piece) {
            notices.extend([Notice::Left(*known), Notice::Touched(new)]);
        }
        *known = new;
    }

    /// What is in the way: a surface for each touch, and then the walls in front of those that are too steep.
    ///
    /// `gone` is how many seconds of the step are over. What moves has come nearer since then.
    fn surfaces(&self, engine: &Engine, gone: f32) -> Vec<Surface> {
        /// A surface that rises less is no slope.
        const LEAST_RISE: f32 = 0.01;

        let mut surfaces: Vec<_> = self.touches.iter().map(|touch| self.surface(engine, touch, gone)).collect();
        for place in 0..surfaces.len() {
            let slope = surfaces[place];
            let rise = slope.normal.dot(self.gait.up);
            if rise > LEAST_RISE && rise < self.gait.steepest {
                surfaces.push(slope.turned_to(slope.normal - self.gait.up * rise));
            }
        }
        surfaces
    }

    fn surface(&self, engine: &Engine, touch: &Touch, gone: f32) -> Surface {
        let firmness = engine.firmness(touch.body);
        let velocity = match engine.motion(touch.body) {
            None => Vec3::ZERO,
            Some(motion) if firmness == Firmness::Moved => motion.velocity_at(touch.point),
            // What the solver moves may have been pushed by somebody in this step already.
            // As in the original, its turning is taken around the axes of the world, although it is around its own.
            Some(motion) => motion.last_spin.cross(touch.point - motion.center) + motion.last_velocity,
        };
        let room = touch.distance - self.gait.gap - touch.normal.dot(velocity) * gone;
        let surface = Surface { normal: touch.normal, room, velocity, friction: self.gait.friction, firmness };
        if room >= -f32::EPSILON {
            return surface;
        }
        // What is too near pushes them away.
        Surface { room: 0.0, velocity: velocity - touch.normal * (self.gait.way_out * room), ..surface }
    }

    /// Finds out how hard it pushes what it touches, and tells whom it met.
    fn meet_others(&mut self, engine: &Engine, seconds: f32, manners: &mut impl Manners, notices: &mut Vec<Notice>) {
        for &Touch { body, point, normal, distance, .. } in &self.touches {
            if manners.is_walker(engine, body) {
                notices.push(Notice::Met(Met { body, point, normal, distance }));
                continue;
            }
            if engine.firmness(body) != Firmness::Loose {
                continue;
            }
            let Some(impulse) = self.push_of(engine, body, point, normal, seconds) else { continue };
            let mut shove = Shove { body, point, impulse };
            manners.shove(engine, &mut shove);
            self.shoves.push(shove);
        }
    }

    fn push(&mut self, engine: &mut Engine) {
        for Shove { body, point, impulse } in self.shoves.drain(..) {
            engine.change(body, Change::Push { impulse: impulse * METER, at: Some(point * METER) });
        }
    }

    /// How hard it pushes something loose that it touches.
    fn push_of(&self, engine: &Engine, body: BodyKey, point: Vec3, normal: Vec3, seconds: f32) -> Option<Vec3> {
        /// How much of the speed between both is made up for in a step.
        const PART: f32 = 0.9;
        const PART_OF_SKEW: f32 = 0.4;

        let (body, motion) = engine.present(body)?;
        let motion = motion?;
        let apart = (motion.velocity_at(point) - self.velocity).dot(normal);
        // The original means to push harder what is deep in them. But instead of the depth, it takes how far the center of
        // mass is from the origin of the body, seen along the normal.
        let skew = normal.dot(motion.center - body.place.position).min(0.0);
        let change = skew / seconds * PART_OF_SKEW - apart * PART;
        let push = if change < 0.0 {
            let arm = motion.axes.conjugate() * (point - motion.center).cross(normal);
            let give = (arm * arm * motion.inverse_inertia).element_sum() + motion.inverse_mass;
            (change / give).max(-self.gait.strength * seconds)
        } else {
            0.0
        };
        // Its weight rests on what is below.
        let fall = (engine.gravity * seconds).dot(normal) - apart.min(0.0);
        let weight = if fall < -f32::EPSILON { fall * self.gait.mass } else { 0.0 };
        Some(normal * (push + weight))
    }

    fn take_body_along(&self, engine: &mut Engine) {
        if let Some(body) = self.body {
            let pose = Pose { position: self.position * METER, rotation: self.rotation };
            engine.put_quietly(body, pose, Waking::All);
        }
    }

    /// Tells which triggers it came into and went out of.
    fn tell_triggers(&mut self, seen: &[Seen], notices: &mut Vec<Notice>) {
        let mut stays = vec![false; self.triggers.len()];
        for &Seen { trigger, is_last } in seen {
            let body = trigger.0;
            match self.triggers.iter().position(|known| *known == trigger) {
                None => {
                    notices.push(Notice::Entered(body));
                    if is_last {
                        self.triggers.push(trigger);
                        stays.push(true);
                    } else {
                        // It went through it in this step.
                        notices.push(Notice::Exited(body));
                    }
                }
                Some(place) if is_last => stays[place] = true,
                Some(place) => {
                    self.triggers.remove(place);
                    stays.remove(place);
                    notices.push(Notice::Exited(body));
                }
            }
        }
        for place in (0..self.triggers.len()).rev() {
            if !stays[place] {
                notices.push(Notice::Exited(self.triggers.remove(place).0));
            }
        }
    }
}

/// A piece of a trigger that was met in a step.
#[derive(Clone, Copy, Debug)]
struct Seen {
    trigger: BodyPiece,
    /// Whether it was also met when it looked around the last time.
    is_last: bool,
}

/// Remembers the triggers that are met before something stops it.
fn see(seen: &mut Vec<Seen>, triggers: &[Touch], until: f32) {
    seen.iter_mut().for_each(|seen| seen.is_last = false);
    for touch in triggers.iter().filter(|touch| touch.fraction <= until) {
        let trigger = (touch.body, touch.piece);
        match seen.iter_mut().find(|seen| seen.trigger == trigger) {
            Some(known) => known.is_last = true,
            None => seen.push(Seen { trigger, is_last: true }),
        }
    }
}
