//! Where bodies touch, without the game. `f4-oracle` compares the same with the game.

use std::{array, sync::Arc};

use f4_core::maths::Transform;
use f4_physics::{
    Body, BodyKey, Change, Engine, Event, Filter, Layers, METER, Material, Motion, Physics, Pose, Shape, System,
    SystemKey, Velocity,
    body::{Damping, Mass, TopSpeed},
    engine::{
        Space, Start,
        contact::{Found, PointMemory},
    },
    shape::{Mesh, Part, Seams, Triangle},
};
use glam::{Quat, Vec3};

const SECONDS: f32 = 1.0 / 60.0;

fn engine() -> Engine {
    Engine::new(Layers { collides: [u64::MAX; 64], triggers: 0 }, Space::EXTERIOR)
}

/// A block whose sides are as long as this, in meters.
fn block(size: Vec3) -> Arc<Shape> {
    Arc::new(Shape::block(size * 0.5 * METER))
}

/// A body of 10 kg.
fn body(shape: &Arc<Shape>, motion: Motion, is_trigger: bool) -> Body {
    Body {
        shape: Arc::clone(shape),
        materials: vec![Material { friction: 0.5, bounce: 0.25, ..Material::default() }],
        pose: Pose { position: Vec3::ZERO, rotation: Quat::IDENTITY },
        motion,
        mass: Mass { kilograms: 10.0, ..Mass::default() },
        shape_mass: None,
        damping: Damping::default(),
        top_speed: TopSpeed { linear: 100.0 * METER, angular: 30.0 },
        filter: Filter::default(),
        is_trigger,
        reports_hits: false,
        starts_held: false,
    }
}

/// Adds a body at a place in meters.
fn add_body(engine: &mut Engine, shape: &Arc<Shape>, motion: Motion, place: Vec3, is_trigger: bool) -> SystemKey {
    add_made(engine, body(shape, motion, is_trigger), place)
}

fn add_made(engine: &mut Engine, body: Body, place: Vec3) -> SystemKey {
    let place = Transform { translation: place * METER, ..Transform::IDENTITY };
    engine.add(&System { bodies: vec![body], joints: Vec::new() }, &place)
}

fn add(engine: &mut Engine, shape: &Arc<Shape>, motion: Motion, place: Vec3) -> BodyKey {
    let system = add_body(engine, shape, motion, place, false);
    engine.bodies(system)[0]
}

/// Lets time pass without a solver, and returns what touched.
fn step(engine: &mut Engine) -> (Vec<Found>, Vec<Event>) {
    let mut events = Vec::new();
    engine.begin_step(SECONDS, &mut events);
    let found = engine.contacts().found().to_vec();
    engine.go(|motion| motion.go(SECONDS));
    engine.finish();
    (found, events)
}

/// The points of a contact in the order of their places, to the millimeter.
fn places(found: &Found) -> Vec<[i32; 3]> {
    let millimeters = |point: Vec3| point.to_array().map(|number| (number * 1000.0).round() as i32);
    let mut places: Vec<_> = found.contact.points().iter().map(|point| millimeters(point.position)).collect();
    places.sort_unstable();
    places
}

/// A flat floor of two triangles with sides of four meters, whose top is at 0. Something else is beside it.
fn floor() -> Shape {
    let corner = |x: f32, y: f32| Vec3::new(x, y, 0.0) * METER;
    Shape::Mesh(Mesh {
        points: vec![corner(-2.0, -2.0), corner(2.0, -2.0), corner(2.0, 2.0), corner(-2.0, 2.0), corner(9.0, 0.0)],
        triangles: [[0, 1, 2], [0, 2, 3], [1, 4, 2]].map(|corners| Triangle { corners, material: 0 }).to_vec(),
        ..Mesh::default()
    })
}

#[test]
fn a_block_stands_on_four_points() {
    let mut engine = engine();
    let ground = add(&mut engine, &block(Vec3::new(10.0, 10.0, 1.0)), Motion::Fixed, Vec3::new(0.0, 0.0, -0.5));
    let body = add(&mut engine, &block(Vec3::ONE), Motion::Dynamic, Vec3::new(1.0, 0.0, 0.49));
    let (found, _) = step(&mut engine);
    let [found] = &found[..] else { panic!("{found:?}") };
    // Of two solid bodies, the older one is the first.
    assert_eq!((found.bodies, found.is_fixed), ([ground, body], true));
    assert!(found.contact.normal.abs_diff_eq(Vec3::NEG_Z, 1e-5), "{found:?}");
    assert_eq!(places(found), [[500, -500, -10], [500, 500, -10], [1500, -500, -10], [1500, 500, -10]]);
    assert!((found.contact.distance() + 0.01).abs() < 1e-5, "{found:?}");
    assert_eq!((found.grip.friction, found.grip.bounce), (0.5, 0.25));
}

#[test]
fn the_smoother_and_the_bouncier_surface_count() {
    let mut engine = engine();
    let shape = block(Vec3::ONE);
    for (place, friction, bounce) in [(0.0, 0.2, 0.1), (0.9, 0.7, 0.3)] {
        let materials = vec![Material { friction, bounce, ..Material::default() }];
        let body = Body { materials, ..body(&shape, Motion::Dynamic, false) };
        add_made(&mut engine, body, Vec3::X * place);
    }
    let (found, _) = step(&mut engine);
    assert_eq!((found[0].grip.friction, found[0].grip.bounce), (0.2, 0.3));
}

#[test]
fn what_is_out_of_reach_does_not_touch() {
    let mut engine = engine();
    let shape = block(Vec3::ONE);
    add(&mut engine, &shape, Motion::Fixed, Vec3::ZERO);
    let body = add(&mut engine, &shape, Motion::Dynamic, Vec3::Z * 1.2);
    assert_eq!(step(&mut engine).0, []);
    // It comes there within a step.
    engine.change(body, Change::Velocity(Velocity { linear: Vec3::NEG_Z * 12.0 * METER, angular: Vec3::ZERO }));
    let (found, _) = step(&mut engine);
    assert_eq!(found.len(), 1);
    assert!((found[0].contact.distance() - 0.2).abs() < 1e-5, "{found:?}");
}

#[test]
fn points_remember_what_the_solver_says() {
    let mut engine = engine();
    add(&mut engine, &block(Vec3::new(10.0, 10.0, 1.0)), Motion::Fixed, Vec3::NEG_Z * 0.5);
    let body = add(&mut engine, &block(Vec3::ONE), Motion::Dynamic, Vec3::Z * 0.5);
    let memory = |found: &Found| -> Vec<PointMemory> {
        let of = |index: usize| index as f32 + 1.0;
        let all = (0..found.contact.points().len()).map(of);
        all.map(|number| PointMemory { impulse: number, offset: number * 0.1, last: number * 0.01 }).collect()
    };
    engine.begin_step(SECONDS, &mut Vec::new());
    let first = engine.contacts().found()[0];
    assert!(first.contact.is_new && engine.contacts().memory(&first).iter().all(|point| point.impulse == 0.0));
    engine.contacts_mut().remember(&first, &memory(&first), false);
    engine.go(|motion| motion.go(SECONDS));
    engine.finish();

    // It slides so far that the contact is worked out anew. The points move on with what they had.
    engine.change(body, Change::Velocity(Velocity { linear: Vec3::X * 20.0 * METER, angular: Vec3::ZERO }));
    step(&mut engine);
    engine.begin_step(SECONDS, &mut Vec::new());
    let second = engine.contacts().found()[0];
    assert!(!second.contact.is_new && !second.is_kept, "{second:?}");
    assert_eq!(engine.contacts().memory(&second), memory(&first));
    for (old, new) in first.contact.points().iter().zip(second.contact.points()) {
        assert!((new.position - old.position).abs_diff_eq(Vec3::X / 3.0, 1e-4), "{old:?} {new:?}");
    }
}

#[test]
fn a_contact_stays_while_nothing_moves_much() {
    let mut engine = engine();
    add(&mut engine, &block(Vec3::new(10.0, 10.0, 1.0)), Motion::Fixed, Vec3::NEG_Z * 0.5);
    let body = add(&mut engine, &block(Vec3::ONE), Motion::Dynamic, Vec3::Z * 0.5);
    assert!(!step(&mut engine).0[0].is_kept);
    assert!(step(&mut engine).0[0].is_kept);
    engine.change(body, Change::Velocity(Velocity { linear: Vec3::X * 20.0 * METER, angular: Vec3::ZERO }));
    step(&mut engine);
    assert!(!step(&mut engine).0[0].is_kept);
}

#[test]
fn two_flat_triangles_are_one_piece() {
    let mut engine = engine();
    let ground = add(&mut engine, &Arc::new(floor()), Motion::Fixed, Vec3::ZERO);
    let body = add(&mut engine, &block(Vec3::ONE), Motion::Dynamic, Vec3::Z * 0.5);
    let (found, _) = step(&mut engine);
    let [found] = &found[..] else { panic!("{found:?}") };
    // Something solid comes before a mesh.
    assert_eq!((found.bodies, found.pieces[1].piece), ([body, ground], 0));
    assert!(found.contact.normal.abs_diff_eq(Vec3::Z, 1e-5), "{found:?}");
    assert_eq!(places(found), [[-500, -500, 0], [-500, 500, 0], [500, -500, 0], [500, 500, 0]]);
    assert_eq!(found.contact.plate.map(|plate| plate.corners), Some(4));
}

#[test]
fn files_can_say_which_triangles_belong_together_and_lie_inside() {
    let mut engine = engine();
    let Shape::Mesh(mut floor) = floor() else { panic!("no mesh") };
    floor.seams = Some(Seams { joined: vec![false; 3], interior: vec![true, true, false] });
    let ground = Arc::new(Shape::Mesh(floor));
    add(&mut engine, &ground, Motion::Fixed, Vec3::ZERO);
    add(&mut engine, &block(Vec3::ONE), Motion::Dynamic, Vec3::new(0.5, 0.0, 0.5));
    let (found, _) = step(&mut engine);
    let pieces: Vec<_> = found.iter().map(|found| found.pieces[1].piece).collect();
    assert_eq!(pieces, [0, 1]);
    // Only the corners of the block count that are over the triangle, and not where its sides cross.
    assert_eq!(places(&found[0]), [[0, -500, 0], [1000, -500, 0], [1000, 500, 0]]);
    assert_eq!(places(&found[1]), [[0, 500, 0]]);
}

#[test]
fn parts_touch_in_their_order() {
    let mut engine = engine();
    let leg = block(Vec3::new(0.2, 0.2, 1.0));
    let part = |x: f32| Part {
        shape: Arc::clone(&leg),
        place: Transform { translation: Vec3::X * x * METER, ..Transform::IDENTITY },
        material: 0,
    };
    let table = Arc::new(Shape::Compound([-1.0, 1.0, 0.0].map(part).to_vec()));
    let ground = add(&mut engine, &Arc::new(floor()), Motion::Fixed, Vec3::ZERO);
    let body = add(&mut engine, &table, Motion::Dynamic, Vec3::Z * 0.5);
    let other = add(&mut engine, &leg, Motion::Dynamic, Vec3::new(0.0, 0.2, 0.5));
    let (found, _) = step(&mut engine);
    let all: Vec<_> = found.iter().map(|found| (found.bodies, found.pieces.map(|piece| piece.part))).collect();
    let wanted = [
        // What moves comes before what is fixed.
        ([other, body], [None, Some(2)]),
        ([body, ground], [Some(0), None]),
        ([body, ground], [Some(1), None]),
        ([body, ground], [Some(2), None]),
        ([other, ground], [None, None]),
    ];
    assert_eq!(all, wanted);
}

#[test]
fn new_pairs_come_after_known_ones() {
    let mut engine = engine();
    let shape = block(Vec3::ONE);
    let ground = add(&mut engine, &block(Vec3::new(20.0, 20.0, 1.0)), Motion::Fixed, Vec3::NEG_Z * 0.5);
    let [early, late] =
        [-3.0, 3.0].map(|x| add_body(&mut engine, &shape, Motion::Dynamic, Vec3::new(x, 0.0, 0.5), false));
    let [early_body, late_body] = [early, late].map(|system| engine.bodies(system)[0]);
    engine.hide(early);
    step(&mut engine);
    engine.show(early, Start::Awake);
    let bodies = |found: &[Found]| -> Vec<_> { found.iter().map(|found| found.bodies).collect() };
    let (found, _) = step(&mut engine);
    assert_eq!(bodies(&found), [[ground, late_body], [ground, early_body]]);
    let (found, _) = step(&mut engine);
    assert_eq!(bodies(&found), [[ground, early_body], [ground, late_body]]);
}

#[test]
fn a_trigger_holds_what_is_in_it_until_the_boxes_are_apart() {
    let mut engine = engine();
    let shape = block(Vec3::ONE);
    let trigger = add_body(&mut engine, &shape, Motion::Fixed, Vec3::ZERO, true);
    let trigger = engine.bodies(trigger)[0];
    let body = add(&mut engine, &shape, Motion::Dynamic, Vec3::X * 0.9);
    let (found, events) = step(&mut engine);
    assert_eq!((found, events), (Vec::new(), vec![Event::Entered { trigger, body }]));
    engine.change(body, Change::Velocity(Velocity { linear: Vec3::X * 6.0 * METER, angular: Vec3::ZERO }));
    // It goes 10 cm in each step, and is noticed as long as its box reaches the trigger.
    let events: [Vec<Event>; 5] = array::from_fn(|_| step(&mut engine).1);
    let last = events.iter().position(|events| !events.is_empty());
    assert!(last.is_some_and(|step| step > 1), "{events:?}");
    assert_eq!(events.concat(), [Event::Left { trigger, body }]);
}

#[test]
fn what_is_switched_off_has_no_pairs() {
    let mut engine = engine();
    let shape = block(Vec3::ONE);
    add(&mut engine, &shape, Motion::Dynamic, Vec3::ZERO);
    let body = add(&mut engine, &shape, Motion::Dynamic, Vec3::X * 0.9);
    engine.change(body, Change::Filter(Filter { is_off: true, ..Filter::default() }));
    assert_eq!(step(&mut engine).0, []);
    assert_eq!(engine.contacts().pairs().len(), 0);
    engine.change(body, Change::Filter(Filter::default()));
    assert_eq!(step(&mut engine).0.len(), 1);
}

#[test]
fn what_is_gone_touches_nothing() {
    let mut engine = engine();
    let shape = block(Vec3::ONE);
    add(&mut engine, &shape, Motion::Fixed, Vec3::ZERO);
    let system = add_body(&mut engine, &shape, Motion::Dynamic, Vec3::X * 0.9, false);
    assert_eq!(step(&mut engine).0.len(), 1);
    engine.hide(system);
    assert_eq!(step(&mut engine).0, []);
    assert_eq!(engine.contacts().pairs().len(), 0);
    engine.show(system, Start::Awake);
    let (found, _) = step(&mut engine);
    assert!(found.len() == 1 && found[0].contact.is_new, "{found:?}");
    engine.remove(system);
    assert_eq!(step(&mut engine).0, []);
}
