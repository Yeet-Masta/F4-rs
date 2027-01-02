//! One step from the same state in both worlds, for many states.

use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_physics::{
    METER, Pose, Shape,
    engine::{
        contact::{Found, PointMemory},
        solver::Push,
    },
};
use glam::Vec3;

use crate::{
    both::{Both, Kind, Sample, any_turn, any_vector, number, samples},
    worlds::{self, Remembered, State},
};

/// Bodies that are in one world together.
struct Scene<'a> {
    /// What never moves, in the middle of the world.
    floors: &'a [Sample],
    movers: &'a [Sample],
    /// How many there are of them.
    count: usize,
}

/// How far the two worlds are apart after steps from the same state.
#[derive(Debug, Default)]
struct Differences {
    /// Of bodies that touch something in the same way in both worlds: velocity, spin, and place of the center.
    touching: [Vec<f32>; 3],
    /// The largest ones of bodies that touch nothing.
    free: [f32; 3],
    /// By how much the part of its push differs that friction could give.
    held: Vec<f32>,
    /// Contacts with the same points in both worlds, and with others.
    same: usize,
    others: usize,
    pushes: usize,
    /// Pushes with which something slid.
    slid: usize,
    /// Contacts that were taken over from the step before.
    kept: usize,
    /// Contacts with two points or more that are the same in both worlds.
    along_lines: usize,
}

fn is_capsule(sample: &Sample) -> bool {
    matches!(*sample.ours.bodies[0].shape, Shape::Capsule { .. })
}

/// A place at the surface of a mesh that is in the middle of the world, in units of the game.
fn on_surface(shape: &Shape, random: &mut Random) -> Vec3 {
    let Shape::Mesh(mesh) = shape else { return Vec3::ZERO };
    if mesh.triangles.is_empty() {
        // Some have only solid pieces.
        return Vec3::ZERO;
    }
    let triangle = mesh.triangles[random.below(mesh.triangles.len() as u32) as usize];
    triangle.corners.map(|corner| mesh.points[corner as usize]).iter().sum::<Vec3>() / 3.0
}

/// Two worlds with the same bodies in the same places, which move in any way.
fn any_worlds<'a>(game: &'a Game, scene: &Scene<'a>, random: &mut Random) -> Both<'a> {
    /// How far from each other bodies start at most along each axis, in meters.
    const SPREAD: f32 = 0.7;

    let mut both = worlds::both(game);
    if !scene.floors.is_empty() {
        let floor = &scene.floors[random.below(scene.floors.len() as u32) as usize];
        let rotation = any_turn(random);
        // What the bodies are thrown at is in the middle, so that all are in the same cell.
        both.add(floor, Pose { position: rotation * -on_surface(&floor.ours.bodies[0].shape, random), rotation });
    }
    let first = usize::from(!scene.floors.is_empty());
    for _ in 0..scene.count {
        let sample = &scene.movers[random.below(scene.movers.len() as u32) as usize];
        let position = any_vector(random) * SPREAD * METER;
        both.add(sample, Pose { position, rotation: any_turn(random) });
    }
    for index in first..first + scene.count {
        both.set_speed(index, any_vector(random) * 2.0, any_vector(random) * 3.0);
    }
    both
}

/// Lets both worlds go on from the same state again and again, and measures how far they are apart after each step.
fn compare(game: &Game, scene: &Scene) -> Differences {
    const WORLDS: usize = 60;
    const STEPS: usize = 20;

    let mut differences = Differences::default();
    let mut random = Random::new(11);
    for _ in 0..WORLDS {
        let mut both = any_worlds(game, scene, &mut random);
        let first = usize::from(!scene.floors.is_empty());
        for _ in 0..STEPS {
            let found = worlds::step(&mut both);
            // The world of the game has a single cell, so ours has to do with one too.
            assert!(found.iter().all(|other| other.link == found[0].link));
            // Each contact changes what others do, so it only says much about the solver if all are the same.
            let is_same = differences.add_contacts(&mut both, &found);
            for index in first..first + scene.count {
                let body = both.body(index);
                let touches = found.iter().any(|found| found.bodies.contains(&body));
                if is_same {
                    differences.add_body(worlds::states(&both, body), touches);
                }
            }
            differences.kept += found.iter().filter(|found| found.is_kept).count();
            differences.pushes += both.ours.pushes().len();
            differences.slid += both.ours.pushes().iter().filter(|push| push.held < 1.0).count();
            worlds::follow(&mut both);
        }
    }
    differences
}

/// How large the difference is that so many parts of all are below.
fn below(differences: &mut [f32], part: f32) -> f32 {
    differences.sort_by(f32::total_cmp);
    differences.get((differences.len() as f32 * part) as usize).copied().unwrap_or(0.0)
}

impl Differences {
    fn add_body(&mut self, [ours, theirs]: [State; 2], touches: bool) {
        let apart = [
            ours.velocity.distance(theirs.velocity),
            ours.spin.distance(theirs.spin),
            ours.center.distance(theirs.center),
        ];
        for ((touching, free), apart) in self.touching.iter_mut().zip(&mut self.free).zip(apart) {
            if touches {
                touching.push(apart);
            } else {
                *free = free.max(apart);
            }
        }
    }

    /// Compares what both worlds remember of their contacts, and returns whether it was the same.
    fn add_contacts(&mut self, both: &mut Both, found: &[Found]) -> bool {
        let mut again: Vec<(&Found, [PointMemory; 4], bool)> = Vec::new();
        let (solids, pieces) = worlds::remembered(&both.theirs);
        let is_solid = |found: &Found| solids.iter().any(|(bodies, _)| *bodies == found.bodies.map(number));
        let mut ours: Vec<_> = found.iter().filter(|found| !is_solid(found)).collect();
        // The game remembers them by their second body, and then by the first one.
        ours.sort_by_key(|found| (found.bodies[1], found.bodies[0]));
        let mut all_same = ours.len() == pieces.len();
        let with_pieces = ours.into_iter().zip(&pieces);
        let solid = found.iter().filter_map(|found| {
            let same = solids.iter().find(|(bodies, _)| *bodies == found.bodies.map(number));
            same.map(|(_, theirs)| (found, theirs))
        });
        for (found, theirs) in with_pieces.chain(solid) {
            let ours = both.ours.contacts().memory(found);
            let Remembered { impulses, offsets, last, .. } = theirs;
            let is_same = |(place, own): (usize, &PointMemory)| {
                (own.last - last[place]).abs() < 1e-5 && (own.offset - offsets[place]).abs() < 1e-5
            };
            if ours.len() != theirs.count || !ours.iter().enumerate().all(is_same) {
                self.others += 1;
                all_same = false;
                continue;
            }
            self.same += 1;
            self.along_lines += usize::from(ours.len() > 1);
            again.push((
                found,
                std::array::from_fn(|place| PointMemory {
                    impulse: impulses[place],
                    offset: offsets[place],
                    last: last[place],
                }),
                theirs.held == 1.0,
            ));
            let is_it = |push: &&Push| (push.bodies, push.pieces) == (found.bodies, found.pieces);
            self.held.extend(both.ours.pushes().iter().find(is_it).map(|push| (push.held - theirs.held).abs()));
        }
        for (found, points, sticks) in again {
            both.ours.contacts_mut().remember(found, &points, sticks);
        }
        all_same
    }

    /// Stops if more differs than is known to do.
    ///
    /// The original divides and takes roots with fast instructions, which are right to 12 or 23 bits. And how deep two
    /// bodies are in each other becomes 144 times as much speed, so that a hundredth of a millimeter is a millimeter a
    /// second. Now and then that decides whether something bounces, or which of several points holds it.
    fn check(mut self) {
        let Self { touching, free, held, same, others, pushes, slid, kept, .. } = &mut self;
        println!("{same} contacts are the same, {others} are not; {pushes} pushed, {slid} slid, {kept} were kept");
        println!("free bodies differ by at most {free:?}");
        let parts = [0.5, 0.9, 0.98];
        let [velocity, spin, center] = touching.each_mut().map(|all| parts.map(|part| below(all, part)));
        println!("of {} others, parts differ by {velocity:?}, {spin:?}, {center:?}", touching[0].len());
        let held = parts.map(|part| below(held, part));
        println!("friction held {held:?}");

        assert!(*same > *others * 3, "too many contacts are others");
        assert!(touching[0].len() > 300 && *pushes > 300 && *slid > 100, "nothing happened");
        assert!(free[0] < 1e-4 && free[1] < 1e-3 && free[2] < 1e-5, "{free:?}");
        assert!(velocity[0] < 1e-6 && velocity[1] < 2e-4 && velocity[2] < 1e-3, "{velocity:?}");
        assert!(spin[0] < 1e-5 && spin[1] < 1e-3 && spin[2] < 1e-2, "{spin:?}");
        assert!(center[0] < 1e-6 && center[1] < 1e-5 && center[2] < 3e-5, "{center:?}");
        assert!(held[0] < 1e-3 && held[1] < 0.02, "{held:?}");
    }
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn solid_bodies_push_each_other_as_in_the_game() {
    let game = game();
    let movers = samples(&game, 29, Kind::Solid);
    compare(&game, &Scene { floors: &[], movers: &movers, count: 8 }).check();
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn solid_bodies_hit_meshes_as_in_the_game() {
    let game = game();
    let [floors, movers] = [Kind::Mesh, Kind::Solid].map(|kind| samples(&game, 29, kind));
    compare(&game, &Scene { floors: &floors, movers: &movers, count: 5 }).check();
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn compounds_push_each_other_as_in_the_game() {
    let game = game();
    let movers = samples(&game, 29, Kind::Compound);
    compare(&game, &Scene { floors: &[], movers: &movers, count: 6 }).check();
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn compounds_hit_meshes_as_in_the_game() {
    let game = game();
    let [floors, movers] = [Kind::Mesh, Kind::Compound].map(|kind| samples(&game, 29, kind));
    compare(&game, &Scene { floors: &floors, movers: &movers, count: 4 }).check();
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn capsules_push_each_other_as_in_the_game() {
    let game = game();
    let mut movers = samples(&game, 5, Kind::Solid);
    movers.retain(is_capsule);
    let differences = compare(&game, &Scene { floors: &[], movers: &movers, count: 24 });
    println!("{} of them touch along a line", differences.along_lines);
    assert!(differences.along_lines > 20);
    differences.check();
}

/// Without a contact, the original has one order of additions, and no fast division matters.
#[test]
#[ignore = "needs the game's executable and its archives"]
fn what_flies_has_the_same_speed_to_the_last_bit() {
    /// What is slower is calmed, with a fast root.
    const CALMED: f32 = 0.2;

    let game = game();
    let movers = samples(&game, 29, Kind::Solid);
    let mut random = Random::new(7);
    let mut count = 0;
    for sample in &movers {
        let mut both = worlds::both(&game);
        both.add(sample, Pose { position: Vec3::ZERO, rotation: any_turn(&mut random) });
        // Some are faster than they may be: 104 meters and 32 radians a second for most.
        let fast = if random.below(4) == 0 { 40.0 } else { 1.0 };
        both.set_speed(0, any_vector(&mut random) * 4.0 * fast, any_vector(&mut random) * 3.0);
        worlds::follow(&mut both);
        for _ in 0..30 {
            worlds::step(&mut both);
            let [ours, theirs] = worlds::states(&both, both.body(0));
            let turned = ours.axes.dot(theirs.axes).abs();
            assert!(ours.center.abs_diff_eq(theirs.center, 1e-6) && turned > 1.0 - 1e-6, "{ours:?} {theirs:?}");
            if theirs.velocity.length() > CALMED && theirs.velocity.length() < 100.0 {
                count += 1;
                assert_eq!((ours.velocity, ours.spin), (theirs.velocity, theirs.spin));
                assert_eq!((ours.last_velocity, ours.last_spin), (theirs.last_velocity, theirs.last_spin));
            }
            worlds::follow(&mut both);
        }
    }
    assert!(count > 1000, "{count}");
}
