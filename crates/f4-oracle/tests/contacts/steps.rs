//! Bodies of the owner's meshes that the test moves through each other.

use std::{
    array,
    collections::{BTreeMap, BTreeSet},
};

use f4_core::{maths::Transform, random::Random};
use f4_formats::{
    archive::Archive,
    nif::{Block, Nif},
};
use f4_oracle::{
    data,
    game::{Game, game},
};
use f4_physics::{
    BodyKey, Change, Engine, Layers, METER, Motion, Physics, Pose, Shape, SystemKey, Velocity,
    engine::{
        Space,
        contact::{Found, solid::Corners},
        grid::Box16,
    },
};
use f4_scene::collision;
use glam::{Mat3, Quat, Vec3};
use slotmap::Key;

use crate::{
    original::{Collision, Number, World},
    sides, theirs,
};

/// A mesh's bodies for both worlds.
struct Sample {
    ours: f4_physics::System,
    theirs: Collision,
    /// The corners of sides by the places of the bodies.
    corners: BTreeMap<usize, Vec<Corners>>,
}

/// What kinds of shapes a test takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Solid,
}

fn samples(game: &Game, every: usize, kind: Kind) -> Vec<Sample> {
    let archive = Archive::open(data::folder().join("Fallout4 - Meshes.ba2")).unwrap();
    let is_mesh = |entry: &&f4_formats::archive::Entry| data::path_of(entry).to_ascii_lowercase().ends_with(".nif");
    let mut samples = Vec::new();
    for entry in archive.entries().iter().filter(is_mesh).step_by(every) {
        // Some are of newer versions, which the game does not read either.
        let Ok(mesh) = Nif::read(&archive.read(entry).unwrap()) else { continue };
        for block in &mesh.blocks {
            let Block::BhkPhysicsSystem(system) = block else { continue };
            let ours = collision::system(&system.data).unwrap();
            let is_solid = |body: &f4_physics::Body| !matches!(*body.shape, Shape::Mesh(_) | Shape::Compound(_));
            let fits = match kind {
                Kind::Solid => ours.bodies.len() == 1 && ours.bodies.iter().all(is_solid),
            };
            if fits && ours.bodies.iter().any(|body| body.motion == Motion::Dynamic) {
                samples.push(Sample {
                    ours,
                    theirs: Collision::load(game, &system.data),
                    corners: sides::of_bodies(&system.data),
                });
            }
        }
    }
    samples
}

/// Both worlds, with the same bodies.
struct Both<'a> {
    ours: Engine,
    theirs: World<'a>,
    systems: Vec<SystemKey>,
}

fn number(key: BodyKey) -> Number {
    key.data().as_ffi() as u32
}

fn any_vector(random: &mut Random) -> Vec3 {
    Vec3::from_array(array::from_fn(|_| random.signed_unit()))
}

impl<'a> Both<'a> {
    fn new(game: &'a Game) -> Self {
        let space = Space { size: 2000.0 * METER, ..Space::EXTERIOR };
        // Bodies without a group collide with everything.
        let layers = Layers { collides: [u64::MAX; 64], triggers: 0 };
        Self { ours: Engine::new(layers, space), theirs: theirs::world(game), systems: Vec::new() }
    }

    fn add(&mut self, sample: &Sample, pose: Pose) {
        let place = Transform { rotation: Mat3::from_quat(pose.rotation), translation: pose.position, scale: 1.0 };
        for (&body, corners) in &sample.corners {
            self.ours.contacts_mut().know_corners(&sample.ours.bodies[body].shape, corners.clone());
        }
        self.systems.push(self.ours.add(&sample.ours, &place));
        self.theirs.add(sample.theirs, pose, false);
    }

    fn bodies(&self) -> Vec<BodyKey> {
        self.systems.iter().flat_map(|system| self.ours.bodies(*system)).copied().collect()
    }

    fn set_speed(&mut self, body: BodyKey, velocity: Vec3, spin: Vec3) {
        self.ours.change(body, Change::Velocity(Velocity { linear: velocity * METER, angular: spin }));
        self.theirs.set_speed(number(body), velocity, spin);
    }

    /// Lets time pass in both, and returns what was found.
    fn step(&mut self) -> (Vec<Found>, Vec<theirs::Contact>) {
        self.ours.begin_step(theirs::SECONDS, &mut Vec::new());
        let found = self.ours.contacts().found().to_vec();
        self.ours.go(|motion| motion.go(theirs::SECONDS));
        self.ours.finish();
        (found, theirs::step(&mut self.theirs))
    }
}

/// How often something happened.
#[derive(Debug, Default)]
struct Counts {
    steps: usize,
    pairs: usize,
    close_pairs: usize,
    both: usize,
    only_ours: usize,
    only_theirs: usize,
    kept: usize,
    other_points: usize,
    normals: Vec<f32>,
    positions: Vec<f32>,
    distances: Vec<f32>,
}

fn worst(numbers: &mut [f32]) -> [f32; 4] {
    numbers.sort_by(f32::total_cmp);
    [0.5, 0.99, 0.999, 1.0].map(|part| {
        numbers.get(((numbers.len() as f32 * part) as usize).min(numbers.len().max(1) - 1)).copied().unwrap_or(0.0)
    })
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn solid_bodies_touch_at_the_same_points() {
    let mut game = game();
    let samples = samples(&game, 29, Kind::Solid);
    println!("{} samples", samples.len());
    let mut counts = Counts::default();
    theirs::without_solver(&mut game, |game| {
        let mut random = Random::new(11);
        for _ in 0..60 {
            let mut both = Both::new(game);
            for _ in 0..8 {
                let sample = &samples[random.below(samples.len() as u32) as usize];
                let position = any_vector(&mut random) * 0.7 * METER;
                both.add(sample, Pose { position, rotation: Quat::from_scaled_axis(any_vector(&mut random) * 3.0) });
            }
            for _ in 0..20 {
                for body in both.bodies() {
                    if random.below(4) == 0 {
                        both.set_speed(body, any_vector(&mut random) * 2.0, any_vector(&mut random) * 3.0);
                    }
                }
                let (ours, theirs) = both.step();
                compare(&both, &ours, &theirs, &mut counts);
            }
        }
    });
    let Counts { normals, positions, distances, .. } = &mut counts;
    println!("normals {:?} positions {:?} distances {:?}", worst(normals), worst(positions), worst(distances));
    (counts.normals, counts.positions, counts.distances) = Default::default();
    println!("{counts:?}");
}

/// How far two boxes are apart in cells of the grid, or how many they have in common as a negative number.
fn cells_apart(one: &Box16, other: &Box16) -> i32 {
    let apart = |axis: usize| {
        let gap = |low: u16, high: u16| i32::from(low) - i32::from(high);
        gap(one.min[axis], other.max[axis]).max(gap(other.min[axis], one.max[axis]))
    };
    (0..3).map(apart).max().unwrap()
}

/// Points without those that are at the place of another one.
fn places(points: impl Iterator<Item = Vec3>) -> Vec<Vec3> {
    let mut places: Vec<Vec3> = Vec::new();
    for point in points {
        if places.iter().all(|place| place.distance(point) > 1e-3) {
            places.push(point);
        }
    }
    places
}

fn compare(both: &Both, ours: &[Found], theirs: &[theirs::Contact], counts: &mut Counts) {
    counts.steps += 1;
    let known: BTreeSet<_> = both.ours.contacts().pairs().map(|pair| pair.map(number)).collect();
    let wanted: BTreeSet<_> = theirs::pairs(&both.theirs).iter().map(|pair| pair.bodies).collect();
    for pair in known.symmetric_difference(&wanted) {
        // The step has moved them since.
        let bounds = |body: Number| {
            let key = both.bodies().into_iter().find(|key| number(*key) == body).unwrap();
            both.ours.details(key).unwrap().last_bounds
        };
        let apart = cells_apart(&bounds(pair[0]), &bounds(pair[1]));
        assert!(
            apart.abs() <= 2,
            "step {}: {pair:?} are {apart} cells apart, and only one world has the pair",
            counts.steps
        );
        counts.close_pairs += 1;
    }
    counts.pairs += known.intersection(&wanted).count();
    let found: BTreeMap<_, _> = ours.iter().map(|found| (found.bodies.map(number), found)).collect();
    counts.kept += ours.iter().filter(|found| found.is_kept).count();
    for contact in theirs {
        let Some(own) = found.get(&contact.bodies) else {
            counts.only_theirs += 1;
            println!("step {}: only theirs {contact:?}", counts.steps);
            continue;
        };
        counts.both += 1;
        let normal = own.contact.normal.distance(contact.normal);
        counts.normals.push(normal);
        let (own_places, their_places) = (
            places(own.contact.points().iter().map(|point| point.position)),
            places(contact.positions.iter().copied()),
        );
        let apart =
            |position: &Vec3| own_places.iter().map(|place| place.distance(*position)).fold(f32::INFINITY, f32::min);
        let worst = their_places.iter().map(apart).fold(0.0, f32::max);
        if own_places.len() != their_places.len() || worst > 0.01 {
            counts.other_points += 1;
            if counts.other_points < 12 {
                println!(
                    "step {} {:?} normals {normal}: kept {} new {:?}\n  ours {:?}\n  theirs {:?}\n {:?}",
                    counts.steps,
                    contact.bodies,
                    own.is_kept,
                    (own.contact.is_new, own.contact.is_new_side, contact.is_new, contact.is_new_side),
                    own.contact.points(),
                    contact.positions,
                    contact.distances
                );
            }
            continue;
        }
        counts.positions.push(worst);
        counts
            .distances
            .push((own.contact.distance() - contact.distances.iter().copied().fold(f32::INFINITY, f32::min)).abs());
    }
    for (bodies, found) in found
        .iter()
        .filter(|(bodies, found)| !found.is_kept && !theirs.iter().any(|contact| contact.bodies == **bodies))
    {
        counts.only_ours += 1;
        if counts.only_ours < 8 {
            println!("step {} only ours {bodies:?} {found:?}", counts.steps);
        }
    }
}
