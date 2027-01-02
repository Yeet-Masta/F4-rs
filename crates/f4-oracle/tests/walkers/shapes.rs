//! Shapes that are pushed through the world.

use std::{f32::consts::FRAC_PI_3, sync::Arc};

use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_physics::{
    Pose, Shape,
    engine::walker::{Friction, Gait, Hold, ShapeWalker},
};
use glam::{Quat, Vec3};

use crate::{
    both::{Both, Kind, Sample, any_turn, samples, samples_of},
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

    fn print(&mut self, name: &str) {
        let parts = [0.5, 0.9, 0.98, 0.999];
        println!(
            "{name}: places {:?}, speeds {:?}, normals {:?}, touches {:?}, holds {:?}, stuck {}",
            parts.map(|at| part(&mut self.places, at)),
            parts.map(|at| part(&mut self.speeds, at)),
            parts.map(|at| part(&mut self.normals, at)),
            self.touches,
            self.holds,
            self.stuck
        );
    }
}

/// Lets somebody walk over each of these meshes, in both worlds from the same state in each step.
fn walk(game: &Game, samples: &[Sample], shape: &Shape, random: &mut Random) -> Apart {
    const STEPS: usize = 60;
    /// Who is so deep in something is stuck, as walkers never come there by themselves. Which way out is the shortest is
    /// then often a matter of rounding.
    const DEEP: f32 = 0.02;
    let mut apart = Apart::default();
    let mut shown = 0;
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
            let from = pair.theirs.position();
            pair.step(&mut both);
            let is_free = |touches: &[original_walker::Contact]| touches.iter().all(|touch| touch.distance > -DEEP);
            if !is_free(&before) || !is_free(&pair.theirs.touches()) {
                apart.stuck += 1;
                continue;
            }
            let off = pair.ours.position.distance(pair.theirs.position());
            if off > 0.005 && shown < 6 && std::env::var_os("SHOW").is_some() {
                shown += 1;
                println!(
                    "-- off {off} from {from} way {way} fall {fall} ours {} theirs {}",
                    pair.ours.position,
                    pair.theirs.position()
                );
                println!("   speeds {} {}", pair.ours.velocity, pair.theirs.velocity());
                for t in &before {
                    println!("  before {:x} p {} n {} d {}", t.piece, t.point, t.normal, t.distance);
                }
                for t in pair.theirs.touches() {
                    println!("  theirs {:x} p {} n {} d {} f {}", t.piece, t.point, t.normal, t.distance, t.fraction);
                }
                for t in pair.ours.touches() {
                    println!(
                        "  ours {:?} p {} n {} d {} f {}",
                        t.piece.piece, t.point, t.normal, t.distance, t.fraction
                    );
                }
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
    let stairs = samples_of(&game, 2, |name| name.contains("stair"), |body| matches!(*body.shape, Shape::Mesh(_)));
    println!("{} meshes, {} stairs", meshes.len(), stairs.len());
    let mut random = Random::new(5);
    for (name, samples) in [("meshes", &meshes), ("stairs", &stairs)] {
        for (kind, shape) in [("ball", ball()), ("person", person())] {
            let mut apart = walk(&game, samples, &shape, &mut random);
            apart.print(&format!("{name} {kind}"));
        }
    }
}
