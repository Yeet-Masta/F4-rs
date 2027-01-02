//! How bodies fall, hit each other, slide and lie, without the game. `f4-oracle` compares the same with the game.

use std::sync::Arc;

use f4_core::maths::Transform;
use f4_physics::{
    Body, BodyKey, Change, Engine, Filter, Layers, METER, Material, Motion, Physics, Pose, Shape, System, Velocity,
    body::{Damping, Mass, TopSpeed},
    engine::{
        Space,
        solver::{Hold, Movers, Pace},
    },
};
use glam::{Quat, Vec3};

const SECONDS: f32 = 1.0 / 60.0;
const GRAVITY: f32 = 9.81;
const KILOGRAMS: f32 = 10.0;

fn engine() -> Engine {
    Engine::new(Layers { collides: [u64::MAX; 64], triggers: 0 }, Space::EXTERIOR)
}

fn body(shape: Shape, motion: Motion, material: Material) -> Body {
    Body {
        shape: Arc::new(shape),
        materials: vec![material],
        pose: Pose { position: Vec3::ZERO, rotation: Quat::IDENTITY },
        motion,
        mass: Mass { kilograms: KILOGRAMS, ..Mass::default() },
        shape_mass: None,
        damping: Damping::default(),
        top_speed: TopSpeed { linear: 100.0 * METER, angular: 30.0 },
        filter: Filter::default(),
        is_trigger: false,
        reports_hits: false,
        starts_held: false,
    }
}

/// Adds a body at a place in meters.
fn add(engine: &mut Engine, body: Body, place: Vec3) -> BodyKey {
    let place = Transform { translation: place * METER, ..Transform::IDENTITY };
    let system = engine.add(&System { bodies: vec![body], joints: Vec::new() }, &place);
    engine.bodies(system)[0]
}

fn surface(friction: f32, bounce: f32) -> Material {
    Material { friction, bounce, ..Material::default() }
}

/// A block whose sides are as long as this, in meters.
fn block(size: Vec3) -> Shape {
    Shape::block(size * 0.5 * METER)
}

/// A ball with a radius in meters.
fn ball(radius: f32) -> Shape {
    Shape::Sphere { center: Vec3::ZERO, radius: radius * METER }
}

/// Adds a floor whose top is at 0.
fn add_floor(engine: &mut Engine, material: Material) -> BodyKey {
    add(engine, body(block(Vec3::new(20.0, 20.0, 1.0)), Motion::Fixed, material), Vec3::NEG_Z * 0.5)
}

/// Lets time pass.
fn steps(engine: &mut Engine, count: usize) {
    for _ in 0..count {
        engine.step(SECONDS, &mut Vec::new());
    }
}

/// Where a body is, in meters.
fn place(engine: &Engine, body: BodyKey) -> Vec3 {
    engine.motion(body).unwrap().center
}

#[test]
fn things_fall_faster_in_each_round() {
    let mut engine = engine();
    let falls = add(&mut engine, body(ball(0.1), Motion::Dynamic, surface(0.5, 0.0)), Vec3::ZERO);
    // What is slow is calmed, so it has to fly.
    engine.change(falls, Change::Velocity(Velocity { linear: Vec3::X * METER, angular: Vec3::ZERO }));
    steps(&mut engine, 1);
    // A quarter of the speed of a step comes with each of the four rounds: on the way, it is (1 + 2 + 3 + 4) / 16 of it.
    let speed = -GRAVITY * SECONDS;
    assert!((engine.motion(falls).unwrap().velocity.z - speed).abs() < 1e-6);
    assert!((place(&engine, falls).z - speed * SECONDS * 0.625).abs() < 1e-6, "{:?}", place(&engine, falls));
}

#[test]
fn a_block_lies_on_the_floor_with_its_whole_weight() {
    let mut engine = engine();
    let floor = add_floor(&mut engine, surface(0.5, 0.0));
    let lies = add(&mut engine, body(block(Vec3::ONE), Motion::Dynamic, surface(0.5, 0.0)), Vec3::Z * 0.5);
    // What rests is not pushed any more.
    engine.allow_rest(lies, false);
    steps(&mut engine, 1);
    assert!(engine.pushes()[0].begins);
    steps(&mut engine, 120);
    assert!(place(&engine, lies).abs_diff_eq(Vec3::Z * 0.5, 0.005), "{:?}", place(&engine, lies));
    let [push] = engine.pushes() else { panic!("{:?}", engine.pushes()) };
    assert_eq!((push.bodies, push.begins, push.held), ([floor, lies], false, 1.0));
    // What hardly moves is calmed, which takes 0.4905 of the 9.81 meters a second.
    let weight = KILOGRAMS * (GRAVITY - 0.4905) * SECONDS;
    assert!((push.impulse - weight).abs() < weight * 0.01, "{push:?}");
    // The normal goes from the second body to the first, and all corners carry the same.
    assert!(push.normal.abs_diff_eq(Vec3::NEG_Z, 1e-5) && push.point.abs_diff_eq(Vec3::ZERO, 0.05), "{push:?}");
}

#[test]
fn a_step_without_time_changes_nothing() {
    let mut engine = engine();
    add_floor(&mut engine, surface(0.5, 0.0));
    let falls = add(&mut engine, body(block(Vec3::ONE), Motion::Dynamic, surface(0.5, 0.0)), Vec3::Z * 0.5);
    steps(&mut engine, 2);
    let before = engine.motion(falls).cloned().unwrap();
    engine.step(0.0, &mut Vec::new());
    let after = engine.motion(falls).unwrap();
    assert_eq!((after.center, after.velocity, engine.pushes()), (before.center, before.velocity, &[][..]));
    steps(&mut engine, 60);
    assert!(place(&engine, falls).abs_diff_eq(Vec3::Z * 0.5, 0.005), "{:?}", place(&engine, falls));
}

#[test]
fn a_block_slides_as_far_as_friction_lets_it() {
    for friction in [0.25, 0.5] {
        let mut engine = engine();
        add_floor(&mut engine, surface(1.0, 0.0));
        let flat = block(Vec3::new(1.0, 1.0, 0.2));
        let slides = add(&mut engine, body(flat, Motion::Dynamic, surface(friction, 0.0)), Vec3::Z * 0.1);
        steps(&mut engine, 10);
        engine.change(slides, Change::Velocity(Velocity { linear: Vec3::X * 2.0 * METER, angular: Vec3::ZERO }));
        let start = place(&engine, slides).x;
        steps(&mut engine, 120);
        let (way, expected) = (place(&engine, slides).x - start, 2.0 * 2.0 / (2.0 * friction * GRAVITY));
        assert!((way - expected).abs() < expected * 0.1, "{way} meters and not {expected}");
        assert!(engine.motion(slides).unwrap().velocity.length() < 1e-3);
    }
}

#[test]
fn a_ball_bounces_with_a_part_of_its_speed() {
    for bounce in [0.0, 0.5, 0.8] {
        let mut engine = engine();
        add_floor(&mut engine, surface(0.5, 0.0));
        let jumps = add(&mut engine, body(ball(0.1), Motion::Dynamic, surface(0.5, bounce)), Vec3::Z * 1.1);
        // It comes down after 0.45 seconds, and is up again as long after that as it bounces.
        steps(&mut engine, 30);
        let highest = (0..40).map(|_| {
            steps(&mut engine, 1);
            place(&engine, jumps).z - 0.1
        });
        let highest = highest.fold(0.0, f32::max);
        assert!((highest - bounce * bounce).abs() < 0.07, "{bounce}: {highest}");
    }
}

#[test]
fn what_is_deep_comes_out_slowly() {
    let mut engine = engine();
    engine.set_gravity(Vec3::ZERO);
    add_floor(&mut engine, surface(0.5, 0.0));
    let deep = add(&mut engine, body(block(Vec3::ONE), Motion::Dynamic, surface(0.5, 0.0)), Vec3::Z * 0.3);
    let mut last = place(&engine, deep).z;
    for _ in 0..40 {
        steps(&mut engine, 1);
        let now = place(&engine, deep).z;
        // A twentieth of 20 centimeters are one, and never more than a meter comes out in a second.
        assert!((-1e-4..0.0105).contains(&(now - last)), "{last} {now}");
        last = now;
    }
    assert!((0.44..0.5).contains(&last), "{last}");
}

#[test]
fn both_get_the_same_push() {
    let mut engine = engine();
    engine.set_gravity(Vec3::ZERO);
    let mut add = |place: f32, speed: f32| {
        let key = add(&mut engine, body(ball(0.5), Motion::Dynamic, surface(0.0, 0.0)), Vec3::X * place);
        engine.change(key, Change::Velocity(Velocity { linear: Vec3::X * speed * METER, angular: Vec3::ZERO }));
        key
    };
    let bodies = [add(0.0, 3.0), add(1.1, -1.0)];
    steps(&mut engine, 10);
    // Nothing bounces, so both go on together.
    for body in bodies {
        let velocity = engine.motion(body).unwrap().velocity;
        assert!(velocity.abs_diff_eq(Vec3::X, 0.02), "{velocity}");
    }
}

/// Holds all that moves at its height, and counts how often it was asked.
#[derive(Default)]
struct Hook {
    rounds: Vec<usize>,
    body: Option<usize>,
}

impl Hold for Hook {
    fn hold(&mut self, round: usize, _: &Pace, movers: &mut Movers) {
        self.rounds.push(round);
        let Some(body) = self.body else { return };
        let [mut held, still] = movers.pair([body, 0]);
        held.velocity.z = 0.0;
        movers.set_pair([body, 0], [held, still]);
    }
}

#[test]
fn a_joint_can_hold_something_in_each_round() {
    let mut engine = engine();
    let hangs = add(&mut engine, body(ball(0.1), Motion::Dynamic, surface(0.5, 0.0)), Vec3::ZERO);
    // It would rest soon, as it does not move.
    engine.allow_rest(hangs, false);
    let mut hook = Hook { body: Some(1), ..Hook::default() };
    for _ in 0..30 {
        engine.begin_step(SECONDS, &mut Vec::new());
        engine.solve(&mut hook);
        engine.finish();
    }
    assert_eq!(hook.rounds[..8], [0, 1, 2, 3, 0, 1, 2, 3]);
    assert_eq!(place(&engine, hangs).z, 0.0);
}

#[test]
fn many_things_come_to_lie_in_several_cells() {
    let mut engine = engine();
    add_floor(&mut engine, surface(0.5, 0.2));
    // Forty blocks are too many for one cell.
    let blocks: Vec<_> = (0..40)
        .map(|index| {
            let [column, row, layer] = [index % 4, index / 4 % 5, index / 20].map(|number| number as f32);
            let place = Vec3::new(column * 1.2 - 2.0, row * 1.2 - 2.0, 0.6 + layer * 1.1);
            add(&mut engine, body(block(Vec3::ONE), Motion::Dynamic, surface(0.5, 0.2)), place)
        })
        .collect();
    steps(&mut engine, 30);
    assert!(engine.cells().filter(|(_, motions)| !motions.is_empty()).count() > 1);
    steps(&mut engine, 200);
    assert!(engine.awake().is_empty());
    for (index, block) in blocks.into_iter().enumerate() {
        let (height, motion) = (0.5 + (index / 20) as f32, engine.motion(block).unwrap());
        assert!((motion.center.z - height).abs() < 0.03 && motion.velocity.length() < 0.02, "{index}: {motion:?}");
    }
}
