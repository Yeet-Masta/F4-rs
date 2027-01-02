//! Bodies that an animation holds, pushes or pulls, with numbers worked out by hand.

use std::{f32::consts::FRAC_PI_2, sync::Arc};

use f4_core::maths::Transform;
use f4_physics::{
    Body, BodyKey, Change, Engine, Filter, Joint, Layers, METER, Material, Motion, Physics, Pose, Shape, System,
    SystemKey, Velocity,
    body::{Damping, Limit, Mass, Motor, TopSpeed},
    engine::{
        Space,
        drive::{Follow, Following, Most, Pulled},
    },
};
use glam::{Quat, Vec3};

const SECONDS: f32 = 1.0 / 60.0;
const KILOGRAMS: f32 = 3.0;
/// How hard it is to turn each block, in kilograms times square meters. No block of this size and weight is like that.
const INERTIA: Vec3 = Vec3::new(0.5, 0.25, 0.125);
const GRAVITY: f32 = 9.81;
/// Faster than anything here.
const FAST: Most = Most { linear: 1e6, angular: 1e6 };

fn block(position: Vec3) -> Body {
    Body {
        pose: Pose { position: position * METER, rotation: Quat::IDENTITY },
        shape: Arc::new(Shape::block(Vec3::splat(0.1 * METER))),
        motion: Motion::Dynamic,
        mass: Mass {
            kilograms: KILOGRAMS,
            center: Vec3::ZERO,
            inertia: Some(INERTIA * METER * METER),
            axes: Quat::IDENTITY,
        },
        shape_mass: None,
        damping: Damping::default(),
        top_speed: TopSpeed::default(),
        filter: Filter { is_off: true, ..Filter::default() },
        materials: vec![Material::default()],
        is_trigger: false,
        reports_hits: false,
        starts_held: false,
    }
}

/// Blocks in a row upwards, a meter apart, each held by a hinge around x in the middle of the one below it.
fn row(count: usize, gravity: f32, change: impl Fn(&mut Joint)) -> (Engine, SystemKey) {
    let joints = (1..count).map(|index| {
        let frames = [Vec3::NEG_Z, Vec3::ZERO].map(|place| Pose { position: place * METER, rotation: Quat::IDENTITY });
        let mut joint = Joint {
            bodies: (index, Some(index - 1)),
            frames,
            slide: [Limit::Locked; 3],
            turn: [Limit::Free, Limit::Locked, Limit::Locked],
            lean: [None; 2],
            length: None,
            stiffness: 1.0,
            friction: 0.0,
            motor: Some(Motor {
                torque: (0.0, 0.0),
                stiffness: 0.0,
                damping: 0.0,
                speed_by_distance: 0.0,
                least_speed: 0.0,
            }),
            strength: None,
        };
        change(&mut joint);
        joint
    });
    let joints = joints.collect();
    let bodies = (0..count).map(|index| block(Vec3::Z * index as f32)).collect();
    let layers = Layers { collides: [u64::MAX; 64], triggers: 0 };
    let space = Space { gravity: Vec3::NEG_Z * gravity * METER, ..Space::EXTERIOR };
    let mut engine = Engine::new(layers, space);
    let system = engine.add(&System { bodies, joints }, &Transform::IDENTITY);
    (engine, system)
}

fn run(engine: &mut Engine, steps: usize) {
    (0..steps).for_each(|_| engine.step(SECONDS, &mut Vec::new()));
}

/// Where a body is, in meters.
fn position(engine: &Engine, body: BodyKey) -> Vec3 {
    engine.body(body).unwrap().pose.position / METER
}

/// How far a body is turned around x.
fn angle(engine: &Engine, body: BodyKey) -> f32 {
    let (axis, angle) = engine.body(body).unwrap().pose.rotation.to_axis_angle();
    angle * axis.x
}

fn velocity(engine: &Engine, body: BodyKey) -> Velocity {
    engine.body(body).unwrap().velocity
}

#[test]
fn what_is_held_goes_only_where_it_is_moved() {
    let (mut engine, system) = row(1, GRAVITY, |_| {});
    let body = engine.bodies(system)[0];
    let inverse_inertia = engine.motion(body).unwrap().inverse_inertia;
    engine.hold(body, true);
    run(&mut engine, 30);
    assert_eq!(position(&engine, body), Vec3::ZERO);
    let there = Pose { position: Vec3::X * 0.1 * METER, rotation: Quat::from_rotation_x(0.1) };
    engine.change(body, Change::MoveTo { pose: there, seconds: SECONDS });
    run(&mut engine, 1);
    assert!(position(&engine, body).distance(Vec3::X * 0.1) < 1e-4, "{}", position(&engine, body));
    assert!((angle(&engine, body) - 0.1).abs() < 1e-4, "{}", angle(&engine, body));

    // It is then as heavy as before, and as hard to turn, which its shape would not say.
    engine.hold(body, false);
    assert!(engine.motion(body).unwrap().inverse_inertia.distance(inverse_inertia) < 1e-6);
    let before = velocity(&engine, body).linear.z;
    run(&mut engine, 1);
    assert!((velocity(&engine, body).linear.z - before + GRAVITY * SECONDS * METER).abs() < 0.01 * METER);
}

#[test]
fn joints_pull_only_the_bones_that_are_told_to() {
    let (mut engine, system) = row(3, 0.0, |_| {});
    let bodies = engine.bodies(system).to_vec();
    let motor = Motor {
        torque: (-200.0 * METER * METER, 200.0 * METER * METER),
        stiffness: 0.8,
        damping: 1.0,
        speed_by_distance: 5.0,
        least_speed: 0.2,
    };
    let pulled = Pulled { rotation: Quat::from_rotation_x(0.5), motor };
    engine.hold(bodies[0], true);
    for _ in 0..90 {
        engine.pull(system, &[None, Some(pulled), None]);
        run(&mut engine, 1);
    }
    assert!((angle(&engine, bodies[1]) - 0.5).abs() < 0.02, "{}", angle(&engine, bodies[1]));
    let free = angle(&engine, bodies[2]) - angle(&engine, bodies[1]);
    assert!(free.abs() > 0.1, "nothing pulls the last one along: {free}");

    // Nothing holds it there any more.
    engine.pull(system, &[None; 3]);
    engine.change(bodies[1], Change::Velocity(Velocity { linear: Vec3::ZERO, angular: Vec3::X * 10.0 }));
    run(&mut engine, 20);
    assert!((angle(&engine, bodies[1]) - 0.5).abs() > 0.05, "{}", angle(&engine, bodies[1]));
}

/// Lets a body in a row of two go along for a step, and gives where it is then.
fn follow(engine: &mut Engine, system: SystemKey, pose: &[Pose; 2], follow: Follow, weight: f32) -> Vec3 {
    let following = Following {
        pose,
        parents: &[None, Some(0)],
        place: Pose::default(),
        bodies: &[None, Some((follow, weight))],
        seconds: SECONDS,
        is_new: true,
    };
    engine.follow(system, &following);
    run(engine, 1);
    position(engine, engine.bodies(system)[1])
}

/// The second body 10 centimeters away from where it is at first.
fn aside(first: Vec3) -> [Pose; 2] {
    [first, Vec3::new(0.1, 0.0, 1.0)].map(|place| Pose { position: place * METER, rotation: Quat::IDENTITY })
}

/// Nothing joins the two here.
fn loose() -> (Engine, SystemKey) {
    let (mut engine, system) = row(2, 0.0, |joint| {
        joint.slide = [Limit::Free; 3];
        joint.turn = [Limit::Free; 3];
    });
    engine.hold(engine.bodies(system)[0], true);
    (engine, system)
}

#[test]
fn a_body_goes_a_part_of_the_way_to_its_pose() {
    for (part, weight, expected) in [(1.0, 1.0, 0.1), (0.5, 1.0, 0.05), (1.0, 0.5, 0.05), (1.0, 0.0, 0.0)] {
        let (mut engine, system) = loose();
        let gains = Follow { position: part, position_speed: FAST, ..Follow::default() };
        let there = follow(&mut engine, system, &aside(Vec3::ZERO), gains, weight);
        assert!((there.x - expected).abs() < 2e-3, "{part} {weight}: {there}");
    }
}

#[test]
fn a_body_is_only_so_fast_on_its_way() {
    let (mut engine, system) = loose();
    let most = Most { linear: 1.2 * METER, angular: 1.0 };
    let gains = Follow { position: 1.0, position_speed: most, ..Follow::default() };
    let there = follow(&mut engine, system, &aside(Vec3::ZERO), gains, 1.0);
    assert!((there.x - 1.2 * SECONDS).abs() < 1e-3, "{there}");
}

#[test]
fn a_body_goes_by_the_one_that_it_hangs_on_as_far_as_it_should() {
    // The pose has both a meter to the side, but the first one is held where it was.
    for (by_parent, expected) in [(0.0, 1.1), (1.0, 0.1), (0.5, 0.6)] {
        let (mut engine, system) = loose();
        let gains = Follow { by_parent, position: 1.0, position_speed: FAST, ..Follow::default() };
        let there = follow(&mut engine, system, &aside(Vec3::X), gains, 1.0);
        assert!((there.x - expected).abs() < 0.02, "{by_parent}: {there}");
    }
}

#[test]
fn a_body_loses_some_of_its_speed() {
    let (mut engine, system) = loose();
    let body = engine.bodies(system)[1];
    engine.change(body, Change::Velocity(Velocity { linear: Vec3::Y * METER, angular: Vec3::ZERO }));
    follow(&mut engine, system, &aside(Vec3::ZERO), Follow { damping: 0.25, ..Follow::default() }, 1.0);
    assert!((velocity(&engine, body).linear.y / METER - 0.75).abs() < 0.01, "{:?}", velocity(&engine, body));
}

/// Two blocks whose hinge is bent by a quarter turn, but may only be bent by 0.1.
fn bent(strength: Option<f32>) -> (Engine, SystemKey) {
    let (mut engine, system) = row(2, 0.0, |joint| {
        joint.turn[0] = Limit::Between(-0.1, 0.1);
        (joint.motor, joint.strength) = (None, strength);
    });
    let [lower, upper] = *engine.bodies(system) else { unreachable!() };
    engine.hold(lower, true);
    let rotation = Quat::from_rotation_x(FRAC_PI_2);
    engine.change(upper, Change::Pose(Pose { position: rotation * Vec3::Z * METER, rotation }));
    (engine, system)
}

#[test]
fn a_limb_that_is_bent_too_far_comes_back_bit_by_bit() {
    let fastest = |seconds: f32, strength| {
        let (mut engine, system) = bent(strength);
        let upper = engine.bodies(system)[1];
        engine.ease_joints(system, seconds);
        let speeds = (0..60).map(|_| {
            run(&mut engine, 1);
            velocity(&engine, upper).angular.length()
        });
        let fastest = speeds.fold(0.0, f32::max);
        assert!(angle(&engine, upper) < 0.2, "{}", angle(&engine, upper));
        fastest
    };
    let (at_once, slowly) = (fastest(0.0, None), fastest(0.5, None));
    assert!(at_once > 10.0, "{at_once}");
    assert!(slowly < 0.5 * at_once, "{slowly} and {at_once}");
    // As in the original, what can break is not spared.
    assert!(fastest(0.5, Some(f32::INFINITY)) > 0.9 * at_once);
}
