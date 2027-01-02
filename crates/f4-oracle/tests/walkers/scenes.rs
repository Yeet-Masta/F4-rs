//! Walks over solid floors and slopes, moving ground, and things that can be pushed.

use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_physics::{Change, METER, Motion, Physics, Pose, engine::walker::Friction};
use glam::{Quat, Vec3};

use crate::{
    bodies,
    both::{Both, Kind, Sample, any_turn, any_vector, number, samples, triggers},
    measure::{ball, part},
    shapes, theirs, worlds,
};

const TRIGGERS: [&str; 4] = [
    r"Meshes\Traps\GasTrap01.nif",
    r"Meshes\Effects\FallingDustActivator01.nif",
    r"Meshes\Markers\DummyMarkers\TriggerBoxWedge01.nif",
    r"Meshes\Markers\ActivatorVolumeSphere01.nif",
];

/// What is done to what somebody walks on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Floor {
    Still,
    /// It goes on at the same speed, and turns.
    Moving,
}

/// A world with one solid thing of a mesh, which nothing can push, and how it moves.
fn floor<'a>(game: &'a Game, sample: &'a Sample, floor: Floor, random: &mut Random) -> Both<'a> {
    const STEEPEST: f32 = 0.5;
    let mut both = worlds::both(game);
    let lean = Quat::from_rotation_x(random.signed_unit() * STEEPEST);
    both.add(sample, Pose { position: Vec3::ZERO, rotation: Quat::from_rotation_z(random.angle()) * lean });
    let body = both.body(0);
    match floor {
        Floor::Still => {
            both.ours.change(body, Change::Motion(Motion::Fixed));
            both.theirs.hold_still(number(body));
        }
        Floor::Moving => {
            both.ours.change(body, Change::Mass(0.0));
            both.theirs.set_mass(number(body), 0.0);
            both.set_speed(0, any_vector(random), any_vector(random) * 0.5);
        }
    }
    both
}

/// The highest place of a body, in meters above the middle of the world.
fn top(both: &Both) -> Vec3 {
    let bounds = both.ours.body(both.body(0)).unwrap().bounds;
    bounds.center().with_z(bounds.max.z) / METER
}

/// Goes on to fall, or falls faster.
fn fall(velocity: Vec3) -> f32 {
    velocity.z.min(0.0) - 9.81 * theirs::SECONDS
}

/// Solid things that are large enough to walk on.
fn floors(game: &Game) -> Vec<Sample> {
    const SMALLEST: f32 = 1.0;
    let mut all = samples(game, 29, Kind::Solid);
    all.retain(|sample| {
        let mut world = f4_physics::World::new(f4_physics::Layers { collides: [u64::MAX; 64], triggers: 0 });
        let system = world.add(&sample.ours, &f4_core::maths::Transform::default());
        world.bounds(world.bodies(system)[0]).unwrap().half_size().min_element() * 2.0 / METER > SMALLEST * 0.3
    });
    all
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn walks_go_the_same_way_for_hundreds_of_steps() {
    const WALKS: usize = 60;
    const STEPS: usize = 300;
    let game = game();
    let samples = floors(&game);
    println!("{} floors", samples.len());
    let mut random = Random::new(7);
    for kind in [Floor::Still, Floor::Moving] {
        let [mut shapes_apart, mut bodies_apart] = [(); 2].map(|()| Vec::new());
        let mut carried = [0; 2];
        for walk in 0..WALKS {
            let sample = &samples[random.below(samples.len() as u32) as usize];
            let way = Quat::from_rotation_z(random.angle()) * Vec3::X * 1.5;
            // They turn back again and again, so that they stay on it for a while.
            let way_at = |step: usize| if step / 30 % 2 == 0 { way } else { -way };
            if walk % 2 == 0 {
                let mut both = floor(&game, sample, kind, &mut random);
                let start = top(&both) + Vec3::Z * 0.1;
                let friction = Friction { sticking: 1.0, ..Friction::default() };
                let mut pair = shapes::Pair::new(&mut both, &ball(), start, friction);
                for step in 0..STEPS {
                    let fall = fall(pair.theirs.velocity());
                    pair.set_velocity(way_at(step) + Vec3::Z * fall);
                    pair.step(&mut both);
                    carried[0] += usize::from(!pair.theirs.touches().is_empty());
                    worlds::step(&mut both);
                }
                shapes_apart.push(pair.ours.position.distance(pair.theirs.position()));
            } else {
                let mut both = floor(&game, sample, kind, &mut random);
                let start = top(&both) + Vec3::Z * 0.1;
                let mut pair = bodies::Pair::new(&mut both, &ball(), start);
                for step in 0..STEPS {
                    let [_, state] = worlds::states(&both, pair.ours.body);
                    pair.step(&mut both, way_at(step) + Vec3::Z * fall(state.velocity));
                    carried[1] += usize::from(!pair.ours.footfalls.is_empty());
                }
                let [ours, theirs] = worlds::states(&both, pair.ours.body);
                bodies_apart.push(ours.center.distance(theirs.center));
            }
        }
        let parts = |all: &mut [f32]| [0.5, 0.9, 1.0].map(|at| part(all, at - 1e-6));
        let [shapes, bodies] = [parts(&mut shapes_apart), parts(&mut bodies_apart)];
        println!("{kind:?}: {shapes:?} and {bodies:?}, carried {carried:?}");
        assert!(carried.iter().all(|&steps| steps > WALKS * STEPS / 20), "nobody was on the floor");
        assert!(shapes[1] < 0.005 && shapes[2] < 0.05 && bodies[1] < 0.005 && bodies[2] < 0.1);
    }
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn things_are_pushed_as_hard() {
    const WORLDS: usize = 60;
    const THINGS: usize = 6;
    let game = game();
    let samples = samples(&game, 29, Kind::Solid);
    let mut random = Random::new(8);
    let (mut pushed, mut apart, mut places) = (0, Vec::new(), Vec::new());
    for world in 0..WORLDS {
        let is_later = world % 2 == 0;
        let mut both = worlds::both(&game);
        for thing in 0..THINGS {
            let sample = &samples[random.below(samples.len() as u32) as usize];
            let position = any_vector(&mut random) * 0.8 * METER;
            both.add(sample, Pose { position, rotation: any_turn(&mut random) });
            both.set_speed(thing, any_vector(&mut random), any_vector(&mut random) * 2.0);
        }
        let start = Vec3::new(-1.5, 0.0, 0.0);
        let mut pair = shapes::Pair::new(&mut both, &ball(), start, Friction { sliding: 1.0, ..Friction::default() });
        for _ in 0..40 {
            pair.ours.position = pair.theirs.position();
            pair.set_velocity(Vec3::new(3.0, 0.0, -0.3));
            let before: Vec<_> = (0..THINGS).map(|thing| worlds::states(&both, both.body(thing))[1].velocity).collect();
            if is_later {
                pair.ours.go(&mut both.ours, theirs::SECONDS, &mut (), &mut Vec::new());
                pair.ours.settle(&mut both.ours);
                pair.theirs.step_and_push_later();
            } else {
                pair.step(&mut both);
            }
            places.push(pair.ours.position.distance(pair.theirs.position()));
            for (thing, before) in before.into_iter().enumerate() {
                let [ours, theirs] = worlds::states(&both, both.body(thing));
                if theirs.velocity != before {
                    pushed += 1;
                    let change = theirs.velocity.distance(before);
                    apart.push(ours.velocity.distance(theirs.velocity) / change.max(0.01));
                }
            }
            worlds::follow(&mut both);
            worlds::step(&mut both);
            worlds::follow(&mut both);
        }
    }
    let parts = |all: &mut [f32]| [0.5, 0.9, 0.98].map(|at| part(all, at));
    let [apart, places] = [parts(&mut apart), parts(&mut places)];
    println!("{pushed} pushes, apart {apart:?}, places {places:?}");
    assert!(pushed > 200 && apart[1] < 1e-3 && apart[2] < 0.01 && places[2] < 1e-4);
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn triggers_notice_the_same_walkers() {
    const WALKS: usize = 40;
    const STEPS: usize = 80;
    let game = game();
    let samples = triggers(&game, &TRIGGERS);
    let mut random = Random::new(21);
    let (mut inside, mut others, mut changes) = (0, 0, 0);
    for _ in 0..WALKS {
        let mut both = worlds::both(&game);
        let sample = &samples[random.below(samples.len() as u32) as usize];
        both.add(sample, Pose { position: Vec3::ZERO, rotation: any_turn(&mut random) });
        let bounds = both.ours.body(both.body(0)).unwrap().bounds;
        let way = Quat::from_rotation_z(random.angle()) * Vec3::X;
        let reach = bounds.half_size().length() / METER + 0.5;
        let start = bounds.center() / METER - way * reach + any_vector(&mut random) * 0.2;
        let mut pair = shapes::Pair::new(&mut both, &ball(), start, Friction::default());
        let mut last = 0;
        for _ in 0..STEPS {
            pair.set_velocity(way * (reach * 2.0 / (STEPS as f32 * theirs::SECONDS)));
            pair.step(&mut both);
            let ours: Vec<_> = pair.ours.triggers().map(number).collect();
            let theirs: Vec<_> = pair.theirs.triggers().iter().map(|trigger| trigger[0]).collect();
            inside += usize::from(!theirs.is_empty());
            others += usize::from(ours != theirs);
            changes += usize::from(theirs.len() != last);
            last = theirs.len();
        }
    }
    println!("in triggers in {inside} steps, {changes} changes, {others} steps differ");
    assert!(changes >= WALKS && others * 50 < inside);
}
