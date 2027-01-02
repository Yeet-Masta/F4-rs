//! Long walks over meshes and stairs.

use f4_core::random::Random;
use f4_oracle::game::Game;
use f4_physics::{
    Pose, Shape,
    character::{Extent, Kind},
};
use glam::{Quat, Vec3, Vec4};

use crate::{
    both::{Kind as Body, MESHES, Sample, samples, samples_of},
    measure::{above, part},
    original_actor::field,
    pairs::{People, Traits, Wish, animals, extents, with_controllers},
    worlds,
};

#[test]
#[ignore = "needs the game's executable and its archives"]
fn figures_are_the_same() {
    const METER: f32 = f4_physics::METER;
    with_controllers(|game| {
        for (extent, kind) in extents().into_iter().flat_map(|extent| [(extent, Kind::Shape), (extent, Kind::Body)]) {
            let mut both = worlds::both(game);
            let mut people = People::new(&mut both);
            people.add(&mut both, &Traits::new(kind, extent), Vec3::ZERO);
            let pair = &people.pairs[0];
            let figure = &both.ours.actor(pair.ours).unwrap().character().figure;
            let ours = [figure.radius, figure.length, figure.height, figure.step_height].map(|size| size / METER);
            let theirs = [field::RADIUS, field::LENGTH, field::HEIGHT, field::STEP_HEIGHT]
                .map(|field| pair.theirs.get::<f32>(field));
            let center = pair.theirs.get::<Vec4>(field::CENTER).truncate();
            assert!(Vec4::from(ours).abs_diff_eq(theirs.into(), 1e-6), "{kind:?} {ours:?} {theirs:?}");
            assert!((figure.center / METER).abs_diff_eq(center, 1e-6), "{kind:?} {:?} {center}", figure.center / METER);
        }
    });
}

/// How far walks were apart.
#[derive(Debug, Default)]
struct Apart {
    /// Steps in which both did the same, and others.
    alike: [usize; 2],
    /// How far they were apart in each, in meters.
    places: Vec<f32>,
    /// Steps before the first one that differs, and those from there on.
    before: [usize; 2],
    /// How often somebody was stuck in something.
    stuck: usize,
    /// How often only ours fell off something, and how often only the game's.
    fell: [usize; 2],
    walks: usize,
}

/// The way that somebody goes, which changes now and then.
struct Whims {
    heading: f32,
    speed: f32,
}

impl Whims {
    fn new(random: &mut Random) -> Self {
        Self { heading: random.angle(), speed: 1.0 + random.unit() * 4.0 }
    }

    fn next(&mut self, step: usize, random: &mut Random) -> Wish {
        if step % 40 == 39 {
            self.heading += random.unit() * 2.0 - 1.0;
            self.speed = if random.below(4) == 0 { 0.0 } else { 1.0 + random.unit() * 4.0 };
        }
        let way = Quat::from_rotation_z(-self.heading) * Vec3::Y * self.speed;
        Wish { heading: self.heading, way, jump: (step % 50 == 45).then_some(64.0) }
    }
}

/// Lets somebody walk over each mesh. With `follows`, ours begin each step where the game's are.
fn walk(game: &Game, samples: &[Sample], traits: &[Traits], random: &mut Random, follows: bool) -> Apart {
    const STEPS: usize = 200;
    /// Whoever is farther away than this is elsewhere, in meters.
    const APART: f32 = 0.005;
    const DEEP: f32 = 0.02;
    /// Who is so far apart has fallen off something, in meters.
    const FALL: f32 = 2.0;
    let mut apart = Apart::default();
    for (sample, traits) in samples.iter().zip(traits.iter().cycle()) {
        let mut both = worlds::both(game);
        both.add(sample, Pose::default());
        let start = above(sample, Quat::IDENTITY, random) + Vec3::Z * 0.3;
        let mut people = People::new(&mut both);
        people.add(&mut both, traits, start);
        let mut whims = Whims::new(random);
        let mut is_same = true;
        apart.walks += 1;
        for step in 0..STEPS {
            people.step(&mut both, &[whims.next(step, random)]);
            let [ours, theirs] = people.pairs[0].states(&both);
            if theirs.feet.z < start.z - 20.0 {
                break;
            }
            if people.pairs[0].room < -DEEP {
                // People never come deep into something by themselves. Which way out is the shortest is then often a matter of
                // rounding.
                apart.stuck += 1;
                if follows {
                    people.follow(&mut both);
                    continue;
                }
                break;
            }
            let height = ours.feet.z - theirs.feet.z;
            if height.abs() > FALL {
                apart.fell[usize::from(height > 0.0)] += 1;
                break;
            }
            let distance = ours.feet.distance(theirs.feet);
            if is_same {
                apart.places.push(distance);
            }
            is_same &= distance <= APART && ours.is_like(&theirs);
            apart.alike[usize::from(!ours.is_like(&theirs))] += 1;
            apart.before[usize::from(!is_same)] += 1;
            if follows {
                is_same = true;
                people.follow(&mut both);
            }
        }
    }
    apart
}

/// Lets people of all sizes walk over meshes and stairs of the game, and fails if they are too far apart.
///
/// With `F4_ALL_WALKS`, it takes many more meshes.
fn walk_everywhere(follows: bool, check: impl Fn(&Apart, [f32; 4]) -> bool) {
    with_controllers(|game| {
        let every = if std::env::var_os("F4_ALL_WALKS").is_some() { 9 } else { 87 };
        let meshes = samples(game, every, Body::Mesh);
        let is_mesh = |body: &f4_physics::Body| matches!(*body.shape, Shape::Mesh(_));
        let stairs = samples_of(game, MESHES, 2, |name| name.contains("stair"), is_mesh);
        let mut random = Random::new(31);
        for kind in [Kind::Shape, Kind::Body] {
            // Every other one is of ordinary size.
            let all = extents().into_iter().chain(animals()).flat_map(|extent| [Extent::PERSON, extent]);
            let traits: Vec<_> = all.map(|extent| Traits::new(kind, extent)).collect();
            for (name, samples) in [("meshes", &meshes), ("stairs", &stairs)] {
                let mut apart = walk(game, samples, &traits, &mut random, follows);
                let places = [0.5, 0.9, 0.98, 0.99].map(|at| part(&mut apart.places, at));
                let Apart { alike, before, stuck, fell, walks, .. } = &apart;
                println!(
                    "{kind:?} on {name}: {alike:?}, {before:?}, stuck {stuck}, fell {fell:?} of {walks}, {places:?}"
                );
                assert!(alike[0] > 2000 && check(&apart, places), "{kind:?} on {name}");
            }
        }
    });
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn each_step_is_the_same() {
    walk_everywhere(true, |apart, places| {
        apart.alike[1] * 200 < apart.alike[0] && places[1] < 1e-4 && places[2] < 0.01
    });
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn long_walks_are_the_same() {
    // A difference in one step is there in all that come after it. What counts is that it grows nowhere, and that ours do not
    // fall off things more often.
    walk_everywhere(false, |apart, places| {
        let [ours, theirs] = apart.fell;
        apart.alike[1] * 15 < apart.alike[0] && places[1] < 0.002 && ours.abs_diff(theirs) * 20 < apart.walks
    });
}
