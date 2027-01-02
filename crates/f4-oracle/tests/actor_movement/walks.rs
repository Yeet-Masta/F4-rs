//! Whole walks: the game's own controllers and ours get the same wishes in the same worlds.

use std::ffi::c_void;

use f4_core::random::Random;
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_physics::{
    Character, CharacterKey, Filter, Layers, METER, Physics, Pose, Shape, Steering,
    character::{Extent, Form, Kind, Leaning, Skills, Temper},
    engine::walker::course::Fall,
};
use glam::{Quat, Vec3, Vec4};

use crate::{
    both::{Both, Kind as Body, MESHES, Sample, samples, samples_of},
    measure::{above, part},
    original::bits,
    original_actor::{self, Actor, Orders, field, find_bound, from_self, nothing, set_time, world_of, yes},
    original_controller::{at, flag, stance},
    theirs, worlds,
};

const FILTER: Filter = Filter { layer: Layers::CHARACTER, part: 0, group: 9999, is_linked: false, is_off: false };

/// The same person in both worlds.
struct Pair<'a> {
    ours: CharacterKey,
    theirs: Actor<'a>,
    orders: Orders,
    _world: Box<Memory>,
}

impl<'a> Pair<'a> {
    fn new(both: &mut Both<'a>, kind: Kind, extent: &Extent, acrobatics: f32, feet: Vec3) -> Self {
        let game = both.theirs.game;
        let world = world_of(&mut both.theirs);
        let settings = original_actor::Settings {
            kind,
            filter: bits(FILTER),
            scale: extent.scale,
            acrobatics,
            priority: 3,
            pitches: false,
            rolls: false,
            feet,
            bound: Some([extent.center, extent.half_size]),
        };
        let theirs = Actor::new(game, &world, &settings);
        let character = Character {
            figure: Form { kind, ..Form::default() }.figure(extent),
            kind,
            temper: Temper { priority: 3, ..Temper::default() },
            skills: Skills { acrobatics, ..Skills::default() },
            leaning: Leaning::default(),
            is_rooted: false,
            filter: FILTER,
        };
        let ours = both.ours.add_character(&character, Pose { position: feet * METER, rotation: Quat::IDENTITY });
        Self { ours, theirs, orders: Orders::new(game), _world: world }
    }

    fn step(&mut self, both: &mut Both, heading: f32, velocity: Vec3, jump: Option<f32>) {
        let steering = Steering { velocity: velocity * METER, heading, jump, ..Steering::default() };
        both.ours.steer(self.ours, &steering);
        both.ours.step(theirs::SECONDS, &mut Vec::new());
        if let Some(height) = jump {
            self.theirs.set(at::WANTED, 1_u32);
            self.theirs.set(at::JUMP_HEIGHT, height / METER);
        }
        self.theirs.steer(heading, from_self(-heading, velocity * METER * theirs::SECONDS));
        self.theirs.begin();
        let collided = theirs::collide(&mut both.theirs);
        self.theirs.walk(&collided, &mut self.orders);
        self.orders.carry_out(both.theirs.game);
        theirs::solve(&mut both.theirs, collided);
        self.theirs.end();
    }
}

impl Pair<'_> {
    /// Takes ours to where the game has them, so that the next step begins from the same state.
    fn follow(&mut self, both: &mut Both) {
        worlds::follow(both);
        let (feet, velocity) = (self.theirs.feet(), self.theirs.velocity());
        let get = |field: usize| self.theirs.get::<f32>(field);
        let fall = Fall { start: get(at::FALL_START) / METER, seconds: get(at::FALL_SECONDS) };
        let stance = stance(self.theirs.get(at::STANCE)).unwrap();
        let normal = self.theirs.get::<Vec4>(at::NORMAL).truncate();
        let actor = both.ours.actor_mut(self.ours).unwrap();
        let center = actor.character().figure.center / METER;
        if let Some(walker) = actor.walker_mut() {
            (walker.position, walker.velocity) = (feet + center, velocity);
        }
        let course = actor.course_mut();
        (course.stance, course.fall, course.normal) = (stance, fall, normal);
        course.is_rising = self.theirs.flags() & flag::RISES != 0;
    }
}

/// Lets the action run with what controllers need of the rest of the game.
fn with_controllers(game: &mut Game, action: impl FnOnce(&Game)) {
    let replaced: [(usize, *const c_void); 5] = [
        // What sticks to somebody is asked from a list that a whole game has.
        (0x1_41dc_c0a0, nothing as *const c_void),
        (0x1_41cd_7920, find_bound as *const c_void),
        (0x1_41da_0c40, nothing as *const c_void),
        (0x1_41d7_22a0, yes as *const c_void),
        (0x1_41d7_2440, yes as *const c_void),
    ];
    game.havok();
    for (address, function) in replaced {
        // SAFETY: each has the signature of the function that it stands for, as far as that counts. Nothing else in this
        // program needs them.
        unsafe { game.replace(address, function) };
    }
    crate::original_controller::states(game);
    crate::original_controller::two_legs(game);
    set_time(game);
    action(game);
}

/// Somebody of each size that the races of the base game have, more or less.
fn extents() -> Vec<Extent> {
    let extent = |half_size: [f32; 3], scale| Extent { center: Vec3::ZERO, half_size: half_size.into(), scale };
    vec![
        Extent::PERSON,
        extent([14.0, 12.0, 40.0], 1.0),
        extent([23.0, 17.5, 64.0], 1.2),
        extent([45.0, 40.0, 90.0], 1.0),
    ]
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn figures_are_the_same() {
    let mut game = game();
    with_controllers(&mut game, |game| {
        for (extent, kind) in extents().into_iter().flat_map(|extent| [(extent, Kind::Shape), (extent, Kind::Body)]) {
            let mut both = worlds::both(game);
            let pair = Pair::new(&mut both, kind, &extent, 0.0, Vec3::ZERO);
            let figure = &both.ours.actor(pair.ours).unwrap().character().figure;
            let ours = [figure.radius, figure.length, figure.height, figure.step_height].map(|size| size / METER);
            let theirs = [field::RADIUS, field::LENGTH, field::HEIGHT, field::STEP_HEIGHT]
                .map(|field| pair.theirs.get::<f32>(field));
            let center = pair.theirs.get::<Vec4>(field::CENTER).truncate();
            println!("{kind:?} {ours:?} {theirs:?} {:?} {center:?}", figure.center / METER);
        }
    });
}

/// How far walks were apart.
#[derive(Debug, Default)]
struct Apart {
    /// Steps in which both stood in the same way, and others.
    stances: [usize; 2],
    /// The same for whether something carried them, whether they rose, and whether they came down.
    flags: [usize; 2],
    places: Vec<f32>,
    /// Steps before the first one that differs, of all.
    before: [usize; 2],
    seen: [usize; 7],
}

/// The way that somebody wants to go in a step.
struct Wishes {
    heading: f32,
    speed: f32,
}

impl Wishes {
    fn new(random: &mut Random) -> Self {
        Self { heading: random.angle(), speed: 1.0 + random.unit() * 4.0 }
    }

    /// Changes now and then. Sometimes it is a jump, with its height in units of the game.
    fn next(&mut self, step: usize, random: &mut Random) -> (f32, Vec3, Option<f32>) {
        if step % 40 == 39 {
            self.heading += random.unit() * 2.0 - 1.0;
            self.speed = if random.below(4) == 0 { 0.0 } else { 1.0 + random.unit() * 4.0 };
        }
        let way = Quat::from_rotation_z(-self.heading) * Vec3::Y * self.speed;
        (self.heading, way, (step % 50 == 45).then_some(64.0))
    }
}

fn walk(
    game: &Game,
    samples: &[Sample],
    kind: Kind,
    extent: &Extent,
    random: &mut Random,
    steps: usize,
    follows: bool,
) -> Apart {
    /// Whoever is farther away than this is elsewhere, in meters.
    const APART: f32 = 0.005;
    let mut apart = Apart::default();
    let shows = std::env::var("F4_SHOW").ok().and_then(|count| count.parse().ok()).unwrap_or(0);
    let mut shown = 0;
    for (number, sample) in samples.iter().enumerate() {
        let mut both = worlds::both(game);
        both.add(sample, Pose::default());
        let start = above(sample, Quat::IDENTITY, random) + Vec3::Z * 0.3;
        let mut pair = Pair::new(&mut both, kind, extent, 0.5, start);
        let mut wishes = Wishes::new(random);
        let mut is_same = true;
        for step in 0..steps {
            let (heading, way, jump) = wishes.next(step, random);
            let before = (pair.theirs.feet(), pair.theirs.velocity());
            let touched = (both.ours.actor(pair.ours).unwrap().touches().to_vec(), pair.theirs.touches());
            pair.step(&mut both, heading, way, jump);
            let state = both.ours.character(pair.ours).unwrap();
            let feet = pair.theirs.feet();
            if feet.z < start.z - 20.0 {
                break;
            }
            let distance = feet.distance(state.pose.position / METER);
            let other = pair.theirs.get::<u32>(at::STANCE);
            let course = both.ours.actor(pair.ours).unwrap().course();
            let has_same_stance = Some(state.stance) == stance(other);
            let flags = pair.theirs.flags();
            let is_flag_same = (flags & flag::SUPPORTED != 0) == course.footing.is_supported
                && (flags & flag::RISES != 0) == course.is_rising;
            if is_same {
                apart.seen[other as usize] += 1;
                apart.places.push(distance);
            }
            if is_same && (distance > APART || !has_same_stance || !is_flag_same) {
                is_same = false;
                if shown < shows {
                    shown += 1;
                    println!(
                        "{number} at {step}, {distance}: {way:?} from {before:?}\n  {:?} {:?} {:?} {:?} {:?}\n  {feet:?} {:?} {:?} {flags:x} {:?} {:?}",
                        state.pose.position / METER,
                        state.velocity / METER,
                        state.stance,
                        course.footing,
                        (course.normal, course.ground),
                        pair.theirs.velocity(),
                        stance(other),
                        pair.theirs.get::<Vec4>(at::NORMAL),
                        pair.theirs.get::<[u32; 2]>(at::GROUND),
                    );
                    for touch in touched.0 {
                        println!(
                            "    ours   {:?} {:?} {} {:?}",
                            touch.point, touch.normal, touch.distance, touch.piece
                        );
                    }
                    for touch in touched.1 {
                        println!(
                            "    theirs {:?} {:?} {} {:x}",
                            touch.point, touch.normal, touch.distance, touch.piece
                        );
                    }
                }
            }
            if follows {
                is_same = true;
                pair.follow(&mut both);
            }
            apart.before[usize::from(!is_same)] += 1;
            apart.stances[usize::from(!has_same_stance)] += 1;
            apart.flags[usize::from(!is_flag_same)] += 1;
        }
    }
    apart
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn people_walk_in_the_same_way() {
    const STEPS: usize = 200;
    let mut game = game();
    with_controllers(&mut game, |game| {
        let meshes = samples(game, 87, Body::Mesh);
        let stairs =
            samples_of(game, MESHES, 2, |name| name.contains("stair"), |body| matches!(*body.shape, Shape::Mesh(_)));
        let mut random = Random::new(31);
        let kinds = match std::env::var("F4_KIND").as_deref() {
            Ok("body") => vec![Kind::Body],
            Ok("shape") => vec![Kind::Shape],
            _ => vec![Kind::Shape, Kind::Body],
        };
        for kind in kinds {
            for (name, samples) in [("meshes", &meshes), ("stairs", &stairs)] {
                let mut apart = walk(
                    game,
                    samples,
                    kind,
                    &Extent::PERSON,
                    &mut random,
                    STEPS,
                    std::env::var_os("F4_FOLLOW").is_some(),
                );
                let places = [0.5, 0.9, 0.98, 0.99].map(|at| part(&mut apart.places, at));
                let Apart { stances, flags, before, seen, .. } = apart;
                println!(
                    "{kind:?} on {name}: stances {stances:?}, flags {flags:?}, steps before the first that differs {before:?}, seen {seen:?}, places {places:?}"
                );
            }
        }
    });
}
