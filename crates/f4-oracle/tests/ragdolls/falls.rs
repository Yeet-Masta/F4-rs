//! Ragdolls over some hundred steps, in which ours is never put back to where that of the game is.

use std::{f32::consts::FRAC_PI_2, sync::Arc};

use f4_animation::{
    Placement,
    graph::{Power, RagdollControls, Shares},
};
use f4_core::{maths::Transform, random::Random};
use f4_physics::{Body, Engine, Filter, Layers, METER, Motion, Physics, Pose, Shape, System, engine::Space};
use f4_scene::collision;
use glam::{Mat3, Quat, Vec3};

use crate::{
    drive::{any_place, any_pose, any_vector, for_all},
    files,
    people::Person,
    twins::SECONDS,
};

/// How far apart both are after some steps, in meters, and how fast anything still is in meters a second.
#[derive(Clone, Copy, Debug)]
struct End {
    apart: f32,
    speed: f32,
}

/// Lets a ragdoll hang from its first bone, which the animation holds. `power` is how hard its joints pull.
fn hang(person: &mut Person, random: &mut Random, power: Power, steps: usize) -> End {
    let count = person.ragdoll.skeleton().bones().len();
    let place = Placement { scale: Vec3::ONE, ..any_place(random) };
    let pose = any_pose(person, random, 0.0);
    let begin = any_pose(person, random, 0.15);
    person.put(&begin, place);
    for body in person.twins.bodies() {
        person.twins.set_speed(body, any_vector(random) * 0.5, any_vector(random) * 0.5);
    }
    person.follow();
    let mut held = vec![0.0; count];
    held[0] = 1.0;
    let controls = RagdollControls {
        powered: Some(Shares { part: 1.0, bones: vec![Some(power); count] }),
        held: Some((1.0, held)),
        ..RagdollControls::default()
    };
    for _ in 0..steps {
        person.drive(&controls, &pose, place);
        person.twins.step();
    }
    let ends = person.twins.bodies().into_iter().map(|body| {
        let [ours, theirs] = person.twins.states(body);
        End { apart: ours.center.distance(theirs.center), speed: ours.velocity.length().max(theirs.velocity.length()) }
    });
    ends.reduce(|one, other| End { apart: one.apart.max(other.apart), speed: one.speed.max(other.speed) }).unwrap()
}

/// Lets somebody of each kind hang for some steps, or with `F4_ALL_RAGDOLLS` also for others. Of them, half end within
/// `half` meters of where the game has them, and all but `strays` within 5 centimeters.
fn hang_all(power: Power, steps: [usize; 3], half: f32, strays: usize) {
    let counts = if std::env::var_os("F4_ALL_RAGDOLLS").is_some() { &steps[..] } else { &steps[..1] };
    let mut ends = vec![Vec::new(); counts.len()];
    for_all(|person, random| {
        for (steps, ends) in counts.iter().zip(&mut ends) {
            ends.push(hang(person, random, power, *steps));
        }
    });
    for (steps, mut ends) in counts.iter().zip(ends) {
        ends.sort_by(|one, other| one.apart.total_cmp(&other.apart));
        let resting = ends.iter().filter(|end| end.speed < 0.01).count();
        let far = ends.iter().filter(|end| end.apart > 0.05).count();
        let middle = ends[ends.len() / 2].apart;
        println!("after {steps} steps half are {middle} meters apart, {far} far, and {resting} rest");
        assert!(middle < half && far <= strays, "{ends:?}");
    }
}

/// What still swings after seconds goes its own way in the end, such as the long tail of a deathclaw.
#[test]
#[ignore = "needs the game's files"]
fn limp_bodies_hang_as_in_the_game() {
    hang_all(Power { torque: 0.0, ..Power::default() }, [300, 60, 600], 0.01, 7);
}

/// A brahmin and a vertibird are too heavy for such joints, and swing.
#[test]
#[ignore = "needs the game's files"]
fn joints_pull_bodies_to_a_pose_as_in_the_game() {
    let power = Power { torque: 200.0, stiffness: 0.8, damping: 1.0, speed_by_distance: 2.0, least_speed: 1.0 };
    hang_all(power, [100, 60, 300], 0.002, 3);
}

/// Only in ours: the world of the game here knows no bodies that touch some things and not others.
#[test]
#[ignore = "needs the game's files"]
fn somebody_limp_falls_on_the_floor_and_lies_there() {
    const SIZE: f32 = 10.0 * METER;
    let found = files::all().iter().find(|found| found.path.contains(r"actors\character\")).unwrap();
    let system = collision::system(&found.data).unwrap();
    let floor = Body {
        shape: Arc::new(Shape::block(Vec3::splat(SIZE))),
        pose: Pose { position: Vec3::NEG_Z * SIZE, rotation: Quat::IDENTITY },
        motion: Motion::Fixed,
        filter: Filter::default(),
        ..system.bodies[0].clone()
    };
    for turn in 0..4 {
        let layers = Layers { collides: [u64::MAX; 64], triggers: 0 };
        let mut engine = Engine::new(layers, Space::EXTERIOR);
        engine.add(&System { bodies: vec![floor.clone()], joints: Vec::new() }, &Transform::IDENTITY);
        let rotation = Mat3::from_rotation_y(turn as f32 * FRAC_PI_2);
        let place = Transform { rotation, translation: Vec3::Z * 3.0 * METER, scale: 1.0 };
        let ragdoll = engine.add(&system, &place);
        let bodies = engine.bodies(ragdoll).to_vec();
        for _ in 0..600 {
            engine.pull(ragdoll, &vec![None; bodies.len()]);
            engine.step(SECONDS, &mut Vec::new());
        }
        for (number, &body) in bodies.iter().enumerate() {
            let state = engine.body(body).unwrap();
            let (height, speed) = (state.pose.position.z, state.velocity.linear.length());
            assert!((-2.0..40.0).contains(&height), "turned {turn} times, body {number} is {height} high");
            assert!(speed < 5.0, "turned {turn} times, body {number} still moves by {speed} a second");
        }
    }
}
