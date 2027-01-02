//! When a single motion has stood still for long enough.

use std::mem::MaybeUninit;

use f4_core::random::Random;
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_physics::engine::{motion::Motion, properties::Properties, weight::Weight};
use glam::{Quat, Vec3};

use crate::{
    both::{any_turn, any_vector},
    original::{self, Columns, rotation, vector},
};

/// A `hknpDeactivationState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
struct State {
    place: u32,
    axes: u32,
    course: i16,
    steps: u8,
    sights: u8,
    speeds: [u8; 2],
}

/// What the game has for a motion that never rests.
const NEVER: u8 = u8::MAX;

/// A motion of the game, with the settings that each motion has.
struct Original<'a> {
    game: &'a Game,
    settings: Box<Memory>,
    motion: original::Motion,
    state: State,
}

impl<'a> Original<'a> {
    fn new(game: &'a Game, number: u32) -> Self {
        /// What moves by itself.
        const DYNAMIC: i32 = 1;

        let mut settings = Memory::new();
        let mut state = State::default();
        // SAFETY: the signatures of `setPreset` of `hknpMotionProperties` and of `initDeactivationState`. Any bits are valid
        // in a motion, which only has numbers.
        let motion = unsafe {
            let fill: unsafe extern "win64" fn(*mut Memory, i32, f32, f32) = game.function(0x1_417b_f070);
            fill(&raw mut *settings, DYNAMIC, 9.81, 1.0);
            let begin: unsafe extern "win64" fn(*mut State, u32, bool) = game.function(0x1_4177_1ba0);
            begin(&raw mut state, number, true);
            MaybeUninit::zeroed().assume_init()
        };
        Self { game, settings, motion, state }
    }

    /// Looks at the motion after it has gone somewhere, and says whether it may rest.
    fn watch(&mut self, motion: &Motion, before: Vec3) -> bool {
        self.motion.center = vector(motion.center);
        self.motion.axes = rotation(motion.axes);
        self.motion.last_velocity = vector(motion.last_velocity);
        let before = vector(before);
        // SAFETY: the signature of `checkMotionForDeactivation`. The motion has the first of the settings.
        unsafe {
            type Check =
                unsafe extern "win64" fn(*mut State, *mut original::Motion, *const Memory, *const Columns<1>) -> i32;
            let check: Check = self.game.function(0x1_4177_1c80);
            check(&raw mut self.state, &raw mut self.motion, &raw const *self.settings, &raw const before) != 0
        }
    }
}

/// How something moves about a place. All lengths are in meters.
#[derive(Clone, Copy, Debug)]
struct Course {
    start: Vec3,
    axes: Quat,
    /// How far it goes on in a step.
    way: Vec3,
    /// How far it swings, and how often in a step.
    swing: Vec3,
    often: f32,
    turn: Vec3,
    /// How often something hits it, and how fast it is then.
    hits: f32,
    hit: Vec3,
}

impl Course {
    fn any(random: &mut Random) -> Self {
        // Most is about as slow as what comes to rest, and some is much slower or faster.
        let mut small = |largest: f32| {
            let part = if random.unit() < 0.3 { 0.0 } else { random.unit().powi(4) };
            any_vector(random) * part * largest
        };
        Self {
            way: small(0.02),
            swing: small(0.1),
            turn: small(0.05),
            hit: small(2.0),
            start: any_vector(random) * 1000.0,
            axes: any_turn(random),
            often: random.unit() * 3.2,
            hits: if random.unit() < 0.5 { 0.0 } else { random.unit() * 0.05 },
        }
    }

    fn place(&self, step: usize) -> Vec3 {
        let step = step as f32;
        self.start + self.way * step + self.swing * (self.often * step).sin()
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn a_motion_may_rest_after_as_many_steps_as_in_the_game() {
    const SECONDS: f32 = 1.0 / 60.0;
    const COURSES: usize = 3000;
    const STEPS: usize = 600;

    let game = game();
    let mut random = Random::new(12);
    // How many may rest in the end, and how many could but do not any more.
    let (mut resting, mut lost) = (0, 0);
    // The game adds up directions that are only right to 12 bits. So it can find that something goes on in one direction
    // where we just do not, or the other way round.
    let mut parted = 0;
    for index in 0..COURSES {
        let course = Course::any(&mut random);
        let mut theirs = Original::new(&game, index as u32);
        let mut ours = Motion::new(&Weight::NONE, Properties::MOVING);
        ours.rest.steps = (index % 4) as u8;
        ours.rest.sights = Some(0);
        let mut could_rest = false;
        for step in 1..=STEPS {
            let before = ours.last_velocity;
            ours.center = course.place(step);
            ours.axes = (Quat::from_scaled_axis(course.turn * step as f32) * course.axes).normalize();
            let is_hit = random.unit() < course.hits;
            let speed = (course.place(step) - course.place(step - 1)) / SECONDS;
            ours.last_velocity = if is_hit { course.hit } else { speed };
            let may_rest = theirs.watch(&ours, before);
            ours.watch(before);

            let State { steps, sights, .. } = theirs.state;
            assert_ne!(sights, NEVER);
            if (ours.rest.steps, ours.rest.sights) != (steps, Some(sights)) {
                println!("{index} parts at step {step}: {:?} beside {:?}, {course:?}", ours.rest, theirs.state);
                parted += 1;
                break;
            }
            assert_eq!(ours.rest.is_enough(), may_rest);
            lost += usize::from(could_rest && !may_rest);
            could_rest = may_rest;
        }
        resting += usize::from(could_rest);
    }
    println!("{resting} of {COURSES} rest in the end, and {lost} times something did not any more. {parted} part");
    assert!((COURSES / 5..COURSES * 4 / 5).contains(&resting) && lost > 50 && parted * 200 < COURSES);
}
