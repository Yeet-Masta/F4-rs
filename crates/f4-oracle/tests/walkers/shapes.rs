//! Shapes that are pushed through the world.

use std::{
    f32::consts::FRAC_PI_3,
    sync::Arc,
    time::{Duration, Instant},
};

use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_physics::{
    Pose, Shape,
    engine::walker::{Friction, Gait, Hold, ShapeWalker},
};
use glam::{Quat, Vec3};

use crate::{
    both::{Both, Kind, MESHES, Sample, any_turn, samples, samples_of},
    measure::{FILTER, above, ball, part, person},
    original::bits,
    original_walker::{self, Settings},
    theirs,
};

/// The same walker in both worlds.
pub struct Pair<'a> {
    pub ours: ShapeWalker,
    pub theirs: original_walker::ShapeWalker<'a>,
}

impl<'a> Pair<'a> {
    pub fn new(both: &mut Both<'a>, shape: &Shape, position: Vec3, friction: Friction) -> Self {
        let game = both.theirs.game;
        let settings = Settings {
            position,
            rotation: Quat::IDENTITY,
            filter: bits(FILTER),
            sticking: friction.sticking,
            sliding: friction.sliding,
            steepest: FRAC_PI_3,
            strength: 500.0,
            mass: 80.0,
        };
        let theirs =
            original_walker::ShapeWalker::new(&mut both.theirs, original_walker::shape(game, shape), &settings);
        let gait = Gait {
            friction,
            steepest: FRAC_PI_3.cos(),
            strength: settings.strength,
            mass: settings.mass,
            ..Gait::default()
        };
        let mut ours = ShapeWalker::new(Arc::new(shape.clone()), FILTER, gait);
        ours.position = position;
        Self { ours, theirs }
    }

    pub fn set_velocity(&mut self, velocity: Vec3) {
        self.ours.velocity = velocity;
        self.theirs.set_velocity(velocity);
    }

    pub fn step(&mut self, both: &mut Both) {
        self.ours.step(&mut both.ours, theirs::SECONDS, &mut (), &mut Vec::new());
        self.theirs.step();
    }
}

/// How far some steps were apart, and how often both stood in the same way.
#[derive(Debug, Default)]
struct Apart {
    places: Vec<f32>,
    speeds: Vec<f32>,
    touches: [usize; 2],
    holds: [usize; 2],
    normals: Vec<f32>,
    /// Steps of somebody who was inside of something.
    stuck: usize,
}

impl Apart {
    fn add(&mut self, both: &Both, pair: &mut Pair) {
        let Pair { ours, theirs } = pair;
        self.places.push(ours.position.distance(theirs.position()));
        self.speeds.push(ours.velocity.distance(theirs.velocity()));
        self.touches[usize::from(ours.touches().len() != theirs.touches().len())] += 1;
        let [own, other] = [ours.ground(&both.ours, Vec3::NEG_Z, &mut ()).hold as u8, theirs.ground(Vec3::NEG_Z).hold];
        self.holds[usize::from(own != other)] += 1;
        if own == other && own != Hold::None as u8 {
            let [own, other] =
                [ours.ground(&both.ours, Vec3::NEG_Z, &mut ()).normal, theirs.ground(Vec3::NEG_Z).normal.truncate()];
            self.normals.push(own.distance(other));
        }
    }

    /// Tells how large the differences are, and checks that they are as small as the kind of shape lets them be.
    fn check(&mut self, name: &str, [place, speed]: [f32; 2]) {
        let parts = [0.5, 0.9, 0.98, 0.999];
        let [places, speeds, normals] =
            [&mut self.places, &mut self.speeds, &mut self.normals].map(|all| parts.map(|at| part(all, at)));
        let Self { touches, holds, stuck, .. } = self;
        println!(
            "{name}: places {places:?}, speeds {speeds:?}, normals {normals:?}, touches {touches:?}, holds {holds:?}, stuck {stuck}"
        );
        assert!(places[1] < place && places[2] < place * 2.0 && places[3] < 0.03, "{name}");
        assert!(speeds[1] < 1e-4 && speeds[2] < speed, "{name}");
        assert!(touches[1] * 30 < touches[0] && holds[1] * 90 < holds[0] && *stuck * 3 < touches[0], "{name}");
    }
}

/// Lets somebody walk over each of these meshes, in both worlds from the same state in each step.
fn walk(game: &Game, samples: &[Sample], shape: &Shape, random: &mut Random) -> Apart {
    const STEPS: usize = 60;
    /// Who is so deep in something is stuck, as walkers never come there by themselves. Which way out is the shortest is
    /// then often a matter of rounding.
    const DEEP: f32 = 0.02;
    let mut apart = Apart::default();
    for sample in samples {
        let mut both = Both::new(game);
        let rotation = if random.below(2) == 0 { Quat::IDENTITY } else { any_turn(random) };
        both.add(sample, Pose { position: Vec3::ZERO, rotation });
        let start = above(sample, rotation, random);
        let friction = Friction { sticking: 0.0, sliding: random.below(2) as f32, ..Friction::default() };
        let mut pair = Pair::new(&mut both, shape, start, friction);
        let way = Quat::from_rotation_z(random.angle()) * Vec3::X * 4.0;
        for _ in 0..STEPS {
            let fall = pair.theirs.velocity().z.min(0.0) - 9.81 * theirs::SECONDS;
            pair.ours.position = pair.theirs.position();
            pair.set_velocity(way + Vec3::Z * fall);
            let before = pair.theirs.touches();
            pair.step(&mut both);
            let is_free = |touches: &[original_walker::Contact]| touches.iter().all(|touch| touch.distance > -DEEP);
            if !is_free(&before) || !is_free(&pair.theirs.touches()) {
                apart.stuck += 1;
                continue;
            }
            apart.add(&both, &mut pair);
        }
    }
    apart
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn people_walk_over_meshes_in_the_same_way() {
    let game = game();
    let meshes = samples(&game, 87, Kind::Mesh);
    let stairs =
        samples_of(&game, MESHES, 2, |name| name.contains("stair"), |body| matches!(*body.shape, Shape::Mesh(_)));
    println!("{} meshes, {} stairs", meshes.len(), stairs.len());
    let mut random = Random::new(5);
    for (name, samples) in [("meshes", &meshes), ("stairs", &stairs)] {
        // Havok puts eight points around the line of a capsule, which is some millimeters thicker by that.
        for (kind, shape, most) in [("ball", ball(), [5e-4, 2e-3]), ("person", person(), [2e-3, 0.08])] {
            let mut apart = walk(&game, samples, &shape, &mut random);
            apart.check(&format!("{name} {kind}"), most);
        }
    }
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn walks_take_about_as_long() {
    const STEPS: u32 = 300;
    let game = game();
    let stairs =
        samples_of(&game, MESHES, 9, |name| name.contains("stair"), |body| matches!(*body.shape, Shape::Mesh(_)));
    let mut random = Random::new(6);
    let mut times = [Duration::ZERO; 2];
    for sample in &stairs {
        let mut both = Both::new(&game);
        both.add(sample, Pose::default());
        let start = above(sample, Quat::IDENTITY, &mut random);
        let mut pair = Pair::new(&mut both, &person(), start, Friction::default());
        for _ in 0..STEPS {
            pair.ours.position = pair.theirs.position();
            pair.set_velocity(Vec3::new(1.0, 1.0, -1.0));
            let begin = Instant::now();
            pair.ours.step(&mut both.ours, theirs::SECONDS, &mut (), &mut Vec::new());
            let middle = Instant::now();
            pair.theirs.step();
            times[0] += middle - begin;
            times[1] += middle.elapsed();
        }
    }
    println!("for a step, ours and theirs: {:?}", times.map(|time| time / (STEPS * stairs.len() as u32)));
}
