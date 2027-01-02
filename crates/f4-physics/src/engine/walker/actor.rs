//! Somebody who walks in a world: what they want, how they get on, and what moves them.
//!
//! An [`Actor`] has a [`Course`] for what they do and one of the two walkers for where that leads. [`frame`](super::frame)
//! calls all of them in an order that does not let count who comes first.

use std::{
    collections::{BTreeMap, BTreeSet},
    f32::consts::TAU,
    sync::Arc,
};

use f4_core::maths::Transform;
use glam::{Mat3, Quat, Vec3, Vec3Swizzles};

use super::{
    BodyWalker, Extra, Firmness, Footfall, Gait, Ground, Hold, Met, Notice, ShapeWalker, Shove, Touch,
    course::{self, Below, Course, Progress, Scene},
    footing::{Encounter, Footing, Others, Steps},
    lean::{Feeler, Haste, Lean, Stand},
    stairs::Stride,
};
use crate::{
    BodyKey, Change, METER, Physics, Pose, SystemKey, Velocity,
    body::{Body, Filter, Motion, System},
    character::{Character, CharacterState, Following, Kind, Legs, Stance, Steering, Support, Temper},
    engine::{Engine, Waking},
    query::{Ray, Sought},
    shape::{Material, Shape},
};

/// Somebody who walks.
#[derive(Clone, Debug)]
pub struct Actor {
    character: Character,
    steering: Steering,
    course: Course,
    mover: Mover,
    system: SystemKey,
    body: BodyKey,
    filter: Filter,
    heading: f32,
    lean: Lean,
    /// How long they go on leaning after they stood still, in seconds.
    lean_seconds: f32,
    /// Where an animal looks for ground in this step.
    feelers: [Feeler; 4],
    /// What turns them on top of their own wish.
    turn: Option<Turn>,
    /// How long they get over higher steps, in seconds.
    higher_steps: f32,
    /// How they moved when the step began.
    last_velocity: Vec3,
    /// Whether they want to go anywhere, or are pushed.
    is_moving: bool,
    /// The loose things that they pushed.
    pushed: Pushed,
    support: Option<Support>,
}

/// What moves somebody.
#[derive(Clone, Debug)]
enum Mover {
    Shape {
        walker: Box<ShapeWalker>,
        /// Whether they can tell a step from a wall, and whether something touches the top of their leg. Both are known from the
        /// last look.
        sees_steps: bool,
        touches_leg: bool,
    },
    Body {
        walker: BodyWalker,
        /// Where others walked into them since the last step.
        bumps: Vec<Footfall>,
    },
}

/// Something that turns somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Turn {
    /// How fast, in radians a second. It gets less in each frame.
    speed: f32,
    seconds: f32,
}

/// The loose things that somebody pushed, each with the seconds until it is forgotten. Without seconds, it was pushed in
/// this frame.
#[derive(Clone, Debug, Default, PartialEq)]
struct Pushed(BTreeMap<BodyKey, Option<f32>>);

impl Pushed {
    /// How long something that was pushed is known, in seconds.
    const KNOWN: f32 = 3.0;

    fn wear_off(&mut self, seconds: f32) {
        self.0.retain(|_, left| {
            let now = left.map_or(Self::KNOWN, |left| left - seconds);
            *left = Some(now);
            now > 0.0
        });
    }
}

/// How everybody is who walks, by their bodies.
pub(super) type Tempers = BTreeMap<BodyKey, Temper>;

/// What somebody knows of the world while they walk.
struct Surroundings<'a> {
    tempers: &'a Tempers,
    stairs: &'a BTreeSet<u32>,
    stride: Stride,
    hands: Hands<'a>,
}

/// How somebody pushes things.
struct Hands<'a> {
    pushed: &'a mut Pushed,
    /// What they stand on. Nobody pushes that.
    support: Option<BodyKey>,
    /// The direction that they go, if they want to.
    way: Option<Vec3>,
    /// What is higher than this is pushed along their way, in meters. Animals have none.
    shoulders: Option<f32>,
    heaviest: f32,
}

impl Others for Surroundings<'_> {
    fn temper(&self, body: BodyKey) -> Option<Temper> {
        self.tempers.get(&body).copied()
    }

    fn is_step(&mut self, engine: &Engine, touch: &Touch) -> bool {
        self.stride.can_climb(engine, touch, |surface| self.stairs.contains(&surface))
    }

    fn shove(&mut self, engine: &Engine, shove: &mut Shove) {
        self.hands.shove(engine, shove);
    }
}

impl Hands<'_> {
    /// Changes how hard something is pushed: not at all if it is heavy, and only once in a frame.
    fn shove(&mut self, engine: &Engine, shove: &mut Shove) {
        const PROJECTILE: u8 = 6;
        const PROP: u8 = 10;
        const TRAP: u8 = 14;
        const SOFTLY: f32 = 0.1;

        let mass = engine.mass_of(shove.body);
        if mass <= 0.0 || mass >= self.heaviest || Some(shove.body) == self.support {
            shove.impulse = Vec3::ZERO;
            return;
        }
        if let (Some(way), Some(shoulders)) = (self.way, self.shoulders)
            && shove.point.z > shoulders
        {
            shove.impulse = way * shove.impulse.length();
        }
        shove.impulse *= match engine.layer(shove.body) {
            Some(PROJECTILE) => 0.0,
            Some(PROP) if mass > self.heaviest * 0.5 => SOFTLY,
            Some(TRAP) => SOFTLY,
            _ => 1.0,
        };
        if self.pushed.0.insert(shove.body, None) == Some(None) {
            shove.impulse = Vec3::ZERO;
        }
    }
}

/// What a step of one of them has to tell all others.
#[derive(Debug, Default)]
pub(super) struct Report {
    /// Whom and what they met.
    pub encounters: Vec<Encounter>,
    /// What came into their way and out of it, if they are a shape.
    pub notices: Vec<Notice>,
    /// From which stance to which one they changed.
    pub changes: Vec<[Stance; 2]>,
}

impl Actor {
    /// Puts somebody into a world. Their feet are at the pose.
    pub(super) fn new(engine: &mut Engine, character: &Character, pose: Pose) -> Option<Self> {
        /// How heavy everybody with a real body is for what they touch, in kilograms.
        const MASS: f32 = 75.0;

        let heading = heading_of(pose.rotation);
        let rotation = if turns(character) { rotation_of(heading, Lean::default()) } else { Quat::IDENTITY };
        let figure = &character.figure;
        let place = Pose { position: pose.position + rotation * figure.center, rotation };
        let shape = Arc::clone(&figure.shape);
        let system = match character.kind {
            Kind::Shape => {
                let body = Body {
                    shape,
                    materials: vec![Material::default()],
                    pose: place,
                    motion: Motion::Keyframed,
                    mass: Default::default(),
                    shape_mass: None,
                    damping: Default::default(),
                    top_speed: Default::default(),
                    filter: character.filter,
                    is_trigger: false,
                    reports_hits: false,
                    starts_held: false,
                };
                let system = engine.add(&System { bodies: vec![body], joints: Vec::new() }, &Default::default());
                // They push things and notice triggers by themselves.
                engine.bodies(system).to_vec().into_iter().for_each(|body| engine.make_ghost(body));
                system
            }
            Kind::Body => engine.add_walker(shape, Material::default(), character.filter, MASS, place),
        };
        let body = *engine.bodies(system).first()?;
        let filter = engine.world.filter(body).unwrap_or(character.filter);
        let mover = match character.kind {
            Kind::Shape => {
                let mut walker =
                    ShapeWalker::new(Arc::clone(&figure.shape), filter, Gait { is_one_sided: true, ..Gait::default() });
                (walker.position, walker.rotation) = (place.position / METER, rotation);
                walker.body = Some(body);
                Mover::Shape { walker: Box::new(walker), sees_steps: true, touches_leg: false }
            }
            Kind::Body => Mover::Body { walker: BodyWalker::new(body), bumps: Vec::new() },
        };
        let gap = match &mover {
            Mover::Shape { walker, .. } => walker.gait.gap,
            Mover::Body { .. } => 0.0,
        };
        let mut course = Course::new(character.skills, character.temper.steepest);
        (course.gap, course.height) = (gap, figure.height / METER);
        course.feet = pose.position / METER;
        Some(Self {
            character: character.clone(),
            steering: Steering { heading, ..Steering::default() },
            course,
            mover,
            system,
            body,
            filter,
            heading,
            lean: Lean::default(),
            lean_seconds: 0.0,
            feelers: Default::default(),
            turn: None,
            higher_steps: 0.0,
            last_velocity: Vec3::ZERO,
            is_moving: false,
            pushed: Pushed::default(),
            support: None,
        })
    }

    /// Their body in the world, with which others collide.
    pub fn body(&self) -> BodyKey {
        self.body
    }

    /// The bodies that were added for them.
    pub(super) fn system(&self) -> SystemKey {
        self.system
    }

    /// What they are like.
    pub fn character(&self) -> &Character {
        &self.character
    }

    /// What they do.
    pub fn course(&self) -> &Course {
        &self.course
    }

    /// Changes what they do at once, as if they had come to that by themselves. Tests and saves need this.
    pub fn course_mut(&mut self) -> &mut Course {
        &mut self.course
    }

    /// What moves them, if they are a shape. Tests put it where the game has it.
    pub fn walker_mut(&mut self) -> Option<&mut ShapeWalker> {
        match &mut self.mover {
            Mover::Shape { walker, .. } => Some(walker),
            Mover::Body { .. } => None,
        }
    }

    /// What their shape touches, or is about to. A real body has [contacts](Engine::contacts) instead.
    pub fn touches(&self) -> &[Touch] {
        match &self.mover {
            Mover::Shape { walker, .. } => walker.touches(),
            Mover::Body { .. } => &[],
        }
    }

    /// What a real body touched in the last step. A shape has [touches](Self::touches) instead.
    pub fn footfalls(&self) -> &[Footfall] {
        match &self.mover {
            Mover::Shape { .. } => &[],
            Mover::Body { walker, .. } => &walker.footfalls,
        }
    }

    /// What they collide with.
    pub(super) fn filter(&self) -> Filter {
        self.filter
    }

    /// Where their shape is, in units of the game.
    pub(super) fn place_of(&self, engine: &Engine) -> Pose {
        let (position, rotation) = self.place(engine);
        Pose { position: position * METER, rotation }
    }

    /// How they treat others.
    pub(super) fn temper(&self) -> Temper {
        self.character.temper
    }

    /// Says how they want to move from now on.
    pub(super) fn steer(&mut self, steering: &Steering) {
        self.steering = *steering;
    }

    /// Where they are and how they move.
    pub(super) fn state(&self) -> CharacterState {
        CharacterState {
            pose: Pose { position: self.course.feet * METER, rotation: rotation_of(self.heading, self.lean) },
            velocity: self.course.moved * METER,
            stance: self.course.stance,
            support: self.support,
            fall: self.course.fallen() * METER,
            can_jump: self.course.footing.can_jump,
            lean: [self.lean.pitch, self.lean.roll],
        }
    }

    /// Where the origin of their shape is, seen from their feet, in meters.
    fn center(&self) -> Vec3 {
        self.character.figure.center / METER
    }

    /// Where their shape is, in meters.
    fn place(&self, engine: &Engine) -> (Vec3, Quat) {
        match &self.mover {
            Mover::Shape { walker, .. } => (walker.position, walker.rotation),
            Mover::Body { walker, .. } => engine.details(walker.body).map_or((Vec3::ZERO, Quat::IDENTITY), |body| {
                (body.place.position, Quat::from_mat3(&body.place.rotation))
            }),
        }
    }

    fn find_feet(&mut self, engine: &Engine) {
        let (position, rotation) = self.place(engine);
        self.course.feet = position - rotation * self.center();
    }

    /// Whether they are where they want to be without looking what is in the way.
    fn is_put(&self) -> bool {
        self.steering.is_free || self.course.stance == Stance::Fly
    }

    /// Puts them somewhere else at once. They touch nothing there yet, and stand still.
    pub(super) fn put(&mut self, engine: &mut Engine, pose: Pose) {
        self.heading = heading_of(pose.rotation);
        let rotation = if turns(&self.character) { rotation_of(self.heading, self.lean) } else { self.place(engine).1 };
        self.course.feet = pose.position / METER;
        let position = self.course.feet + rotation * self.center();
        let place = Pose { position: position * METER, rotation };
        match &mut self.mover {
            Mover::Shape { walker, .. } => {
                (walker.position, walker.rotation, walker.velocity) = (position, rotation, Vec3::ZERO);
                walker.forget();
                engine.put_quietly(self.body, place, Waking::All);
            }
            Mover::Body { walker, .. } => {
                walker.footfalls.clear();
                engine.change(self.body, Change::Pose(place));
                engine.change(self.body, Change::Velocity(Velocity::default()));
            }
        }
        (self.course.velocity, self.course.moved) = (Vec3::ZERO, Vec3::ZERO);
    }

    /// Takes over what they want for a step, before anybody moves.
    pub(super) fn begin(&mut self, engine: &mut Engine, seconds: f32) {
        /// Who wants to go less far along each axis stands still, in units of the game.
        const NO_WAY: f32 = 0.05;
        /// Pushes and turns that are less do not count.
        const NOTHING: f32 = 0.001;
        /// How long somebody leans on after they stood still, in seconds.
        const LEANS_ON: f32 = 5.0;

        let steering = self.steering;
        self.take_orders();
        (self.course.has_landed, self.course.footing.is_above_slope) = (false, false);
        let rests = (steering.velocity * seconds).abs().max_element() <= NO_WAY || self.character.is_rooted;
        if !rests {
            self.turn = None;
        }
        let is_pushed = self.course.push.is_some_and(|push| push.velocity.abs().max_element() > NOTHING);
        self.is_moving = !rests || is_pushed;
        if self.is_put() {
            // Nothing else lets them stop flying, as nothing of what follows is asked any more.
            if self.course.stance == Stance::Fly {
                self.course.stance = self.course.wanted.take().unwrap_or(Stance::Fly);
            }
            self.heading = self.turned(steering.heading, seconds);
            let position = self.course.feet * METER + steering.velocity * seconds;
            self.put(engine, Pose { position, rotation: rotation_of(self.heading, self.lean) });
            return;
        }
        self.heading = self.turned(steering.heading, seconds);
        self.pushed.wear_off(seconds);
        self.higher_steps = (self.higher_steps - seconds).max(0.0);
        self.lean_seconds = (self.lean_seconds - seconds).max(0.0);

        let turn = Quat::from_rotation_z(-self.heading);
        self.course.wish = if rests { Vec3::ZERO } else { self.wish(turn, &steering) };
        let facing = turn * Vec3::Y;
        let has_turned = !facing.abs_diff_eq(self.course.facing, NOTHING);
        if self.is_moving || has_turned || self.course.stance == Stance::Swim {
            self.lean_seconds = LEANS_ON;
        }
        self.course.facing = facing;
        if turns(&self.character) {
            self.turn_shape(engine, rotation_of(self.heading, self.lean), seconds);
        }
    }

    /// Takes over what counts once, and what is around them.
    fn take_orders(&mut self) {
        let Steering { stance, push, jump, water, follows, .. } = self.steering;
        if let Some(stance) = stance {
            self.course.wanted = Some(stance);
        }
        if let Some(height) = jump {
            self.course.wanted = Some(Stance::Jump);
            self.course.jump_height = height / METER;
        }
        if let Some(push) = push {
            self.course.nudge(push.way / METER, push.seconds);
        }
        (self.steering.stance, self.steering.push, self.steering.jump) = (None, None, None);
        self.course.follows = follows;
        self.course.water = water.map_or_else(course::Water::default, |water| course::Water {
            height: water.height / METER,
            float_height: water.float_height,
            covers_shoulders: water.covers_shoulders,
        });
    }

    /// How they want to move, seen from themselves, in meters a second.
    fn wish(&self, turn: Quat, steering: &Steering) -> Vec3 {
        let stance = self.course.stance;
        let wish = turn.conjugate() * steering.velocity / METER;
        let goes_up = matches!(stance, Stance::Swim | Stance::Hover) || steering.follows == Following::Bones;
        let wish = if goes_up { wish } else { wish.with_z(0.0) };
        if matches!(stance, Stance::Fly | Stance::Swim | Stance::Hover) {
            Quat::from_rotation_x(-steering.pitch) * wish
        } else {
            wish
        }
    }

    /// The heading that they get, with what turns them on top of it.
    fn turned(&mut self, heading: f32, seconds: f32) -> f32 {
        /// How much slower it gets in each frame, in radians a second. As in the original, this also makes turns to the left
        /// faster.
        const SLOWER: f32 = 0.05;

        let Some(turn) = &mut self.turn else { return heading };
        let heading = heading + turn.speed * seconds.min(turn.seconds);
        turn.seconds -= seconds;
        turn.speed -= SLOWER;
        if turn.seconds <= 0.0 {
            self.turn = None;
        }
        heading
    }

    fn turn_shape(&mut self, engine: &mut Engine, rotation: Quat, seconds: f32) {
        /// Smaller angles do not turn a real body, in radians.
        const LEAST: f32 = 0.001;

        match &mut self.mover {
            Mover::Shape { walker, .. } => walker.rotation = rotation,
            Mover::Body { walker, .. } => {
                let Some(motion) = engine.motion(walker.body) else { return };
                let linear = motion.velocity * METER;
                let Some(place) = engine.details(walker.body).map(|body| body.place) else { return };
                let (axis, angle) = (rotation * Quat::from_mat3(&place.rotation).conjugate()).to_axis_angle();
                let angle = if angle > TAU * 0.5 { angle - TAU } else { angle };
                let angular = if angle.abs() > LEAST { axis * (angle / seconds) } else { Vec3::ZERO };
                engine.change(walker.body, Change::Velocity(Velocity { linear, angular }));
            }
        }
    }

    fn stride(&self, engine: &Engine) -> Stride {
        /// `fStepHeightModifier`: how much higher steps can be for who hangs on an edge, in meters.
        const HIGHER: f32 = 0.5;

        let figure = &self.character.figure;
        let (position, rotation) = self.place(engine);
        let height = figure.step_height / METER;
        let ends = match figure.legs {
            Legs::Two => None,
            Legs::Four { ends: [front, back, ..] } => Some([front, back].map(|end| position + rotation * end / METER)),
        };
        Stride {
            stance: self.course.stance,
            feet: position - rotation * self.center(),
            radius: figure.radius / METER,
            height,
            bonus: if self.higher_steps > 0.0 { HIGHER } else { 0.0 },
            depth: Stride::depth_for(height, self.character.temper.steepest),
            ends,
        }
    }

    /// Lets an animal remember where it stands while the step begins.
    fn feel(&mut self, engine: &Engine) {
        let figure = &self.character.figure;
        if let Legs::Four { ends } = figure.legs {
            let (translation, rotation) = self.place(engine);
            let place = Transform { rotation: Mat3::from_quat(rotation), translation, scale: 1.0 };
            self.feelers = Feeler::of(&place, ends.map(|end| end / METER), figure.step_height / METER);
        }
    }

    /// Lets them see, and lends them their hands.
    fn surroundings<'a>(
        stride: Stride,
        character: &Character,
        course: &Course,
        hands: (&'a mut Pushed, Option<BodyKey>, bool),
        (tempers, stairs): (&'a Tempers, &'a BTreeSet<u32>),
    ) -> Surroundings<'a> {
        /// What is higher than this part of them is at their shoulders.
        const SHOULDERS: f32 = 0.9;

        let (pushed, support, is_moving) = hands;
        let shoulders = stride.feet.z + character.figure.length / METER * SHOULDERS;
        let hands = Hands {
            pushed,
            support,
            way: is_moving.then(|| course.velocity.normalize_or_zero()),
            shoulders: (character.figure.legs == Legs::Two).then_some(shoulders),
            heaviest: character.temper.heaviest,
        };
        Surroundings { tempers, stairs, stride, hands }
    }

    /// Finds out whether something carries them, now that it is known what they touch.
    fn stand(&mut self, ground: Ground, normal: Vec3, is_stopped: bool, touches_ground: bool) {
        /// Who leaves a slope goes away from it by more than this part of their speed.
        const LEAVES: f32 = 0.05;

        let mut is_carried = ground.hold == Hold::Stands && !is_stopped;
        let feels_slopes = touches_ground || self.is_solid();
        let course = &mut self.course;
        (course.ground, course.normal, course.footing.touches_ground) = (ground, normal, touches_ground);
        if course.is_rising {
            let velocity = course.velocity;
            let slides_down =
                normal.z >= self.character.temper.steepest && velocity.normalize_or_zero().dot(normal) <= LEAVES;
            let is_near = is_carried || touches_ground;
            course.is_rising = is_near && velocity.z > 0.0 && !(is_carried && feels_slopes && slides_down);
            is_carried = false;
        }
        course.footing.is_supported = is_carried;
        if !is_carried {
            self.support = None;
        }
    }

    /// Lets them do what their stance says.
    fn decide(&mut self, engine: &Engine, seconds: f32) -> Progress {
        /// How long somebody can get over higher steps, in seconds.
        const HIGHER_STEPS: f32 = 4.0;

        self.find_feet(engine);
        let sought = Sought { filter: self.filter, layers: None };
        let look = |from: Vec3, to: Vec3| {
            let hit = engine.world.ray(&Ray { from: from * METER, to: to * METER, sought })?;
            let fraction = hit.distance / METER / from.distance(to);
            Some(Below { fraction, normal: hit.normal, is_moved: engine.firmness(hit.body) == Firmness::Moved })
        };
        let progress = self.course.advance(&Scene { seconds, gravity: engine.gravity, look: &look });
        if progress.needs_higher_steps {
            self.higher_steps = HIGHER_STEPS;
        }
        self.course.wear_off(seconds);
        self.course.wanted = None;
        progress
    }

    /// Lets a shape look at what it stands on and go on. It does not push anything yet.
    pub(super) fn go(
        &mut self,
        engine: &mut Engine,
        seconds: f32,
        known: (&Tempers, &BTreeSet<u32>),
        report: &mut Report,
    ) {
        if self.is_put() {
            return;
        }
        self.feel(engine);
        let stride = self.stride(engine);
        let temper = self.character.temper;
        let Mover::Shape { walker, sees_steps, touches_leg } = &mut self.mover else { return };
        self.last_velocity = self.course.velocity;
        (self.course.velocity, self.course.moved) = (walker.velocity, walker.velocity);
        let (climbs, drags) = (self.course.follows == Following::Bones, self.course.follows != Following::Nothing);
        let (slips, leg) = (self.is_moving, top_of_leg(&walker.shape, walker.position, walker.rotation));

        let hands = (&mut self.pushed, None, self.is_moving);
        let mut others = Self::surroundings(stride, &self.character, &self.course, hands, known);
        let mut footing = Footing::new(temper, self.last_velocity, &mut others);
        (footing.climbs_slopes, footing.drags_on_steps, footing.slips) = (climbs, drags, slips);
        (footing.sees_steps, footing.leg, footing.found.touches_leg) = (*sees_steps, leg, *touches_leg);
        let ground = walker.ground(engine, Vec3::NEG_Z, &mut footing);
        let mut found = footing.found;
        // Who stands at somebody meets them already, even if they do not go there any more.
        report.encounters.extend(footing.encounters.drain(..).filter(|met| matches!(met, Encounter::Person(_))));
        let ground = if walker.touches().is_empty() {
            // Nobody asked what it is like then, so it is as it was.
            found.normal = self.course.normal;
            Ground { hold: Hold::None, ..self.course.ground }
        } else {
            ground
        };
        let surface = found.ground.map_or(0, |touch| touch.surface);
        self.support = found.support.map(|touch| Support { body: touch.body, normal: found.normal, surface });
        self.course.footing.can_jump = found.is_firm && self.course.stance == Stance::Ground;
        self.stand(ground, found.normal, found.is_stopped, found.supports > 0);
        report.changes.extend(self.decide(engine, seconds).changes);

        let support = self.support.map(|support| support.body);
        let stride = Stride { stance: self.course.stance, ..stride };
        let Mover::Shape { walker, sees_steps, touches_leg } = &mut self.mover else { return };
        let hands = (&mut self.pushed, support, self.is_moving);
        let mut others = Self::surroundings(stride, &self.character, &self.course, hands, known);
        let mut footing = Footing::new(temper, self.last_velocity, &mut others);
        (footing.climbs_slopes, footing.drags_on_steps, footing.slips) = (climbs, drags, slips);
        (footing.leg, footing.found.touches_leg) = (leg, found.touches_leg);
        walker.velocity = self.course.velocity;
        walker.go(engine, seconds, &mut footing, &mut report.notices);
        (*sees_steps, *touches_leg) = (footing.sees_steps, footing.found.touches_leg);
        self.course.footing.can_jump |= footing.found.is_firm && self.course.stance == Stance::Ground;
        self.course.normal = footing.found.normal;
        report.encounters.append(&mut footing.encounters);
    }

    /// Lets a shape push what was in its way, and takes its body along.
    pub(super) fn settle(&mut self, engine: &mut Engine) {
        let is_put = self.is_put();
        if let Mover::Shape { walker, .. } = &mut self.mover
            && !is_put
        {
            walker.settle(engine);
            self.course.moved = walker.velocity;
            self.find_feet(engine);
        }
    }

    /// Remembers somebody else who walked into them, if they have a real body. `met` is seen from the other one.
    pub(super) fn bump(&mut self, met: &Met, by: BodyKey, piece: Footfall) {
        if let Mover::Body { bumps, .. } = &mut self.mover {
            let Met { point, normal, distance, .. } = *met;
            let point = point + normal * distance;
            bumps.push(Footfall { body: Some(by), point, normal: -normal, distance, ..piece });
        }
    }

    /// Whether they have a real body that the solver moves.
    pub(super) fn is_solid(&self) -> bool {
        matches!(self.mover, Mover::Body { .. })
    }

    /// Lets somebody with a real body look at what they touch, and gives the body the velocity that comes of it. This is
    /// between [`Engine::begin_step`] and [`Engine::solve`].
    pub(super) fn walk(
        &mut self,
        engine: &mut Engine,
        seconds: f32,
        extra: &mut Extra,
        known: (&Tempers, &BTreeSet<u32>),
        report: &mut Report,
    ) {
        if self.is_put() {
            return;
        }
        self.feel(engine);
        let stride = self.stride(engine);
        let temper = self.character.temper;
        let Mover::Body { walker, bumps } = &mut self.mover else { return };
        let Some(motion) = engine.motion(walker.body) else { return };
        let spin = engine.body(walker.body).map_or(Vec3::ZERO, |body| body.velocity.angular);
        self.last_velocity = self.course.velocity;
        (self.course.velocity, self.course.moved) = (motion.velocity, motion.velocity);

        let hands = (&mut self.pushed, None, self.is_moving);
        let mut others = Self::surroundings(stride, &self.character, &self.course, hands, known);
        let mut steps = Steps::new(temper, &mut others);
        bumps.drain(..).for_each(|bump| steps.bumped(bump));
        walker.look(engine, extra, |engine, footfall| steps.keep(engine, footfall));
        // What they go up is ground for them, but nobody can jump off a step while they go up.
        let real = walker.footfalls.len();
        steps.replace(engine, walker, extra);
        let ground = walker.ground(engine, seconds);
        let is_resting = engine.details(walker.body).is_some_and(super::super::body::Body::is_resting);
        let steepest = temper.steepest;
        let is_firm = walker.footfalls[..real].iter().any(|footfall| footfall.normal.z >= steepest);
        let (normal, support) = under(engine, walker, real);
        report.encounters.append(&mut steps.encounters);

        self.support = support;
        // In the air, and while nothing moves, they go on with the ground that they had. So who jumps from something that moves
        // goes on with it.
        let ground = if ground.hold == Hold::None || is_resting {
            Ground { hold: ground.hold, ..self.course.ground }
        } else {
            ground
        };
        self.stand(ground, normal.unwrap_or(ground.normal), false, false);
        self.course.footing.can_jump = is_firm && self.course.stance == Stance::Ground || is_resting;
        report.changes.extend(self.decide(engine, seconds).changes);
        let velocity = Velocity { linear: self.course.velocity * METER, angular: spin };
        engine.change(self.body, Change::Velocity(velocity));
    }

    /// Sees where they came to, and lets them lean with the ground there.
    pub(super) fn end(&mut self, engine: &Engine) {
        if self.is_put() {
            return;
        }
        self.find_feet(engine);
        if let Mover::Body { walker, .. } = &self.mover {
            self.course.moved = engine.motion(walker.body).map_or(Vec3::ZERO, |motion| motion.velocity);
        }
        let leaning = self.character.leaning;
        if self.lean_seconds <= 0.0 || !leaning.pitches && !leaning.rolls && self.lean == Lean::default() {
            return;
        }
        let haste = Haste { part: self.steering.lean.min(1.0), is_held: false };
        let (_, rotation) = self.place(engine);
        match self.character.figure.legs {
            Legs::Two => self.lean.with_ground(leaning, self.course.normal, Mat3::from_quat(rotation), haste),
            Legs::Four { .. } => {
                let stand = Stand {
                    up: rotation * Vec3::Z,
                    feelers: self.feelers,
                    gap: self.course.gap,
                    swims: self.course.stance == Stance::Swim,
                    filter: self.filter,
                    heaviest: self.character.temper.heaviest,
                };
                self.lean.with_ends(engine, leaning, &stand, self.is_moving, haste);
            }
        }
    }

    /// What somebody does to somebody else whom they walked into: how far, in meters, and how they turn.
    pub(super) fn pushes(&self, other: &Self, met: &Met) -> Option<Impact> {
        /// Which part of the speed between both it is.
        const PART: f32 = 0.25;

        if other.character.temper.priority > self.character.temper.priority || other.character.temper.is_immovable {
            return None;
        }
        let normal = met.normal.with_z(0.0).normalize_or_zero();
        let speed = (self.last_velocity - other.last_velocity).with_z(0.0).dot(normal);
        (speed < 0.0).then(|| Impact { way: normal * (speed * PART), turn: self.turns_other(other, met, normal) })
    }

    /// An animal turns others that it runs into beside their middle.
    fn turns_other(&self, other: &Self, met: &Met, normal: Vec3) -> Option<f32> {
        /// Nearer to the middle nobody turns, as a part of how far the front is from there.
        const MIDDLE: f32 = 0.05;
        const FASTEST: f32 = 2.0;

        if self.character.figure.legs == Legs::Two {
            return None;
        }
        // The origin of a shape is above its feet, and only its height differs.
        let to_contact = (met.point - other.course.feet - other.center()).with_z(0.0);
        // Havok's characters look backward.
        let backward = -other.course.facing;
        let along = to_contact.dot(backward);
        let lever = along / (other.character.figure.length / METER * 0.5) - MIDDLE;
        let head_on = -self.course.moved.with_z(0.0).normalize_or_zero().dot(normal);
        let strength = (lever * head_on).clamp(0.0, 1.0);
        if strength <= 0.0 {
            return None;
        }
        let is_left = to_contact.xy().perp_dot((backward * along).xy()) > 0.0;
        Some(if is_left { -strength } else { strength } * FASTEST)
    }

    /// Is pushed by somebody else. The strongest one counts.
    pub(super) fn take(&mut self, impact: &Impact) {
        /// How long it goes on, in seconds.
        const PUSH: f32 = 0.01;
        const TURN: f32 = 0.2;

        self.course.nudge(impact.way, PUSH);
        if let Some(speed) = impact.turn
            && speed.abs() > self.turn.map_or(0.0, |turn| turn.speed.abs())
        {
            self.turn = Some(Turn { speed, seconds: TURN });
        }
    }
}

/// What it does to somebody that another one walked into them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Impact {
    /// How far they are pushed, in meters.
    way: Vec3,
    /// How fast they turn, in radians a second.
    turn: Option<f32>,
}

/// Whether the shape of somebody is turned when they look elsewhere. Who stands upright is round enough without that.
fn turns(character: &Character) -> bool {
    let Character { figure, leaning, .. } = character;
    figure.legs != Legs::Two || figure.is_one_sided || leaning.pitches || leaning.rolls
}

fn rotation_of(heading: f32, lean: Lean) -> Quat {
    Quat::from_rotation_z(-heading) * Quat::from_rotation_x(-lean.pitch) * Quat::from_rotation_y(-lean.roll)
}

/// Where somebody looks, in radians from north to the east.
fn heading_of(rotation: Quat) -> f32 {
    let forward = rotation * Vec3::Y;
    forward.x.atan2(forward.y)
}

/// The top of a leg of an animal that stands high above the ground, in meters, and how near to it counts.
fn top_of_leg(shape: &Shape, position: Vec3, rotation: Quat) -> Option<(Vec3, f32)> {
    /// Which part of the radius of a leg is near.
    const NEAR: f32 = 0.333;

    let Shape::Compound(parts) = shape else { return None };
    let [_, leg, _] = parts.as_slice() else { return None };
    let Shape::Capsule { ends: [top, _], radius } = &*leg.shape else { return None };
    Some((position + rotation * *top / METER, radius / METER * NEAR))
}

/// The direction away from all that is under somebody with a real body, and what carries them. The first `real` footfalls are
/// contacts, and those after them are steps.
fn under(engine: &Engine, walker: &BodyWalker, real: usize) -> (Option<Vec3>, Option<Support>) {
    let (contacts, steps) = walker.footfalls.split_at(real);
    let under: Vec<_> = steps.iter().chain(contacts).filter(|footfall| footfall.normal.z >= 0.0).collect();
    let sum: Vec3 = under.iter().map(|footfall| footfall.normal).sum();
    let Some(last) = under.iter().rev().find_map(|footfall| footfall.body) else { return (None, None) };
    let normal = sum.normalize_or_zero();
    let surface = engine.world.materials(last).first().map_or(0, |material| material.surface);
    (Some(normal), Some(Support { body: last, normal, surface }))
}

#[cfg(test)]
mod tests;
