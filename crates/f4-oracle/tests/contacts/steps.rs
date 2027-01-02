//! Bodies of the owner's meshes that the test moves through each other.

use std::{
    collections::{BTreeMap, BTreeSet},
    ptr,
    time::{Duration, Instant},
};

use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_physics::{METER, Pose, Shape, engine::grid::Box16};
use glam::Vec3;

use crate::{
    both::{Both, Kind, Own, Sample, any_turn, any_vector, number, samples},
    original::Number,
    theirs,
};

/// Bodies that are in one world together.
struct Scene<'a> {
    /// What the test does not move, in the middle of the world.
    floors: &'a [Sample],
    /// What it moves about.
    movers: &'a [Sample],
    /// How many there are of them.
    count: usize,
    worlds: usize,
}

/// How often something happened.
#[derive(Debug, Default)]
struct Counts {
    steps: usize,
    pairs: usize,
    /// Pairs that only one world has.
    close_pairs: usize,
    /// Pairs with something stretched that only the game has, as its boxes around that are larger.
    loose_pairs: usize,
    both: usize,
    only_ours: usize,
    only_theirs: usize,
    /// Contacts that only one world took over from the step before, while the other one worked them out anew.
    kept_by_one: usize,
    kept: usize,
    /// Contacts with points at other places.
    other_points: usize,
    /// Contacts that come after one that they come before in the other world.
    misplaced: usize,
    /// Contacts with the same points in another order.
    other_order: usize,
    /// Contacts that one world takes for new, or for one on other sides, and the other one does not.
    new_in_one: usize,
    differences: Differences,
}

/// How far contacts differ that both worlds have.
#[derive(Debug, Default)]
struct Differences {
    normals: Vec<f32>,
    /// In meters.
    positions: Vec<f32>,
    /// In meters.
    distances: Vec<f32>,
    /// Of what was remembered of their points.
    memories: [Vec<f32>; 3],
}

/// What may differ, as parts of all contacts.
struct Limits {
    /// Found by one world only, or kept by one only.
    by_one: f32,
    other_points: f32,
    other_order: f32,
}

/// A place at the surface of something that is in the middle of the world, in units of the game.
fn on_surface(shape: &Shape, random: &mut Random) -> Vec3 {
    if let Shape::Convex { points, .. } = shape {
        let [one, other] = [(); 2].map(|()| points[random.below(points.len() as u32) as usize]);
        return (one + other) * 0.5;
    }
    let Shape::Mesh(mesh) = shape else { return Vec3::ZERO };
    if mesh.triangles.is_empty() {
        // Some have only solid pieces.
        return Vec3::ZERO;
    }
    let triangle = mesh.triangles[random.below(mesh.triangles.len() as u32) as usize];
    triangle.corners.map(|corner| mesh.points[corner as usize]).iter().sum::<Vec3>() / 3.0
}

/// Moves bodies about at random in both worlds, and counts what is the same in each step.
fn compare_scenes(game: &mut Game, scene: &Scene) -> Counts {
    const STEPS: usize = 20;
    /// How far from each other bodies start at most along each axis, in meters.
    const SPREAD: f32 = 0.7;

    let mut counts = Counts::default();
    theirs::without_solver(game, |game| {
        let mut random = Random::new(11);
        for _ in 0..scene.worlds {
            let mut both = Both::new(game);
            let mut middle = Vec3::ZERO;
            if !scene.floors.is_empty() {
                let floor = &scene.floors[random.below(scene.floors.len() as u32) as usize];
                let rotation = any_turn(&mut random);
                both.add(floor, Pose { position: Vec3::ZERO, rotation });
                middle = rotation * on_surface(&floor.ours.bodies[0].shape, &mut random);
            }
            let first = usize::from(!scene.floors.is_empty());
            for _ in 0..scene.count {
                let sample = &scene.movers[random.below(scene.movers.len() as u32) as usize];
                let position = middle + any_vector(&mut random) * SPREAD * METER;
                both.add(sample, Pose { position, rotation: any_turn(&mut random) });
            }
            for _ in 0..STEPS {
                for index in first..first + scene.count {
                    if random.below(40) == 0 {
                        both.hide_or_show(index);
                    } else if !both.is_hidden(index) && random.below(4) == 0 {
                        both.set_speed(index, any_vector(&mut random) * 2.0, any_vector(&mut random) * 3.0);
                    }
                }
                let (ours, theirs, _) = both.step();
                compare_pairs(&both, &mut counts);
                compare_contacts(&both, &ours, &theirs, &mut counts);
            }
        }
    });
    counts
}

/// How far two boxes are apart in cells of the grid, or how many they have in common as a negative number.
fn cells_apart(one: &Box16, other: &Box16) -> i32 {
    let apart = |axis: usize| {
        let gap = |low: u16, high: u16| i32::from(low) - i32::from(high);
        gap(one.min[axis], other.max[axis]).max(gap(other.min[axis], one.max[axis]))
    };
    (0..3).map(apart).max().unwrap()
}

/// Compares which bodies are near each other, and which of both is the first.
fn compare_pairs(both: &Both, counts: &mut Counts) {
    counts.steps += 1;
    let own: BTreeSet<_> = both.ours.contacts().pairs().map(|pair| pair.map(number)).collect();
    let wanted: BTreeSet<_> = theirs::pairs(&both.theirs).into_iter().collect();
    for pair in own.symmetric_difference(&wanted) {
        // The game takes a box around the solid as it is without its rotation, and then one around that box.
        if both.is_stretched(pair[0]) && wanted.contains(pair) {
            counts.loose_pairs += 1;
            continue;
        }
        // Boxes that are beside each other in the grid can be rounded to other cells.
        let bounds = |body: Number| both.ours.details(both.body(body as usize - 1)).unwrap().last_bounds;
        let apart = cells_apart(&bounds(pair[0]), &bounds(pair[1]));
        assert!(
            apart.abs() <= 2,
            "step {}: {pair:?} are {apart} cells apart, and only one world has the pair",
            counts.steps
        );
        counts.close_pairs += 1;
    }
    counts.pairs += own.intersection(&wanted).count();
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

fn compare_contacts(both: &Both, ours: &[Own], theirs: &[theirs::Contact], counts: &mut Counts) {
    counts.kept += ours.iter().filter(|own| own.found.is_kept).count();
    let mut left: Vec<&Own> = ours.iter().collect();
    let mut last = BTreeMap::new();
    for contact in theirs {
        let same =
            |own: &&Own| own.found.bodies.map(number) == contact.bodies && both.pieces(&own.found) == contact.pieces;
        let Some(own) = left.iter().position(same).map(|at| left.remove(at)) else {
            let keeps = |own: &Own| own.found.is_kept && own.found.bodies.map(number) == contact.bodies;
            *(if ours.iter().any(keeps) { &mut counts.kept_by_one } else { &mut counts.only_theirs }) += 1;
            continue;
        };
        if own.found.is_kept {
            counts.kept_by_one += 1;
            continue;
        }
        counts.both += 1;
        // The solver takes those with fixed bodies after the others, goes by the cells of the bodies, and takes new pairs
        // after known ones. This world has a single thread, and with that, the game finds all in one go.
        let kind = (own.found.is_fixed, own.found.link, !both.had_pair(contact.bodies));
        let last = last.entry(kind).or_insert(0);
        let place = ours.iter().position(|other| ptr::eq(other, own)).unwrap();
        counts.misplaced += usize::from(place < *last);
        *last = place;
        compare_contact(own, contact, counts);
    }
    for own in left.iter().filter(|own| !own.found.is_kept) {
        // The game gives nothing to the solver that it keeps.
        let keeps = theirs.iter().all(|contact| contact.bodies != own.found.bodies.map(number));
        *(if keeps { &mut counts.kept_by_one } else { &mut counts.only_ours }) += 1;
    }
}

fn compare_contact(own: &Own, wanted: &theirs::Contact, counts: &mut Counts) {
    let (contact, differences) = (&own.found.contact, &mut counts.differences);
    // The game has both in 16 bits.
    assert!((own.found.grip.friction - wanted.friction).abs() < 1e-3, "{own:?} {wanted:?}");
    assert!((own.found.grip.bounce - wanted.bounce).abs() < 1e-3, "{own:?} {wanted:?}");
    assert_eq!(contact.plate.map_or(0, |plate| plate.corners.into()), wanted.plate_corners, "{own:?} {wanted:?}");
    // The game leaves anything there if the second one is no triangle.
    let is_same = contact.plate.is_none_or(|plate| plate.normal.distance(wanted.plate_normal) < 1e-3);
    assert!(is_same, "{own:?} {wanted:?}");

    let news = [contact.is_new, contact.is_new_side];
    counts.new_in_one += usize::from(news != [wanted.is_new, wanted.is_new_side]);
    differences.normals.push(contact.normal.distance(wanted.normal));
    let positions = || contact.points().iter().map(|point| point.position);
    let (own_places, their_places) = (places(positions()), places(wanted.positions.iter().copied()));
    let apart = |wanted: &Vec3| own_places.iter().map(|own| own.distance(*wanted)).fold(f32::INFINITY, f32::min);
    let farthest = their_places.iter().map(apart).fold(0.0, f32::max);
    if own_places.len() != their_places.len() || farthest > 0.01 {
        counts.other_points += 1;
        return;
    }
    differences.positions.push(farthest);
    let nearest = wanted.distances.iter().copied().fold(f32::INFINITY, f32::min);
    differences.distances.push((contact.distance() - nearest).abs());
    let is_same_order = contact.points().len() == wanted.positions.len()
        && positions().zip(&wanted.positions).all(|(own, wanted)| own.distance(*wanted) < 1e-3);
    if !is_same_order {
        counts.other_order += 1;
        return;
    }
    for (own, wanted) in own.memory.iter().zip(&wanted.memory) {
        let own = [own.impulse, own.offset, own.last];
        for ((differences, own), wanted) in differences.memories.iter_mut().zip(own).zip(wanted) {
            differences.push((own - wanted).abs());
        }
    }
}

/// How large the difference is that so many parts of all are below.
fn below(differences: &mut [f32], part: f32) -> f32 {
    differences.sort_by(f32::total_cmp);
    differences[((differences.len() as f32 * part) as usize).min(differences.len() - 1)]
}

impl Counts {
    /// Stops if more differs than is known to do.
    ///
    /// Both worlds round differently. So now and then, one of them takes another side, other points that are as near, or
    /// keeps what was there for another step, and then it goes on from there.
    fn check(mut self, limits: &Limits) {
        let summary = format!("{} pairs, {self:.0?}", self.pairs);
        let summary = summary.split("differences").next().unwrap();
        println!("{summary}");
        let Differences { normals, positions, distances, memories } = &mut self.differences;
        let [often, mostly] = [0.5, 0.98].map(|part| {
            let [impulses, offsets, last] = memories.each_mut().map(|all| below(all, part));
            let memory = impulses.max(offsets).max(last);
            [below(normals, part), below(positions, part), below(distances, part), memory]
        });
        println!("half of all differ by less than {often:?}, and most by less than {mostly:?}");

        assert!(self.close_pairs * 200 < self.pairs, "{summary}");
        assert!(self.kept > 0, "{summary}");
        assert_eq!(self.misplaced, 0, "{summary}");
        let part = |count: usize| count as f32 / self.both as f32;
        assert!(part(self.only_ours + self.only_theirs + self.kept_by_one) < limits.by_one, "{summary}");
        assert!(part(self.new_in_one) < limits.other_points, "{summary}");
        assert!(part(self.other_points) < limits.other_points, "{summary}");
        assert!(part(self.other_order) < limits.other_order, "{summary}");
        assert!(often.iter().all(|&difference| difference < 3e-6), "{often:?}");
        assert!(mostly[..3].iter().all(|&difference| difference < 5e-4), "{mostly:?}");
        assert!(mostly[3] < 0.05, "{mostly:?}");
    }
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn solid_bodies_touch_at_the_same_points() {
    let mut game = game();
    let movers = samples(&game, 29, Kind::Solid);
    let counts = compare_scenes(&mut game, &Scene { floors: &[], movers: &movers, count: 8, worlds: 60 });
    counts.check(&Limits { by_one: 0.01, other_points: 0.02, other_order: 0.07 });
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn solid_bodies_touch_meshes_at_the_same_points() {
    let mut game = game();
    let [floors, movers] = [Kind::Mesh, Kind::Solid].map(|kind| samples(&game, 29, kind));
    let counts = compare_scenes(&mut game, &Scene { floors: &floors, movers: &movers, count: 5, worlds: 60 });
    counts.check(&Limits { by_one: 0.02, other_points: 0.02, other_order: 0.05 });
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn compounds_touch_at_the_same_points() {
    let mut game = game();
    let movers = samples(&game, 29, Kind::Compound);
    let counts = compare_scenes(&mut game, &Scene { floors: &[], movers: &movers, count: 6, worlds: 60 });
    counts.check(&Limits { by_one: 0.02, other_points: 0.025, other_order: 0.08 });
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn compounds_touch_meshes_at_the_same_points() {
    let mut game = game();
    let [floors, movers] = [Kind::Mesh, Kind::Compound].map(|kind| samples(&game, 29, kind));
    let counts = compare_scenes(&mut game, &Scene { floors: &floors, movers: &movers, count: 4, worlds: 60 });
    counts.check(&Limits { by_one: 0.06, other_points: 0.025, other_order: 0.06 });
}

/// Buildings are put together from blocks in other sizes than those that they are made from.
#[test]
#[ignore = "needs the game's executable and its archives"]
fn solid_bodies_touch_stretched_ones_at_the_same_points() {
    let mut game = game();
    let mut floors = samples(&game, 307, Kind::FixedSolid);
    floors.retain(|sample| sample.known.has_stretched());
    assert!(floors.len() > 10, "there are only {}", floors.len());
    let movers = samples(&game, 29, Kind::Solid);
    let counts = compare_scenes(&mut game, &Scene { floors: &floors, movers: &movers, count: 5, worlds: 60 });
    assert!(counts.loose_pairs * 5 < counts.pairs);
    counts.check(&Limits { by_one: 0.01, other_points: 0.025, other_order: 0.05 });
}

/// How long the game and our engine take to find the contacts of a step, in microseconds. Only a release build says much.
#[test]
#[ignore = "needs the game's executable and its archives"]
fn contacts_are_found_about_as_fast() {
    const STEPS: usize = if cfg!(debug_assertions) { 10 } else { 60 };
    let mut game = game();
    let [floors, solids, compounds] = [Kind::Mesh, Kind::Solid, Kind::Compound].map(|kind| samples(&game, 61, kind));
    let largest = floors.iter().max_by_key(|sample| match &*sample.ours.bodies[0].shape {
        Shape::Mesh(mesh) => mesh.triangles.len(),
        _ => 0,
    });
    let floor = largest.unwrap();
    theirs::without_solver(&mut game, |game| {
        for (name, movers) in [("solid", &solids), ("compound", &compounds)] {
            let mut random = Random::new(3);
            let mut both = Both::new(game);
            both.add(floor, Pose { position: Vec3::ZERO, rotation: any_turn(&mut random) });
            for _ in 0..300 {
                let sample = &movers[random.below(movers.len() as u32) as usize];
                let position = any_vector(&mut random) * 2.5 * METER;
                both.add(sample, Pose { position, rotation: any_turn(&mut random) });
            }
            let (mut ours, mut theirs, mut contacts) = (Duration::ZERO, Duration::ZERO, 0);
            for _ in 0..STEPS {
                for index in 1..=300 {
                    if random.below(8) == 0 {
                        both.set_speed(index, any_vector(&mut random), any_vector(&mut random));
                    }
                }
                let start = Instant::now();
                both.ours.begin_step(theirs::SECONDS, &mut Vec::new());
                ours += start.elapsed();
                contacts += both.ours.contacts().found().len();
                both.ours.go(|motion| motion.go(theirs::SECONDS));
                both.ours.finish();
                let start = Instant::now();
                let found = theirs::collide(&mut both.theirs);
                theirs += start.elapsed();
                theirs::solve(&mut both.theirs, found);
                theirs::forget();
            }
            let [ours, theirs] = [ours, theirs].map(|time| time.as_micros() / STEPS as u128);
            println!("{name} bodies: {ours} beside {theirs} microseconds for {} contacts", contacts / STEPS);
        }
    });
}

#[test]
fn boxes_are_apart_by_the_widest_gap() {
    let one = Box16 { min: [0; 3], max: [10; 3] };
    assert_eq!(cells_apart(&one, &Box16 { min: [5, 13, 2], max: [20; 3] }), 3);
    assert_eq!(cells_apart(&one, &Box16 { min: [5, 8, 2], max: [20; 3] }), -2);
}
