//! Joints that hold bodies together, with numbers worked out by hand.

use std::{
    f32::consts::{FRAC_PI_2, TAU},
    sync::Arc,
};

use f4_core::maths::Transform;
use f4_physics::{
    Body, BodyKey, Broken, Change, Drive, Engine, Event, Filter, Joint, Layers, METER, Material, Motion, Physics, Pose,
    Shape, System, SystemKey, Velocity,
    body::{Damping, Lean, Limit, Mass, Motor, TopSpeed},
    engine::{Space, Start},
};
use glam::{Quat, Vec3};

const SECONDS: f32 = 1.0 / 60.0;
const KILOGRAMS: f32 = 2.0;
/// How hard it is to turn each block, in kilograms times square meters.
const INERTIA: f32 = 0.5;
const GRAVITY: f32 = 9.81;

fn engine(gravity: Vec3) -> Engine {
    Engine::new(Layers { collides: [u64::MAX; 64], triggers: 0 }, Space { gravity: gravity * METER, ..Space::EXTERIOR })
}

/// A block that touches nothing, at a place in meters.
fn block(motion: Motion, position: Vec3) -> Body {
    Body {
        pose: Pose { position: position * METER, rotation: Quat::IDENTITY },
        shape: Arc::new(Shape::block(Vec3::splat(0.1 * METER))),
        motion,
        mass: Mass {
            kilograms: KILOGRAMS,
            center: Vec3::ZERO,
            inertia: Some(Vec3::splat(INERTIA * METER * METER)),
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

/// A joint between the first body and the second one or the world that holds everything, at places in meters.
fn joint(second: Option<usize>, places: [Vec3; 2]) -> Joint {
    Joint {
        bodies: (0, second),
        frames: places.map(|place| Pose { position: place * METER, rotation: Quat::IDENTITY }),
        slide: [Limit::Locked; 3],
        turn: [Limit::Locked; 3],
        lean: [None; 2],
        length: None,
        stiffness: 1.0,
        friction: 0.0,
        motor: None,
        pull: None,
        strength: None,
    }
}

/// A block at the origin that turns around x against the world.
fn hinge(change: impl FnOnce(&mut Joint)) -> (Engine, SystemKey, BodyKey) {
    let mut joint = Joint { turn: [Limit::Free, Limit::Locked, Limit::Locked], ..joint(None, [Vec3::ZERO; 2]) };
    change(&mut joint);
    let mut engine = engine(Vec3::ZERO);
    let system = System { bodies: vec![block(Motion::Dynamic, Vec3::ZERO)], joints: vec![joint] };
    let key = engine.add(&system, &Transform::IDENTITY);
    let body = engine.bodies(key)[0];
    (engine, key, body)
}

fn set_speed(engine: &mut Engine, body: BodyKey, linear: Vec3, angular: Vec3) {
    engine.change(body, Change::Velocity(Velocity { linear: linear * METER, angular }));
}

/// Lets some steps pass, and returns what happened.
fn run(engine: &mut Engine, steps: usize) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..steps {
        engine.step(SECONDS, &mut events);
    }
    events
}

/// How far a body is turned around x.
fn angle(engine: &Engine, body: BodyKey) -> f32 {
    let (axis, angle) = engine.body(body).unwrap().pose.rotation.to_axis_angle();
    angle * axis.x
}

/// Where a body is, in meters.
fn position(engine: &Engine, body: BodyKey) -> Vec3 {
    engine.body(body).unwrap().pose.position / METER
}

/// Something that hangs from the world, and may have to hold its weight for a second.
fn hanging(strength: Option<f32>) -> (Engine, BodyKey, Vec<Event>) {
    let place = Vec3::Z * 0.5;
    let hook = Joint { turn: [Limit::Free; 3], strength, ..joint(None, [place; 2]) };
    let mut engine = engine(Vec3::NEG_Z * GRAVITY);
    let system = System { bodies: vec![block(Motion::Dynamic, Vec3::ZERO)], joints: vec![hook] };
    let key = engine.add(&system, &Transform::IDENTITY);
    let events = run(&mut engine, 60);
    let body = engine.bodies(key)[0];
    (engine, body, events)
}

#[test]
fn what_hangs_stays_where_it_is() {
    let (engine, body, _) = hanging(None);
    assert!(position(&engine, body).length() < 0.003, "{}", position(&engine, body));
}

#[test]
fn a_joint_breaks_if_it_has_to_hold_too_much() {
    // It holds its weight with this in each step, as kilograms times units a second.
    let weight = KILOGRAMS * GRAVITY * SECONDS * METER;
    let (engine, body, events) = hanging(Some(weight * 1.1));
    assert!(events.is_empty() && position(&engine, body).z > -0.01, "{events:?}");
    let (engine, body, events) = hanging(Some(weight * 0.9));
    assert_eq!(events, [Event::Broke(Broken { bodies: (body, None), joint: 0 })]);
    // It falls for almost all of the second then, which is nearly 4.9 meters.
    assert!(position(&engine, body).z < -4.0, "{}", position(&engine, body));
    assert!(engine.broken().is_empty());
}

#[test]
fn a_joint_that_is_off_holds_nothing() {
    let bodies = vec![block(Motion::Dynamic, Vec3::ZERO), block(Motion::Fixed, Vec3::Z)];
    let system = System { bodies, joints: vec![joint(Some(1), [Vec3::Z, Vec3::ZERO])] };
    let mut engine = engine(Vec3::NEG_Z * GRAVITY);
    let key = engine.add(&system, &Transform::IDENTITY);
    let [body, ceiling] = engine.bodies(key).try_into().unwrap();
    // A joint that lets go wakes nobody, in the original neither.
    engine.allow_rest(body, false);
    run(&mut engine, 30);
    assert!(position(&engine, body).length() < 0.003);
    engine.hold_joints(&[body, ceiling], false);
    run(&mut engine, 30);
    // Half a second of falling.
    assert!((position(&engine, body).z + 1.25).abs() < 0.05, "{}", position(&engine, body));
    engine.hold_joints(&[body, ceiling], true);
    run(&mut engine, 120);
    assert!(position(&engine, body).length() < 0.01, "{}", position(&engine, body));
}

#[test]
fn a_weld_turns_both_as_one() {
    // Two blocks that are a meter apart, of which one is hit from the side.
    let bodies = vec![block(Motion::Dynamic, Vec3::ZERO), block(Motion::Dynamic, Vec3::X)];
    let system = System { bodies, joints: vec![joint(Some(1), [Vec3::X * 0.5, Vec3::X * -0.5])] };
    let mut engine = engine(Vec3::ZERO);
    let key = engine.add(&system, &Transform::IDENTITY);
    let [first, second] = engine.bodies(key).try_into().unwrap();
    set_speed(&mut engine, first, Vec3::Y * 2.0, Vec3::ZERO);
    run(&mut engine, 30);
    // Together they are 4 kg, and have 2 * 0.5 + 2 * 2 * 0.5 * 0.5 around their middle.
    let (speed, spin) = (2.0 * 2.0 / 4.0, 2.0 * 2.0 * -0.5 / 2.0);
    for body in [first, second] {
        let state = engine.body(body).unwrap();
        assert!((state.velocity.angular - Vec3::Z * spin).length() < 0.02, "{state:?}");
    }
    let middle = (position(&engine, first) + position(&engine, second)) * 0.5;
    assert!(middle.abs_diff_eq(Vec3::new(0.5, speed * 0.5, 0.0), 1e-3), "{middle}");
    let apart = position(&engine, first).distance(position(&engine, second));
    assert!((apart - 1.0).abs() < 2e-3, "{apart}");
}

#[test]
fn friction_takes_away_the_same_speed_in_each_step() {
    const TORQUE: f32 = 1.5;
    let (mut engine, _, body) = hinge(|joint| joint.friction = TORQUE * METER * METER);
    set_speed(&mut engine, body, Vec3::ZERO, Vec3::X * 3.0);
    run(&mut engine, 30);
    // 1.5 / 0.5 for half a second.
    let spin = engine.body(body).unwrap().velocity.angular;
    assert!(spin.abs_diff_eq(Vec3::X * 1.5, 0.01), "{spin}");
    run(&mut engine, 60);
    let stopped = angle(&engine, body);
    // It needs 1 second, in which it turns by half of 3.
    assert!((stopped - 1.5).abs() < 0.05, "{stopped}");
    run(&mut engine, 60);
    assert!((angle(&engine, body) - stopped).abs() < 1e-3, "it creeps");
}

/// How far a body turned around x at least and at most in some steps, with whole turns.
fn extremes(engine: &mut Engine, body: BodyKey, steps: usize) -> [f32; 2] {
    let mut now = angle(engine, body);
    let mut extremes = [now; 2];
    for _ in 0..steps {
        run(engine, 1);
        let next = angle(engine, body);
        now = next + ((now - next) / TAU).round() * TAU;
        extremes = [extremes[0].min(now), extremes[1].max(now)];
    }
    extremes
}

#[test]
fn a_hinge_turns_between_its_limits() {
    let (mut engine, _, body) = hinge(|joint| joint.turn[0] = Limit::Between(-0.25, 0.75));
    set_speed(&mut engine, body, Vec3::ZERO, Vec3::new(4.0, 0.0, 0.0));
    // It goes back a little from there, as from every limit that stops something suddenly.
    let [_, most] = extremes(&mut engine, body, 60);
    assert!((most - 0.75).abs() < 0.04, "{most}");
    set_speed(&mut engine, body, Vec3::ZERO, Vec3::new(-4.0, 0.0, 0.0));
    let [least, _] = extremes(&mut engine, body, 60);
    assert!((least + 0.25).abs() < 0.04, "{least}");
    // Around the others, it does not turn at all.
    set_speed(&mut engine, body, Vec3::ZERO, Vec3::new(0.0, 2.0, 0.0));
    run(&mut engine, 30);
    let along = engine.body(body).unwrap().pose.rotation * Vec3::X;
    assert!(along.abs_diff_eq(Vec3::X, 0.01), "{along}");
}

#[test]
fn a_hinge_can_turn_more_than_once() {
    let (mut engine, _, body) = hinge(|joint| joint.turn[0] = Limit::Between(-1.0, 10.0));
    set_speed(&mut engine, body, Vec3::ZERO, Vec3::X * 12.0);
    let [_, most] = extremes(&mut engine, body, 60);
    assert!((most - 10.0).abs() < 0.1, "{most}");
}

#[test]
fn a_limb_leans_as_far_as_it_may() {
    let lean = Some(Lean { axes: [0, 0], angles: (0.0, 0.5) });
    let (mut engine, _, body) = hinge(|joint| (joint.turn, joint.lean) = ([Limit::Free; 3], [lean, None]));
    set_speed(&mut engine, body, Vec3::ZERO, Vec3::Z * 3.0);
    let mut most = 0.0_f32;
    for _ in 0..30 {
        run(&mut engine, 1);
        let along = engine.body(body).unwrap().pose.rotation * Vec3::X;
        most = most.max(along.angle_between(Vec3::X));
    }
    assert!((most - 0.5).abs() < 0.05, "{most}");
}

#[test]
fn a_drawer_slides_to_its_end() {
    let drawer = Joint {
        slide: [Limit::Between(-0.3 * METER, 0.2 * METER), Limit::Locked, Limit::Locked],
        ..joint(None, [Vec3::ZERO; 2])
    };
    let mut engine = engine(Vec3::new(4.0, 0.0, -GRAVITY));
    let system = System { bodies: vec![block(Motion::Dynamic, Vec3::ZERO)], joints: vec![drawer] };
    let key = engine.add(&system, &Transform::IDENTITY);
    let body = engine.bodies(key)[0];
    run(&mut engine, 12);
    // A fifth of a second with 4 meters a second in each, and a little more, as the original falls before it goes.
    let way = position(&engine, body);
    assert!((way.x - 0.08).abs() < 0.01 && way.z.abs() < 0.003, "{way}");
    run(&mut engine, 60);
    assert!(position(&engine, body).abs_diff_eq(Vec3::X * 0.2, 0.004), "{}", position(&engine, body));
}

#[test]
fn a_rope_only_pulls() {
    let rope = Joint {
        slide: [Limit::Free; 3],
        turn: [Limit::Free; 3],
        length: Some((0.0, 2.0 * METER)),
        ..joint(None, [Vec3::ZERO; 2])
    };
    let mut engine = engine(Vec3::NEG_Z * GRAVITY);
    let system = System { bodies: vec![block(Motion::Dynamic, Vec3::NEG_Z)], joints: vec![rope] };
    let key = engine.add(&system, &Transform::IDENTITY);
    let body = engine.bodies(key)[0];
    run(&mut engine, 24);
    // It falls freely for 0.4 seconds, by 0.78 meters.
    assert!((position(&engine, body).z + 1.8).abs() < 0.05, "{}", position(&engine, body));
    run(&mut engine, 60);
    assert!((position(&engine, body).z + 2.0).abs() < 0.01, "{}", position(&engine, body));
}

#[test]
fn motors_bring_a_hinge_to_its_pose() {
    let motor = Motor {
        torque: (0.0, 100.0 * METER * METER),
        stiffness: 0.8,
        damping: 1.0,
        speed_by_distance: 5.0,
        least_speed: 0.2,
    };
    let (mut engine, system, body) = hinge(|joint| joint.motor = Some(motor));
    engine.allow_rest(body, false);
    run(&mut engine, 10);
    assert!(angle(&engine, body).abs() < 1e-6);
    let drive = |strength| Drive { rotations: vec![Quat::from_rotation_x(FRAC_PI_2)], strength };
    engine.drive(system, Some(&drive(1.0)));
    run(&mut engine, 60);
    assert!((angle(&engine, body) - FRAC_PI_2).abs() < 0.02, "{}", angle(&engine, body));
    // Without force, it does not hold.
    engine.drive(system, Some(&drive(0.0)));
    set_speed(&mut engine, body, Vec3::ZERO, Vec3::X);
    run(&mut engine, 30);
    assert!((angle(&engine, body) - FRAC_PI_2 - 0.5).abs() < 0.03, "{}", angle(&engine, body));
}

#[test]
fn a_motor_that_is_on_pulls_until_somebody_drives_it() {
    let motor = Motor {
        torque: (0.0, 100.0 * METER * METER),
        stiffness: 0.8,
        damping: 1.0,
        speed_by_distance: 5.0,
        least_speed: 0.2,
    };
    let (mut engine, system, body) = hinge(|joint| {
        joint.motor = Some(motor);
        joint.pull = Some(Quat::from_rotation_x(0.5));
    });
    engine.allow_rest(body, false);
    run(&mut engine, 60);
    assert!((angle(&engine, body) - 0.5).abs() < 0.01, "{}", angle(&engine, body));
    engine.drive(system, None);
    set_speed(&mut engine, body, Vec3::ZERO, Vec3::X);
    run(&mut engine, 30);
    assert!((angle(&engine, body) - 1.0).abs() < 0.03, "{}", angle(&engine, body));
    // Without a motor, there is nothing that could pull.
    let (mut engine, _, body) = hinge(|joint| joint.pull = Some(Quat::from_rotation_x(0.5)));
    run(&mut engine, 60);
    assert!(angle(&engine, body).abs() < 1e-6);
}

#[test]
fn events_tell_joints_of_the_same_bodies_apart() {
    let hook = |strength| Joint { strength, ..joint(Some(1), [Vec3::X * 0.5, Vec3::X * -0.5]) };
    let bodies = [Vec3::ZERO, Vec3::X].map(|place| block(Motion::Dynamic, place)).to_vec();
    // The first names a body that is not there, and holds nothing.
    let joints = vec![joint(Some(9), [Vec3::ZERO; 2]), hook(None), hook(Some(1e-3))];
    let mut engine = engine(Vec3::ZERO);
    let key = engine.add(&System { bodies, joints }, &Transform::IDENTITY);
    let [first, second] = engine.bodies(key).try_into().unwrap();
    set_speed(&mut engine, second, Vec3::Y * 2.0, Vec3::ZERO);
    let events = run(&mut engine, 5);
    assert_eq!(events, [Event::Broke(Broken { bodies: (first, Some(second)), joint: 2 })]);
}

#[test]
fn a_hinge_rubs_only_while_nothing_drives_it() {
    let motor = Motor {
        torque: (0.0, 1e-6 * METER * METER),
        stiffness: 0.8,
        damping: 1.0,
        speed_by_distance: 5.0,
        least_speed: 0.2,
    };
    let (mut engine, system, body) = hinge(|joint| {
        joint.motor = Some(motor);
        joint.friction = 100.0 * METER * METER;
    });
    let drive = |strength| Drive { rotations: vec![Quat::IDENTITY], strength };
    for (strength, angle_then) in [(1.0, 0.5), (0.0, 0.5)] {
        engine.drive(system, Some(&drive(strength)));
        set_speed(&mut engine, body, Vec3::ZERO, Vec3::X);
        run(&mut engine, 30);
        // The motor is too weak for anything, but a hinge that rubs stands at once.
        assert!((angle(&engine, body) - angle_then).abs() < 0.03, "{strength} {}", angle(&engine, body));
    }
}

#[test]
fn bodies_know_with_whom_they_are_joined() {
    let places = [Vec3::ZERO, Vec3::X, Vec3::Y];
    let bodies = places.map(|place| block(Motion::Dynamic, place)).to_vec();
    let to = |second| joint(second, [Vec3::ZERO; 2]);
    let mut engine = engine(Vec3::ZERO);
    let key = engine.add(&System { bodies, joints: vec![to(Some(1)), to(None)] }, &Transform::IDENTITY);
    let [first, second, third] = engine.bodies(key).try_into().unwrap();
    assert_eq!(engine.joined().collect::<Vec<_>>(), [[first, second]]);
    engine.hold_joints(&[first, second, third], false);
    assert_eq!(engine.joined().count(), 0);
}

#[test]
fn what_a_joint_holds_rests_together() {
    for is_held in [true, false] {
        // The second body turns around its own middle, so the first one stands still.
        let bodies = [Vec3::ZERO, Vec3::X].map(|place| block(Motion::Dynamic, place)).to_vec();
        let ball = Joint { turn: [Limit::Free; 3], ..joint(Some(1), [Vec3::X, Vec3::ZERO]) };
        let mut engine = engine(Vec3::ZERO);
        let key = engine.add(&System { bodies, joints: vec![ball] }, &Transform::IDENTITY);
        let [first, second] = engine.bodies(key).try_into().unwrap();
        engine.hold_joints(&[first, second], is_held);
        set_speed(&mut engine, second, Vec3::ZERO, Vec3::X);
        run(&mut engine, 200);
        let awake = [first, second].map(|body| engine.body(body).unwrap().is_awake);
        assert_eq!(awake, [is_held, true]);
        set_speed(&mut engine, second, Vec3::ZERO, Vec3::ZERO);
        run(&mut engine, 200);
        let awake = [first, second].map(|body| engine.body(body).unwrap().is_awake);
        assert_eq!(awake, [false; 2]);
    }
}

#[test]
fn a_joint_wakes_what_rests_if_the_other_body_is_awake() {
    let bodies = [Vec3::ZERO, Vec3::X].map(|place| block(Motion::Dynamic, place)).to_vec();
    let system = System { bodies, joints: vec![joint(Some(1), [Vec3::X, Vec3::ZERO])] };
    let mut engine = engine(Vec3::ZERO);
    let key = engine.add(&system, &Transform::IDENTITY);
    let [first, second] = engine.bodies(key).try_into().unwrap();
    engine.hold_joints(&[first, second], false);
    engine.hide(key);
    engine.show(key, Start::Resting);
    set_speed(&mut engine, first, Vec3::Y, Vec3::ZERO);
    run(&mut engine, 2);
    let awake = |engine: &Engine| [first, second].map(|body| engine.body(body).unwrap().is_awake);
    assert_eq!(awake(&engine), [true, false]);
    engine.hold_joints(&[first, second], true);
    run(&mut engine, 2);
    assert_eq!(awake(&engine), [true, true]);
}
