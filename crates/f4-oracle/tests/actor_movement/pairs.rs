//! The same people in the game and in our engine, who get the same wishes.

use std::ffi::c_void;

use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_physics::{
    Character, CharacterKey, Event, Filter, Layers, METER, Physics, Pose, Stance, Steering,
    character::{Extent, Form, Kind, Leaning, Skills, Temper},
    engine::{
        Waking,
        walker::{
            Ground,
            course::{Fall, Push},
        },
    },
};
use glam::{Quat, Vec3, Vec4};

use crate::{
    both::Both,
    original::bits,
    original_actor::{
        self, Actor, Orders, PushOrders, field, find_bound, from_self, nothing, objects_of, set_time, world_of, yes,
    },
    original_controller::{at, flag, stance},
    original_walker, theirs, worlds,
};

/// The group of the first one. Nobody collides with their own.
const GROUP: u16 = 9000;

/// What somebody is like.
#[derive(Clone, Copy, Debug)]
pub struct Traits {
    pub kind: Kind,
    pub extent: Extent,
    pub acrobatics: f32,
    pub priority: u32,
    pub is_immovable: bool,
    pub leaning: Leaning,
}

impl Traits {
    pub fn new(kind: Kind, extent: Extent) -> Self {
        let leaning = Leaning::default();
        Self { kind, extent, acrobatics: 0.5, priority: 3, is_immovable: false, leaning }
    }
}

/// What somebody wants in a step.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wish {
    pub heading: f32,
    /// In meters a second.
    pub way: Vec3,
    /// How high they want to jump, in units of the game.
    pub jump: Option<f32>,
}

/// The same person in both worlds.
pub struct Pair<'a> {
    pub ours: CharacterKey,
    pub theirs: Actor<'a>,
    /// How much room the game's person had in this step, in meters. It is negative if they were in something.
    pub room: f32,
}

/// Where somebody is and what they do, in meters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    pub feet: Vec3,
    pub velocity: Vec3,
    pub stance: Option<Stance>,
    pub is_supported: bool,
    pub is_rising: bool,
    /// Forward and to the right, in radians.
    pub lean: [f32; 2],
    /// The direction that they look in, along the map.
    pub facing: Vec3,
}

impl State {
    /// Whether both do the same, wherever they are.
    pub fn is_like(&self, other: &Self) -> bool {
        (self.stance, self.is_supported, self.is_rising) == (other.stance, other.is_supported, other.is_rising)
    }
}

impl Pair<'_> {
    pub fn states(&mut self, both: &Both) -> [State; 2] {
        let (state, course) = (both.ours.character(self.ours).unwrap(), both.ours.actor(self.ours).unwrap().course());
        let ours = State {
            feet: state.pose.position / METER,
            velocity: state.velocity / METER,
            stance: Some(state.stance),
            is_supported: course.footing.is_supported,
            is_rising: course.is_rising,
            lean: state.lean,
            facing: course.facing,
        };
        let theirs = State {
            feet: self.theirs.feet(),
            velocity: self.theirs.velocity(),
            stance: stance(self.theirs.get(at::STANCE)),
            is_supported: self.theirs.flags() & flag::SUPPORTED != 0,
            is_rising: self.theirs.flags() & flag::RISES != 0,
            lean: [field::PITCH, field::ROLL].map(|field| self.theirs.get(field)),
            // Havok's characters look backward.
            facing: -self.theirs.get::<Vec4>(at::FORWARD).truncate(),
        };
        [ours, theirs]
    }

    /// What pushes ours and the game's now.
    pub fn pushes(&self, both: &Both) -> [Vec3; 2] {
        let push = both.ours.actor(self.ours).unwrap().course().push;
        [push.map_or(Vec3::ZERO, |push| push.velocity), self.theirs.get::<Vec4>(at::PUSH).truncate()]
    }

    /// Takes ours to where the game has them, so that the next step begins from the same state.
    pub fn follow(&mut self, both: &mut Both) {
        let (feet, velocity) = (self.theirs.feet(), self.theirs.velocity());
        let get = |field: usize| self.theirs.get::<f32>(field);
        let fall = Fall { start: get(at::FALL_START) / METER, seconds: get(at::FALL_SECONDS) };
        let normal = self.theirs.get::<Vec4>(at::NORMAL).truncate();
        let push = self.theirs.get::<Vec4>(at::PUSH).truncate();
        let push = (push != Vec3::ZERO).then(|| Push { velocity: push, seconds: get(at::PUSH_SECONDS) });
        let out = self.theirs.get::<Vec4>(at::VELOCITY).truncate();
        let ground = Ground::from(self.theirs.get::<original_walker::Ground>(at::GROUND));
        let actor = both.ours.actor_mut(self.ours).unwrap();
        let center = actor.character().figure.center / METER;
        if let Some(walker) = actor.walker_mut() {
            (walker.position, walker.velocity) = (feet + walker.rotation * center, velocity);
        }
        let course = actor.course_mut();
        course.stance = stance(self.theirs.get(at::STANCE)).unwrap();
        (course.fall, course.normal, course.ground) = (fall, normal, ground);
        (course.velocity, course.push) = (out, push);
        course.is_rising = self.theirs.flags() & flag::RISES != 0;
        // Others see the body of a shape, which does not know of its walker.
        let body = actor.body();
        if let Some(walker) = actor.walker_mut() {
            let pose = Pose { position: walker.position * METER, rotation: walker.rotation };
            both.ours.put_quietly(body, pose, Waking::All);
        }
    }
}

/// Everybody who walks in both worlds.
pub struct People<'a> {
    pub pairs: Vec<Pair<'a>>,
    world: Box<Memory>,
    /// What the bodies of things belong to.
    _objects: Vec<Box<Memory>>,
    orders: Orders,
    pushes: PushOrders,
}

impl<'a> People<'a> {
    /// How much of the way to the slope of the ground they lean in a step.
    const LEAN: f32 = 0.1;

    pub fn new(both: &mut Both<'a>) -> Self {
        original_walker::with_quality_of_people(&mut both.theirs);
        let world = world_of(&mut both.theirs);
        let _objects = objects_of(&mut both.theirs);
        Self { pairs: Vec::new(), world, _objects, orders: Orders::new(), pushes: PushOrders::new() }
    }

    /// Adds somebody at a place, in meters. Everything else has to be there before.
    pub fn add(&mut self, both: &mut Both<'a>, traits: &Traits, feet: Vec3) {
        /// Nobody pushes them.
        const IMMOVABLE: u32 = 1 << 14;
        let Traits { kind, extent, acrobatics, priority, is_immovable, leaning } = *traits;
        let group = GROUP + self.pairs.len() as u16;
        let filter = Filter { layer: Layers::CHARACTER, group, ..Filter::default() };
        let game = both.theirs.game;
        let settings = original_actor::Settings {
            kind,
            filter: bits(filter),
            scale: extent.scale,
            acrobatics,
            priority,
            pitches: leaning.pitches,
            rolls: leaning.rolls,
            feet,
            bound: Some([extent.center, extent.half_size]),
        };
        let mut theirs = Actor::new(game, &self.world, &settings);
        if is_immovable {
            theirs.set(at::FLAGS, theirs.get::<u32>(at::FLAGS) | IMMOVABLE);
        }
        theirs.set(field::LEAN_PART, Self::LEAN);
        let character = Character {
            figure: Form { kind, ..Form::default() }.figure(&extent),
            kind,
            temper: Temper { priority, is_immovable, ..Temper::default() },
            skills: Skills { acrobatics, ..Skills::default() },
            leaning,
            is_rooted: false,
            filter,
        };
        let ours = both.ours.add_character(&character, Pose { position: feet * METER, rotation: Quat::IDENTITY });
        self.pairs.push(Pair { ours, theirs, room: 0.0 });
    }

    /// Lets everybody walk for a step. The events are ours.
    pub fn step(&mut self, both: &mut Both, wishes: &[Wish]) -> Vec<Event> {
        let game = both.theirs.game;
        let mut events = Vec::new();
        for (pair, Wish { heading, way, jump }) in self.pairs.iter_mut().zip(wishes) {
            let velocity = way * METER;
            let steering =
                Steering { velocity, heading: *heading, jump: *jump, lean: Self::LEAN, ..Steering::default() };
            both.ours.steer(pair.ours, &steering);
            pair.room = match pair.theirs.touches().is_empty() {
                true => f32::MAX,
                false => pair.theirs.room(),
            };
            if let Some(height) = jump {
                pair.theirs.set(at::WANTED, 1_u32);
                pair.theirs.set(at::JUMP_HEIGHT, height / METER);
            }
            pair.theirs.steer(*heading, from_self(-heading, velocity * theirs::SECONDS));
        }
        both.ours.step(theirs::SECONDS, &mut events);

        // All shapes walk first, and only then they push each other and things.
        self.pairs.iter_mut().for_each(|pair| pair.theirs.begin(&mut self.pushes));
        self.pushes.carry_out(game);
        let collided = theirs::collide(&mut both.theirs);
        for pair in &mut self.pairs {
            pair.theirs.walk(&collided, &mut self.orders);
        }
        self.orders.carry_out(game);
        for pair in &mut self.pairs {
            pair.room = pair.room.min(pair.theirs.room());
        }
        theirs::solve(&mut both.theirs, collided);
        self.pairs.iter_mut().for_each(|pair| pair.theirs.end());
        events
    }

    /// Takes ours to where the game has them.
    pub fn follow(&mut self, both: &mut Both) {
        worlds::follow(both);
        self.pairs.iter_mut().for_each(|pair| pair.follow(both));
    }
}

/// Lets the action run with what controllers need of the rest of the game.
pub fn with_controllers(action: impl FnOnce(&Game)) {
    let replaced: [(usize, *const c_void); 6] = [
        (0x1_4151_eea0, original_actor::sort as *const c_void),
        // What sticks to somebody is asked from a list that a whole game has.
        (0x1_41dc_c0a0, nothing as *const c_void),
        (0x1_41cd_7920, find_bound as *const c_void),
        (0x1_41da_0c40, nothing as *const c_void),
        (0x1_41d7_22a0, yes as *const c_void),
        (0x1_41d7_2440, yes as *const c_void),
    ];
    let mut game = game();
    game.havok();
    for (address, function) in replaced {
        // SAFETY: each has the signature of the function that it stands for, as far as that counts. Nothing else in this
        // program needs them.
        unsafe { game.replace(address, function) };
    }
    crate::original_controller::states(&game);
    crate::original_controller::two_legs(&game);
    set_time(&game);
    action(&game);
}

/// Somebody of each size that the races of the base game have, more or less.
pub fn extents() -> Vec<Extent> {
    let extent = |half_size: [f32; 3], scale| Extent { center: Vec3::ZERO, half_size: half_size.into(), scale };
    vec![
        Extent::PERSON,
        extent([14.0, 12.0, 40.0], 1.0),
        extent([23.0, 17.5, 64.0], 1.2),
        extent([45.0, 40.0, 90.0], 1.0),
    ]
}

/// The same for who walks on four legs: one that is near the ground, one that is high above it, and one that is large.
pub fn animals() -> Vec<Extent> {
    let extent = |half_size: [f32; 3]| Extent { center: Vec3::ZERO, half_size: half_size.into(), scale: 1.0 };
    vec![extent([20.0, 55.0, 20.0]), extent([16.0, 60.0, 45.0]), extent([45.0, 95.0, 60.0])]
}
