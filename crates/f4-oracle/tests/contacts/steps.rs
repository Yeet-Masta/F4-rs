//! Bodies of the owner's meshes that the test moves through each other.

use std::{
    array,
    collections::{BTreeMap, BTreeSet},
    ops::Deref,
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
        contact::{Found, Point, PointMemory},
        grid::Box16,
    },
};
use f4_scene::collision;
use glam::{Mat3, Quat, Vec3};
use slotmap::Key;

use crate::{
    files::{self, Known},
    original::{Collision, Number, World},
    theirs,
};

/// A mesh's bodies for both worlds.
struct Sample {
    ours: f4_physics::System,
    theirs: Collision,
    /// What the file says besides that.
    known: Known,
}

/// What kinds of shapes a test takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Solid,
    Mesh,
    Compound,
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
            let [body] = &ours.bodies[..] else { continue };
            let fits = match kind {
                Kind::Solid => is_solid(body) && body.motion == Motion::Dynamic,
                Kind::Mesh => matches!(*body.shape, Shape::Mesh(_)),
                Kind::Compound => matches!(*body.shape, Shape::Compound(_)) && body.motion == Motion::Dynamic,
            };
            if fits {
                samples.push(Sample {
                    ours,
                    theirs: Collision::load(game, &system.data),
                    known: Known::read(&system.data),
                });
            }
        }
    }
    samples
}

/// Both worlds, with the same bodies.
struct Both<'a> {
    /// What was added, in the order of the bodies, as each has one.
    samples: Vec<&'a Sample>,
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
        Self { ours: Engine::new(layers, space), theirs: theirs::world(game), systems: Vec::new(), samples: Vec::new() }
    }

    fn add(&mut self, sample: &'a Sample, pose: Pose) {
        let place = Transform { rotation: Mat3::from_quat(pose.rotation), translation: pose.position, scale: 1.0 };
        for (&place, corners) in sample.known.corners() {
            self.ours.contacts_mut().know_corners(files::shape(&sample.ours, place), corners.clone());
        }
        for (&place, seams) in sample.known.seams() {
            self.ours.contacts_mut().know_seams(files::shape(&sample.ours, place), seams.clone());
        }
        self.systems.push(self.ours.add(&sample.ours, &place));
        self.theirs.add(sample.theirs, pose, false);
        self.samples.push(sample);
    }

    /// The numbers that the game has for the pieces of a contact.
    fn pieces(&self, found: &Found) -> [u32; 2] {
        // The first body is the world itself.
        array::from_fn(|at| self.samples[number(found.bodies[at]) as usize - 1].known.number(0, found.pieces[at]))
    }

    fn bodies(&self) -> Vec<BodyKey> {
        self.systems.iter().flat_map(|system| self.ours.bodies(*system)).copied().collect()
    }

    fn set_speed(&mut self, body: BodyKey, velocity: Vec3, spin: Vec3) {
        self.ours.change(body, Change::Velocity(Velocity { linear: velocity * METER, angular: spin }));
        self.theirs.set_speed(number(body), velocity, spin);
    }

    /// Lets time pass in both, and returns what was found.
    fn step(&mut self) -> (Vec<Own>, Vec<theirs::Contact>) {
        self.ours.begin_step(theirs::SECONDS, &mut Vec::new());
        let contacts = self.ours.contacts_mut();
        let found: Vec<_> =
            contacts.found().iter().map(|found| Own { found: *found, memory: contacts.memory(found).to_vec() }).collect();
        for Own { found, .. } in found.iter().filter(|own| !own.found.is_kept) {
            let new = |point: &Point| {
                let [impulse, offset, last] = theirs::memory_at(point.position);
                PointMemory { impulse, offset, last }
            };
            let points: Vec<_> = found.contact.points().iter().map(new).collect();
            contacts.remember(found, &points, false);
        }
        self.ours.go(|motion| motion.go(theirs::SECONDS));
        self.ours.finish();
        (found, theirs::step(&mut self.theirs))
    }
}

/// A contact of our engine, with what was remembered of its points.
#[derive(Clone, Debug)]
struct Own {
    found: Found,
    memory: Vec<PointMemory>,
}

impl Deref for Own {
    type Target = Found;

    fn deref(&self) -> &Found {
        &self.found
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
    only_theirs_new: usize,
    only_ours_new: usize,
    kept: usize,
    /// Contacts that only one world took over from the step before.
    only_ours_kept: usize,
    only_theirs_kept: usize,
    other_points: usize,
    normals: Vec<f32>,
    positions: Vec<f32>,
    distances: Vec<f32>,
    /// How far what was remembered of points differs.
    memories: [Vec<f32>; 3],
    other_order: usize,
    /// Contacts that come after one that they come before in the other world.
    misplaced: usize,
}

fn worst(numbers: &mut [f32]) -> [f32; 4] {
    numbers.sort_by(f32::total_cmp);
    [0.5, 0.99, 0.999, 1.0].map(|part| {
        numbers.get(((numbers.len() as f32 * part) as usize).min(numbers.len().max(1) - 1)).copied().unwrap_or(0.0)
    })
}

/// Bodies that are in one world together.
struct Scene<'a> {
    /// What does not move, at the middle of the world.
    floors: &'a [Sample],
    /// What the test moves about.
    movers: &'a [Sample],
    /// How many there are of them.
    count: usize,
    worlds: usize,
    steps: usize,
}

/// A place at the surface of a body that is at the middle of the world, in meters.
fn on_surface(shape: &Shape, random: &mut Random) -> Vec3 {
    match shape {
        Shape::Mesh(mesh) => {
            let triangle = mesh.triangles[random.below(mesh.triangles.len() as u32) as usize];
            triangle.corners.map(|corner| mesh.points[corner as usize]).iter().sum::<Vec3>() / 3.0 / METER
        }
        _ => Vec3::ZERO,
    }
}

fn compare_scenes(game: &mut Game, scene: &Scene) -> Counts {
    let mut counts = Counts::default();
    theirs::without_solver(game, |game| {
        let mut random = Random::new(11);
        for _ in 0..scene.worlds {
            let mut both = Both::new(game);
            let floor = (!scene.floors.is_empty())
                .then(|| &scene.floors[random.below(scene.floors.len() as u32) as usize]);
            let turn = Quat::from_scaled_axis(any_vector(&mut random) * 3.0);
            let mut middle = Vec3::ZERO;
            if let Some(floor) = floor {
                both.add(floor, Pose { position: Vec3::ZERO, rotation: turn });
                middle = turn * on_surface(&floor.ours.bodies[0].shape, &mut random) * METER;
            }
            for _ in 0..scene.count {
                let sample = &scene.movers[random.below(scene.movers.len() as u32) as usize];
                let position = middle + any_vector(&mut random) * 0.7 * METER;
                both.add(sample, Pose { position, rotation: Quat::from_scaled_axis(any_vector(&mut random) * 3.0) });
            }
            for _ in 0..scene.steps {
                for body in both.bodies().into_iter().skip(usize::from(floor.is_some())) {
                    if random.below(4) == 0 {
                        both.set_speed(body, any_vector(&mut random) * 2.0, any_vector(&mut random) * 3.0);
                    }
                }
                let (ours, theirs) = both.step();
                compare(&both, &ours, &theirs, &mut counts);
            }
        }
    });
    let Counts { normals, positions, distances, memories, .. } = &mut counts;
    println!("memories {:?}", memories.each_mut().map(|memory| worst(memory)));
    counts.memories = Default::default();
    let Counts { normals, positions, distances, .. } = &mut counts;
    println!("normals {:?} positions {:?} distances {:?}", worst(normals), worst(positions), worst(distances));
    (counts.normals, counts.positions, counts.distances) = Default::default();
    println!("{counts:?}");
    counts
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn solid_bodies_touch_at_the_same_points() {
    let mut game = game();
    let samples = samples(&game, 29, Kind::Solid);
    compare_scenes(&mut game, &Scene { floors: &[], movers: &samples, count: 8, worlds: 60, steps: 20 });
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn solid_bodies_touch_meshes_at_the_same_points() {
    let mut game = game();
    let [floors, movers] = [Kind::Mesh, Kind::Solid].map(|kind| samples(&game, 29, kind));
    compare_scenes(&mut game, &Scene { floors: &floors, movers: &movers, count: 5, worlds: 60, steps: 20 });
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn compounds_touch_at_the_same_points() {
    let mut game = game();
    let movers = samples(&game, 29, Kind::Compound);
    compare_scenes(&mut game, &Scene { floors: &[], movers: &movers, count: 6, worlds: 60, steps: 20 });
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn compounds_touch_meshes_at_the_same_points() {
    let mut game = game();
    let [floors, movers] = [Kind::Mesh, Kind::Compound].map(|kind| samples(&game, 29, kind));
    compare_scenes(&mut game, &Scene { floors: &floors, movers: &movers, count: 4, worlds: 60, steps: 20 });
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

fn compare(both: &Both, ours: &[Own], theirs: &[theirs::Contact], counts: &mut Counts) {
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
            "step {}: {pair:?} are {apart} cells apart, and only one world has the pair: ours {} {:?}",
            counts.steps, known.contains(pair), theirs::pairs(&both.theirs)
        );
        counts.close_pairs += 1;
    }
    counts.pairs += known.intersection(&wanted).count();
    counts.kept += ours.iter().filter(|found| found.is_kept).count();
    let mut left: Vec<&Own> = ours.iter().collect();
    let mut last = [0; 2];
    for contact in theirs {
        let same = |found: &&Own| found.bodies.map(number) == contact.bodies && both.pieces(found) == contact.pieces;
        let best = left.iter().position(same);
        let Some(best) = best else {
            if ours.iter().any(|found| found.is_kept && found.bodies.map(number) == contact.bodies) {
                counts.only_ours_kept += 1;
                continue;
            }
            counts.only_theirs += 1;
            counts.only_theirs_new += usize::from(contact.is_new);
            if counts.only_theirs < 0 {
                println!("step {}: only theirs {contact:?}", counts.steps);
            }
            continue;
        };
        let own = left.remove(best);
        if own.is_kept {
            counts.only_ours_kept += 1;
            continue;
        }
        counts.both += 1;
        let place = ours.iter().position(|other| std::ptr::eq(other, own)).unwrap();
        // The solver takes those with fixed bodies after the others.
        let last = &mut last[usize::from(own.is_fixed)];
        counts.misplaced += usize::from(place < *last);
        *last = place;
        let normal = own.contact.normal.distance(contact.normal);
        counts.normals.push(normal);
        let own_places = places(own.contact.points().iter().map(|point| point.position));
        let their_places = places(contact.positions.iter().copied());
        let apart =
            |position: &Vec3| own_places.iter().map(|place| place.distance(*position)).fold(f32::INFINITY, f32::min);
        let worst = their_places.iter().map(apart).fold(0.0, f32::max);
        if own_places.len() != their_places.len() || worst > 0.01 {
            counts.other_points += 1;
            if counts.other_points < 8 {
                println!(
                    "step {} {:?} {:?} {:x?} normals {normal}: kept {} new {:?} plate {:?} {:?}\n  ours {:?}\n  theirs {:?}\n {:?}",
                    counts.steps,
                    contact.bodies, own.pieces, contact.pieces,
                    own.is_kept,
                    (own.contact.is_new, own.contact.is_new_side, contact.is_new, contact.is_new_side), own.contact.plate, contact.plate_corners,
                    own.contact.points(),
                    contact.positions,
                    contact.distances
                );
            }
            continue;
        }
        counts.positions.push(worst);
        let is_near = |(point, position): (&Point, &Vec3)| point.position.distance(*position) < 1e-3;
        if own.contact.points().len() != contact.positions.len()
            || !own.contact.points().iter().zip(&contact.positions).all(is_near)
        {
            counts.other_order += 1;
            if counts.other_order < 400 {
                println!("ORDER step {} new {} {} count {}/{} theirs by ours {:?}", counts.steps, own.contact.is_new, own.contact.is_new_side, own.contact.points().len(), contact.positions.len(),
                    own.contact.points().iter().map(|p| contact.positions.iter().position(|q| q.distance(p.position) < 1e-3)).collect::<Vec<_>>());
            }
        } else {
            for (own, memory) in own.memory.iter().zip(&contact.memory) {
                for (kind, own) in [own.impulse, own.offset, own.last].into_iter().enumerate() {
                    counts.memories[kind].push((own - memory[kind]).abs());
                    if (own - memory[kind]).abs() > 1e-3 && counts.memories[kind].len() % 7 == 0 { println!("MEM kind {kind} step {} new {} {} {}/{} {:?} {:?}", counts.steps, contact.is_new, contact.is_new_side, own_places.len(), contact.positions.len(), own, memory[kind]); }
                }
            }
        }
        counts
            .distances
            .push((own.contact.distance() - contact.distances.iter().copied().fold(f32::INFINITY, f32::min)).abs());
    }
    for found in left.iter().filter(|found| !found.is_kept) {
        if theirs.iter().all(|contact| contact.bodies != found.bodies.map(number)) {
            counts.only_theirs_kept += 1;
            continue;
        }
        counts.only_ours += 1;
        counts.only_ours_new += usize::from(found.contact.is_new);
        if counts.only_ours < 6 {
            println!("step {} only ours {found:?}", counts.steps);
        }
    }
}
