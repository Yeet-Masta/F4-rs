//! Real bodies that walk.

use std::{f32::consts::FRAC_PI_3, sync::Arc};

use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_physics::{
    Change, METER, Physics, Pose, Shape, Velocity,
    engine::{
        contact::PieceKey,
        walker::{BodyWalker, Extra, Footfall, Ground, Hold, Kept},
    },
    shape::Material,
};
use glam::{Quat, Vec3};

use crate::{
    both::{Both, Kind, Sample, any_turn, number, samples},
    measure::{FILTER, above, ball, part, person},
    original::bits,
    original_walker::{self, BodySettings},
    theirs, worlds,
};

/// The same walker in both worlds.
pub struct Pair<'a> {
    pub ours: BodyWalker,
    pub theirs: original_walker::BodyWalker<'a>,
}

impl<'a> Pair<'a> {
    pub fn new(both: &mut Both<'a>, shape: &Shape, position: Vec3) -> Self {
        const FRICTION: f32 = 0.0;
        const MASS: f32 = 80.0;
        let settings =
            BodySettings { position, filter: bits(FILTER), friction: FRICTION, mass: MASS, steepest: FRAC_PI_3 };
        let game = both.theirs.game;
        let theirs = original_walker::BodyWalker::new(&mut both.theirs, original_walker::shape(game, shape), &settings);
        let material = Material { friction: FRICTION, ..Material::default() };
        let pose = Pose { position: position * METER, rotation: Quat::IDENTITY };
        let system = both.ours.add_walker(Arc::new(shape.clone()), material, FILTER, MASS, pose);
        let body = both.ours.bodies(system)[0];
        assert_eq!(number(body), theirs.body());
        Self { ours: BodyWalker::new(body), theirs }
    }
}

impl Pair<'_> {
    /// Gives both a velocity, and lets time pass in both worlds.
    pub fn step(&mut self, both: &mut Both, velocity: Vec3) {
        let body = self.ours.body;
        both.ours.change(body, Change::Velocity(Velocity { linear: velocity * METER, angular: Vec3::ZERO }));
        both.theirs.set_speed(number(body), velocity, Vec3::ZERO);
        both.ours.begin_step(theirs::SECONDS, &mut Vec::new());
        let mut extra = Extra::default();
        self.ours.look(&mut both.ours, &mut extra, |_, _| Kept::Yes);
        both.ours.solve(&mut extra);
        both.ours.finish();
        let collided = theirs::collide(&mut both.theirs);
        theirs::solve(&mut both.theirs, collided);
    }
}

/// How far some steps were apart.
#[derive(Debug, Default)]
struct Apart {
    /// Steps in which both touched as much, and others.
    footfalls: [usize; 2],
    holds: [usize; 2],
    normals: Vec<f32>,
    velocities: Vec<f32>,
    gaps: Vec<f32>,
    shown: usize,
    stuck: usize,
    /// How often both say the same about the same footfalls, and how often not.
    judged: [usize; 2],
    judged_by: [usize; 3],
    judged_apart: Vec<f32>,
}

impl Apart {
    /// Gives ours what the game's own walker touches, so that both have to say the same about it.
    fn judge(&mut self, pair: &mut Pair, both: &Both) {
        let known = std::mem::take(&mut pair.ours.footfalls);
        let theirs = pair.theirs.footfalls();
        let piece = PieceKey { part: None, piece: 0 };
        pair.ours.footfalls = theirs
            .iter()
            .map(|footfall| Footfall {
                body: Some(both.body(footfall.body as usize - 1)),
                point: footfall.point.truncate(),
                normal: footfall.normal.truncate(),
                distance: footfall.normal.w,
                carries: footfall.carries,
                own_piece: piece,
                piece,
                is_wall: footfall.kind == 1,
            })
            .collect();
        let [ours, theirs] = [pair.ours.ground(&both.ours, theirs::SECONDS), pair.theirs.ground().into()];
        self.judged[usize::from(ours.hold != theirs.hold)] += 1;
        self.judged_by[theirs.hold as usize] += 1;
        if ours.hold == theirs.hold {
            let apart = ours.normal.distance(theirs.normal).max((ours.gap - theirs.gap).abs());
            self.judged_apart.push(apart.max(ours.velocity.distance(theirs.velocity)));
        }
        pair.ours.footfalls = known;
    }
}

/// Lets somebody walk over each of these meshes, in both worlds from the same state in each step.
fn walk(game: &Game, samples: &[Sample], shape: &Shape, random: &mut Random) -> Apart {
    const STEPS: usize = 40;
    const DEEP: f32 = 0.02;
    let mut apart = Apart::default();
    for sample in samples {
        let mut both = worlds::both(game);
        let rotation = if random.below(2) == 0 { Quat::IDENTITY } else { any_turn(random) };
        both.add(sample, Pose { position: Vec3::ZERO, rotation });
        let mut pair = Pair::new(&mut both, shape, above(sample, rotation, random));
        let way = Quat::from_rotation_z(random.angle()) * Vec3::X * 4.0;
        for _ in 0..STEPS {
            let body = pair.ours.body;
            let [_, state] = worlds::states(&both, body);
            let fall = state.velocity.z.min(0.0) - 9.81 * theirs::SECONDS;
            let velocity = way + Vec3::Z * fall;
            both.ours.change(body, Change::Velocity(Velocity { linear: velocity * METER, angular: Vec3::ZERO }));
            both.theirs.set_speed(number(body), velocity, Vec3::ZERO);

            both.ours.begin_step(theirs::SECONDS, &mut Vec::new());
            let mut extra = Extra::default();
            pair.ours.look(&mut both.ours, &mut extra, |_, _| Kept::Yes);
            let collided = theirs::collide(&mut both.theirs);
            let [ours, theirs] = [pair.ours.footfalls.len(), pair.theirs.footfalls().len()];
            let is_same = ours == theirs;
            let is_stuck = pair.theirs.footfalls().iter().any(|footfall| footfall.normal.w < -DEEP);
            if !is_stuck {
                apart.footfalls[usize::from(!is_same)] += 1;
            } else {
                apart.stuck += 1;
            }
            let [ground, other] = [pair.ours.ground(&both.ours, theirs::SECONDS), Ground::from(pair.theirs.ground())];
            let has_same_hold = ground.hold == other.hold;
            if is_same && !is_stuck {
                apart.holds[usize::from(!has_same_hold)] += 1;
            }
            if is_same && !is_stuck && has_same_hold && ground.hold != Hold::None {
                apart.normals.push(ground.normal.distance(other.normal));
                apart.gaps.push((ground.gap - other.gap).abs() + ground.velocity.distance(other.velocity));
            }
            apart.judge(&mut pair, &both);
            both.ours.solve(&mut extra);
            both.ours.finish();
            theirs::solve(&mut both.theirs, collided);
            let [ours, theirs] = worlds::states(&both, body);
            if is_same && !is_stuck {
                apart.velocities.push(ours.velocity.distance(theirs.velocity));
            }
            if is_stuck {
                worlds::follow(&mut both);
                continue;
            }
            if std::env::var_os("SHOW").is_some()
                && apart.shown < 5
                && (!is_same || ours.velocity.distance(theirs.velocity) > 0.01)
            {
                apart.shown += 1;
                println!("-- {velocity} ours {} theirs {} ground {ground:?} {other:?}", ours.velocity, theirs.velocity);
                for f in &pair.ours.footfalls {
                    println!(
                        "  ours {} p {} n {} d {} c {} {}",
                        f.piece.piece, f.point, f.normal, f.distance, f.carries, f.is_wall
                    );
                }
                for f in pair.theirs.footfalls() {
                    println!("  theirs {:x} p {} n {} c {} {}", f.piece, f.point, f.normal, f.carries, f.kind);
                }
            }
            worlds::follow(&mut both);
        }
    }
    apart
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn bodies_walk_over_meshes_in_the_same_way() {
    let game = game();
    let meshes = samples(&game, 87, Kind::Mesh);
    let mut random = Random::new(5);
    for (kind, shape) in [("ball", ball()), ("person", person())] {
        let Apart {
            footfalls,
            holds,
            mut normals,
            mut velocities,
            mut gaps,
            stuck,
            judged,
            judged_by,
            judged_apart,
            ..
        } = walk(&game, &meshes, &shape, &mut random);
        let [normals, velocities, gaps] =
            [&mut normals, &mut velocities, &mut gaps].map(|all| [0.5, 0.9, 0.98].map(|at| part(all, at)));
        println!(
            "{kind}: footfalls {footfalls:?}, holds {holds:?}, normals {normals:?}, velocities {velocities:?}, gaps {gaps:?}, stuck {stuck}, judged {judged:?} {judged_by:?} {judged_apart:?}"
        );
    }
}
