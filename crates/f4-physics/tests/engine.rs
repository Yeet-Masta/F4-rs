//! The engine behind [`Physics`], without the game.

use std::sync::Arc;

use f4_core::maths::Transform;
use f4_physics::{
    Body, BodyKey, Change, Engine, Filter, Joint, Layers, METER, Material, Motion, Physics, Pose, Ray, Shape, Sought,
    System, Velocity,
    body::{Damping, Limit, Mass, TopSpeed},
    engine::{Space, Start, Waking, Weighing},
};
use glam::{Quat, Vec3};

fn engine() -> Engine {
    Engine::new(Layers { collides: [u64::MAX; 64], triggers: 0 }, Space::EXTERIOR)
}

/// A block of 10 kg with sides of two meters.
fn block(motion: Motion) -> Body {
    Body {
        shape: Arc::new(Shape::block(Vec3::splat(METER))),
        materials: vec![Material::default()],
        pose: Pose::default(),
        motion,
        mass: Mass { kilograms: 10.0, ..Mass::default() },
        shape_mass: None,
        damping: Damping::default(),
        top_speed: TopSpeed::default(),
        filter: Filter::default(),
        is_trigger: false,
        reports_hits: false,
        starts_held: false,
    }
}

fn one(body: Body) -> System {
    System { bodies: vec![body], joints: Vec::new() }
}

/// A place some meters to the east.
fn east(meters: f32) -> Transform {
    Transform { translation: Vec3::X * meters * METER, ..Transform::IDENTITY }
}

fn add(engine: &mut Engine, motion: Motion, meters: f32, start: Start) -> BodyKey {
    let system = engine.add_as(&one(block(motion)), &east(meters), start);
    engine.bodies(system)[0]
}

#[test]
fn a_body_is_known_in_units_of_the_game() {
    let mut physics: Box<dyn Physics> = Box::new(engine());
    let system = physics.add(&one(block(Motion::Dynamic)), &east(3.0));
    let body = physics.bodies(system)[0];
    physics.change(body, Change::Push { impulse: Vec3::Y * 20.0 * METER, at: None });
    let state = physics.body(body).unwrap();
    assert!(state.velocity.linear.abs_diff_eq(Vec3::Y * 2.0 * METER, 0.5), "{state:?}");
    assert!(state.center.abs_diff_eq(Vec3::X * 3.0 * METER, 1e-2) && state.is_awake);
    assert!((state.kilograms - 10.0).abs() < 0.1, "{state:?}");

    // A hit of 20 kg m/s, 1 m beside the center. The inertia is 1.5 * 10 / 12 * (2² + 2²).
    let at = state.center + Vec3::X * METER;
    physics.change(body, Change::Push { impulse: Vec3::Y * 20.0 * METER, at: Some(at) });
    let spin = physics.body(body).unwrap().velocity.angular;
    assert!(spin.abs_diff_eq(Vec3::Z * 2.0, 0.02), "{spin}");

    physics.remove(system);
    physics.change(body, Change::Wake);
    assert_eq!((physics.body(body), physics.bodies(system).len()), (None, 0));
}

#[test]
fn questions_find_bodies_where_they_are_put() {
    let mut engine = engine();
    let body = add(&mut engine, Motion::Dynamic, 0.0, Start::Awake);
    let ray = |meters: f32| {
        let from = Vec3::new(meters, 0.0, 9.0) * METER;
        Ray { from, to: from - Vec3::Z * 9.0 * METER, sought: Sought::default() }
    };
    assert!(engine.ray(&ray(0.0)).is_some() && engine.ray(&ray(5.0)).is_none());
    engine.change(body, Change::Pose(Pose { position: Vec3::X * 5.0 * METER, rotation: Quat::IDENTITY }));
    assert!(engine.ray(&ray(0.0)).is_none() && engine.ray(&ray(5.0)).is_some());
    engine.change(body, Change::Scale(3.0));
    assert!(engine.ray(&ray(2.5)).is_some());
}

#[test]
fn keys_are_used_again_only_after_a_step() {
    let mut engine = engine();
    let index = |body: BodyKey| slotmap::Key::data(&body).as_ffi() as u32;
    let systems = [0.0, 10.0].map(|meters| engine.add(&one(block(Motion::Dynamic)), &east(meters)));
    for system in systems {
        engine.remove(system);
    }
    assert_eq!(index(add(&mut engine, Motion::Dynamic, 0.0, Start::Awake)), 3);
    engine.step(0.1, &mut Vec::new());
    assert_eq!(index(add(&mut engine, Motion::Dynamic, 10.0, Start::Awake)), 2);
    assert_eq!(index(add(&mut engine, Motion::Dynamic, 20.0, Start::Awake)), 1);
}

#[test]
fn what_rests_together_wakes_together() {
    let mut engine = engine();
    let [near, beside, far] = [0.0, 2.0, 30.0].map(|meters| add(&mut engine, Motion::Dynamic, meters, Start::Resting));
    let awake = |engine: &Engine| [near, beside, far].map(|body| engine.body(body).unwrap().is_awake);
    assert_eq!(awake(&engine), [false; 3]);
    engine.change(beside, Change::Velocity(Velocity { linear: Vec3::Z * METER, ..Velocity::default() }));
    assert_eq!((awake(&engine), engine.awake().len()), ([true, true, false], 0));
    engine.prepare();
    engine.change(beside, Change::Sleep);
    assert_eq!((engine.woken(), engine.tired()), ([near, beside].as_slice(), [beside].as_slice()));
    engine.finish();
    assert!(engine.woken().is_empty() && engine.tired().is_empty());
    assert_eq!((awake(&engine), engine.awake()), ([true, true, false], [near, beside].as_slice()));
    // What is added beside something that is awake does not rest.
    let late = add(&mut engine, Motion::Dynamic, 4.0, Start::Resting);
    assert!(engine.body(late).unwrap().is_awake);
}

#[test]
fn a_floor_that_goes_wakes_only_if_it_is_moved() {
    let mut engine = engine();
    let floor = engine.add(&one(block(Motion::Fixed)), &east(0.0));
    let body = add(&mut engine, Motion::Dynamic, 2.0, Start::Resting);
    engine.hide(floor);
    assert!(!engine.body(body).unwrap().is_awake);
    engine.show(floor, Start::Awake);
    let key = engine.bodies(floor)[0];
    engine.put_quietly(key, Pose { position: Vec3::Y * METER, rotation: Quat::IDENTITY }, Waking::Nobody);
    assert!(!engine.body(body).unwrap().is_awake);
    engine.change(key, Change::Pose(Pose { position: Vec3::Y * 50.0 * METER, rotation: Quat::IDENTITY }));
    assert!(engine.body(body).unwrap().is_awake);
}

#[test]
fn something_fixed_wakes_what_it_leaves_and_what_it_comes_to() {
    let mut engine = engine();
    let floor = add(&mut engine, Motion::Fixed, 0.0, Start::Awake);
    let meters = [-2.0, 2.0, 30.0, 60.0];
    let bodies = meters.map(|meters| add(&mut engine, Motion::Dynamic, meters, Start::Resting));
    let awake = |engine: &Engine| bodies.map(|body| engine.body(body).unwrap().is_awake);
    let to = |meters: f32| Pose { position: Vec3::X * meters * METER, rotation: Quat::IDENTITY };
    // It still touches the second one, but comes nearer: only the first one has nothing beside it now.
    engine.put_quietly(floor, to(1.0), Waking::Changed);
    assert!(awake(&engine)[0] && !awake(&engine)[2]);
    engine.put_quietly(floor, to(28.0), Waking::Changed);
    assert_eq!(awake(&engine), [true, true, true, false]);
}

#[test]
fn bodies_that_are_put_together_weigh_as_much_as_both() {
    let mut engine = engine();
    engine.set_gravity(Vec3::ZERO);
    let [one, other] = [0.0, 2.0].map(|meters| add(&mut engine, Motion::Dynamic, meters, Start::Awake));
    engine.attach(one, &[other], Weighing::Anew);
    engine.step(0.1, &mut Vec::new());
    let state = engine.body(other).unwrap();
    assert!((state.kilograms - 20.0).abs() < 0.2 && state.center.abs_diff_eq(Vec3::X * METER, 0.1), "{state:?}");
    // Both move as one.
    engine.change(one, Change::Pose(Pose { position: Vec3::Z * METER, rotation: Quat::from_rotation_z(1.0) }));
    let place = engine.body(other).unwrap().pose.position / METER;
    assert!(place.abs_diff_eq(Vec3::new(2.0 * 1f32.cos(), 2.0 * 1f32.sin(), 1.0), 1e-3), "{place}");
    engine.detach(other, Weighing::Anew);
    assert!([one, other].iter().all(|body| (engine.body(*body).unwrap().kilograms - 10.0).abs() < 0.1));
}

#[test]
fn what_comes_off_meets_the_others() {
    let mut engine = engine();
    engine.set_gravity(Vec3::ZERO);
    let [one, other] = [0.0, 2.0].map(|meters| add(&mut engine, Motion::Dynamic, meters, Start::Awake));
    engine.attach(one, &[other], Weighing::Anew);
    engine.step(0.1, &mut Vec::new());
    engine.detach(other, Weighing::Anew);
    assert_eq!(engine.new_pairs(), [[other, one]]);
    engine.attach(one, &[other], Weighing::Anew);
    assert!(engine.new_pairs().is_empty());
}

#[test]
fn contacts_are_found_anew_for_what_comes_back() {
    let mut engine = engine();
    let system = engine.add(&one(block(Motion::Dynamic)), &east(0.0));
    let body = engine.bodies(system)[0];
    engine.step(0.1, &mut Vec::new());
    engine.change(body, Change::Motion(Motion::Fixed));
    engine.hide(system);
    engine.step(0.1, &mut Vec::new());
    assert!(!engine.details(body).unwrap().needs_contacts);
    engine.change(body, Change::Motion(Motion::Dynamic));
    engine.show(system, Start::Awake);
    assert!(engine.details(body).unwrap().needs_contacts);
}

#[test]
fn a_held_body_gets_its_mass_back() {
    let mut engine = engine();
    let body = add(&mut engine, Motion::Dynamic, 0.0, Start::Awake);
    engine.change(body, Change::Motion(Motion::Keyframed));
    engine.change(body, Change::Push { impulse: Vec3::Y * METER, at: None });
    let state = engine.body(body).unwrap();
    assert_eq!((state.motion, state.velocity.linear), (Motion::Keyframed, Vec3::ZERO));
    let pose = Pose { position: Vec3::Y * METER, rotation: Quat::from_rotation_z(0.2) };
    engine.change(body, Change::MoveTo { pose, seconds: 0.5 });
    let speed = engine.body(body).unwrap().velocity;
    assert!(speed.linear.abs_diff_eq(Vec3::Y * 2.0 * METER, 0.1) && speed.angular.abs_diff_eq(Vec3::Z * 0.4, 1e-3));
    for (motion, expected) in [(Motion::Fixed, Motion::Fixed), (Motion::Dynamic, Motion::Dynamic)] {
        engine.change(body, Change::Motion(motion));
        assert_eq!(engine.body(body).unwrap().motion, expected);
    }
    assert!((engine.body(body).unwrap().kilograms - 10.0).abs() < 0.1);
}

#[test]
fn a_limb_that_comes_off_has_no_joints() {
    let joint = |bodies| Joint {
        bodies,
        frames: [Pose::default(); 2],
        slide: [Limit::Locked; 3],
        turn: [Limit::Free; 3],
        lean: [None; 2],
        length: None,
        stiffness: 1.0,
        friction: 0.0,
        motor: None,
        strength: None,
    };
    let bodies = vec![block(Motion::Dynamic); 3];
    // The last joint names a body that is not there.
    let joints = [(0, Some(1)), (1, Some(2)), (2, None), (0, Some(9))].map(joint).to_vec();
    let mut engine = engine();
    let system = engine.add(&System { bodies, joints }, &Transform::IDENTITY);
    assert_eq!(engine.group(system).unwrap().joints.len(), 3);
    engine.sever(engine.bodies(system)[1]);
    let left: Vec<_> =
        engine.group(system).unwrap().joints.iter().map(|(first, second, _)| (*first, *second)).collect();
    assert_eq!(left, [(engine.bodies(system)[2], None)]);
}

#[test]
fn a_space_moves_with_the_player() {
    let mut engine = engine();
    engine.set_gravity(Vec3::Z * -5.0 * METER);
    assert_eq!(engine.gravity(), Vec3::Z * -5.0);
    let body = add(&mut engine, Motion::Dynamic, 1040.0, Start::Awake);
    // This one is outside at first, where nobody knows how far.
    let far = add(&mut engine, Motion::Dynamic, 1500.0, Start::Awake);
    let cells = engine.details(body).unwrap().bounds;
    assert!(engine.recenter(Vec3::X * 500.0 * METER).is_empty());
    let moved = engine.details(body).unwrap().bounds;
    assert!(moved.min[0] < cells.min[0] - 7_000 && moved.min[1] == cells.min[1], "{moved:?} after {cells:?}");
    let far = engine.details(far).unwrap().bounds;
    assert!(far.min[0] > moved.min[0] + 7_000 && !far.is_at_border(), "{far:?}");
    assert_eq!(engine.recenter(Vec3::X * -50_000.0 * METER).len(), 2);
}
