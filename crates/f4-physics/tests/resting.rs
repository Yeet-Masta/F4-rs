//! What rests, what wakes it, and what some surfaces do, without the game. `f4-oracle` compares the same with the game.

use std::sync::Arc;

use f4_core::maths::Transform;
use f4_physics::{
    Body, BodyKey, Change, Engine, Event, Filter, Layers, METER, Material, Motion, Physics, Pose, Shape, System,
    SystemKey, Velocity,
    body::{Damping, Mass, TopSpeed},
    engine::{
        Space, Weighing,
        grid::Box16,
        rules::{Belt, Heft, Rules, Soft, Strongest},
        solver::{Hold, Movers, Pace},
    },
    shape::{Mesh, Part, Triangle},
};
use glam::{Quat, Vec3};

const SECONDS: f32 = 1.0 / 60.0;

fn engine() -> Engine {
    Engine::new(Layers { collides: [u64::MAX; 64], triggers: 0 }, Space::EXTERIOR)
}

fn body(shape: Shape, motion: Motion) -> Body {
    Body {
        shape: Arc::new(shape),
        materials: vec![Material { friction: 0.5, ..Material::default() }],
        pose: Pose { position: Vec3::ZERO, rotation: Quat::IDENTITY },
        motion,
        mass: Mass { kilograms: 10.0, ..Mass::default() },
        shape_mass: None,
        damping: Damping::default(),
        top_speed: TopSpeed { linear: 100.0 * METER, angular: 30.0 },
        filter: Filter::default(),
        is_trigger: false,
        reports_hits: false,
        starts_held: false,
    }
}

/// A block whose sides are as long as this, in meters.
fn block(size: Vec3) -> Shape {
    Shape::block(size * 0.5 * METER)
}

/// Adds a body at a place in meters.
fn add(engine: &mut Engine, body: Body, place: Vec3) -> (SystemKey, BodyKey) {
    let place = Transform { translation: place * METER, ..Transform::IDENTITY };
    let system = engine.add(&System { bodies: vec![body], joints: Vec::new() }, &place);
    (system, engine.bodies(system)[0])
}

/// Adds a floor whose top is at 0.
fn add_floor(engine: &mut Engine) -> (SystemKey, BodyKey) {
    add(engine, body(block(Vec3::new(20.0, 20.0, 1.0)), Motion::Fixed), Vec3::NEG_Z * 0.5)
}

/// Adds a block with sides of a meter that lies at a place on the floor, on so many others.
fn add_block(engine: &mut Engine, x: f32, layer: usize) -> (SystemKey, BodyKey) {
    add(engine, body(block(Vec3::ONE), Motion::Dynamic), Vec3::new(x, 0.0, 0.5 + layer as f32))
}

/// Lets time pass, and returns what happened.
fn steps(engine: &mut Engine, count: usize) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..count {
        engine.step(SECONDS, &mut events);
    }
    events
}

/// Where a body is, in meters.
fn place(engine: &Engine, body: BodyKey) -> Vec3 {
    engine.motion(body).unwrap().center
}

fn rests(engine: &Engine, body: BodyKey) -> bool {
    engine.details(body).unwrap().is_resting()
}

/// The boxes of a body in the next step and in the last one.
fn boxes(engine: &Engine, body: BodyKey) -> (Box16, Box16) {
    let body = engine.details(body).unwrap();
    (body.bounds, body.last_bounds)
}

fn fast(velocity: Vec3) -> Change {
    Change::Velocity(Velocity { linear: velocity * METER, angular: Vec3::ZERO })
}

#[test]
fn a_pile_rests_as_a_whole_and_wakes_as_a_whole() {
    let mut engine = engine();
    add_floor(&mut engine);
    let pile = [0, 1, 2].map(|layer| add_block(&mut engine, 0.0, layer).1);
    let (_, aside) = add_block(&mut engine, 5.0, 0);
    let mut rested = Vec::new();
    for _ in 0..200 {
        steps(&mut engine, 1);
        rested.extend_from_slice(engine.rested());
        // None rests alone.
        assert!(pile.iter().all(|&body| rests(&engine, body) == rests(&engine, pile[0])));
    }
    rested.sort_unstable();
    assert_eq!(rested, [pile[0], pile[1], pile[2], aside]);
    assert!(engine.awake().is_empty() && engine.pushes().is_empty());

    engine.change(pile[2], Change::Push { impulse: Vec3::X * METER, at: None });
    steps(&mut engine, 1);
    let mut roused = engine.roused().to_vec();
    roused.sort_unstable();
    assert_eq!(roused, pile);
    // What lies beside them on the same floor goes on resting.
    assert!(rests(&engine, aside));
    steps(&mut engine, 1);
    assert!(engine.roused().is_empty());
}

#[test]
fn nobody_hears_that_something_woke_which_is_gone() {
    let mut engine = engine();
    add_floor(&mut engine);
    let [(system, goes), (_, stays)] = [0, 1].map(|layer| add_block(&mut engine, 0.0, layer));
    steps(&mut engine, 200);
    engine.change(goes, Change::Wake);
    engine.prepare();
    assert_eq!(engine.woken(), [goes, stays]);
    engine.remove(system);
    steps(&mut engine, 1);
    assert_eq!(engine.roused(), [stays]);
}

#[test]
fn what_comes_near_wakes_what_rests() {
    let mut engine = engine();
    add_floor(&mut engine);
    let (_, lies) = add_block(&mut engine, 0.0, 0);
    steps(&mut engine, 200);
    assert!(rests(&engine, lies));
    let (_, comes) = add_block(&mut engine, 4.0, 0);
    engine.change(comes, fast(Vec3::NEG_X * 6.0));
    let mut wakes_at = None;
    for _ in 0..60 {
        steps(&mut engine, 1);
        if engine.roused().contains(&lies) {
            assert_eq!(wakes_at, None, "it wakes once");
            wakes_at = Some(place(&engine, comes).x);
        }
    }
    // It wakes shortly before both touch, which is at 1 meter.
    assert!(wakes_at.is_some_and(|x| (1.0..1.3).contains(&x)), "{wakes_at:?}");
    assert!(place(&engine, lies).x < -0.1);
}

#[test]
fn a_lift_takes_along_what_rests_on_it() {
    let mut engine = engine();
    let (_, lift) = add(&mut engine, body(block(Vec3::new(20.0, 20.0, 1.0)), Motion::Keyframed), Vec3::NEG_Z * 0.5);
    let blocks = [0.0, 5.0].map(|x| add_block(&mut engine, x, 0).1);
    steps(&mut engine, 200);
    assert!(blocks.iter().all(|&body| rests(&engine, body)) && rests(&engine, lift));
    // All three rest together, so that one wakes the others.
    engine.change(lift, fast(Vec3::Z * 0.5));
    steps(&mut engine, 60);
    for body in blocks {
        assert!((place(&engine, body).z - 1.0).abs() < 0.02, "{}", place(&engine, body));
    }
}

#[test]
fn a_trigger_hears_nothing_of_who_falls_asleep_in_it() {
    let mut engine = engine();
    add_floor(&mut engine);
    let notices = Body { is_trigger: true, ..body(block(Vec3::splat(2.0)), Motion::Fixed) };
    let (_, trigger) = add(&mut engine, notices, Vec3::Z);
    let (system, falls) = add_block(&mut engine, 0.0, 1);
    let events = steps(&mut engine, 300);
    assert!(rests(&engine, falls));
    assert_eq!(events, [Event::Entered { trigger, body: falls }]);
    engine.change(falls, Change::Wake);
    assert_eq!(steps(&mut engine, 300), []);
    engine.hide(system);
    assert_eq!(steps(&mut engine, 2), [Event::Left { trigger, body: falls }]);
}

/// A joint that says which bodies it holds, and does nothing to them.
struct Rope([[BodyKey; 2]; 1]);

impl Hold for Rope {
    fn hold(&mut self, _: usize, _: &Pace, _: &mut Movers) {}

    fn joined(&self) -> &[[BodyKey; 2]] {
        &self.0
    }
}

#[test]
fn what_a_joint_holds_rests_together() {
    let mut engine = engine();
    add_floor(&mut engine);
    let [one, other] = [0.0, 5.0].map(|x| add_block(&mut engine, x, 0).1);
    // The second one begins to lie still later.
    engine.change(other, fast(Vec3::X * 4.0));
    let mut rope = Rope([[one, other]]);
    let mut step = |engine: &mut Engine| {
        engine.begin_step(SECONDS, &mut Vec::new());
        engine.solve(&mut rope);
        engine.finish();
        [one, other].map(|body| rests(engine, body))
    };
    let all: Vec<_> = (0..300).map(|_| step(&mut engine)).collect();
    assert!(all.iter().all(|[one, other]| one == other) && all[299] == [true; 2]);
    engine.change(other, Change::Wake);
    assert_eq!(step(&mut engine), [false; 2]);
}

#[test]
fn two_that_are_tied_while_they_rest_wake_together() {
    let mut engine = engine();
    add_floor(&mut engine);
    let [one, other, last] = [0.0, 4.0, 8.0].map(|x| add_block(&mut engine, x, 0).1);
    steps(&mut engine, 100);
    engine.tie([one, other]);
    engine.change(one, Change::Wake);
    steps(&mut engine, 1);
    assert_eq!([one, other, last].map(|body| rests(&engine, body)), [false, false, true]);
    // If one is awake, the other one wakes at once.
    engine.tie([last, one]);
    steps(&mut engine, 1);
    assert!(!rests(&engine, last));
}

#[test]
fn what_should_rest_does_at_once_if_it_may() {
    let mut engine = engine();
    let [flies, never] = [0.0, 50.0].map(|x| add_block(&mut engine, x, 9).1);
    engine.allow_rest(never, false);
    steps(&mut engine, 3);
    for body in [flies, never] {
        engine.change(body, Change::Sleep);
    }
    steps(&mut engine, 1);
    assert_eq!([flies, never].map(|body| rests(&engine, body)), [true, false]);
    // It hangs in the air until something wakes it.
    let height = place(&engine, flies).z;
    steps(&mut engine, 100);
    assert_eq!((place(&engine, flies).z, engine.motion(flies).unwrap().velocity), (height, Vec3::ZERO));
}

#[test]
fn bodies_are_told_in_the_order_in_which_they_were_added() {
    let mut engine = engine();
    engine.set_gravity(Vec3::ZERO);
    let [one, part, other] = [(0.0, 0), (0.0, 2), (3.0, 0)].map(|(x, layer)| add_block(&mut engine, x, layer).1);
    engine.attach(one, &[part], Weighing::Anew);
    steps(&mut engine, 3);
    for body in [other, part] {
        engine.change(body, Change::Sleep);
    }
    steps(&mut engine, 1);
    assert_eq!(engine.rested(), [one, part, other]);
}

#[test]
fn what_rests_takes_no_room_where_it_would_have_gone() {
    let mut engine = engine();
    engine.set_gravity(Vec3::ZERO);
    let (_, flies) = add_block(&mut engine, 0.0, 9);
    engine.change(flies, fast(Vec3::X * 60.0));
    steps(&mut engine, 2);
    // Its box reaches as far as it can come in the next step, which is a meter.
    let (bounds, last_bounds) = boxes(&engine, flies);
    assert_ne!(bounds, last_bounds);
    engine.change(flies, Change::Sleep);
    steps(&mut engine, 1);
    assert!(rests(&engine, flies));
    let (bounds, last_bounds) = boxes(&engine, flies);
    assert_eq!(bounds, last_bounds);
}

/// Lets a block lie on a floor whose surface has rules, and returns it.
fn on_surface(rules: Rules) -> (Engine, BodyKey, BodyKey) {
    let mut engine = engine();
    let (_, floor) = add_floor(&mut engine);
    engine.set_rules(floor, 0, rules);
    let (_, lies) = add_block(&mut engine, 0.0, 0);
    (engine, floor, lies)
}

#[test]
fn a_belt_takes_along_what_lies_on_it() {
    let belt = |speed: f32| Rules { belt: Some(Belt::Straight { velocity: Vec3::X * speed }), ..Rules::default() };
    let (mut engine, floor, lies) = on_surface(belt(1.5));
    steps(&mut engine, 120);
    let start = place(&engine, lies).x;
    steps(&mut engine, 60);
    assert!((place(&engine, lies).x - start - 1.5).abs() < 0.01, "{start} {}", place(&engine, lies));
    // Another speed counts at once, and a belt that stands still lets it rest. One that starts again wakes it.
    engine.set_rules(floor, 0, belt(-1.0));
    steps(&mut engine, 60);
    assert!((engine.motion(lies).unwrap().velocity.x + 1.0).abs() < 0.01);
    engine.set_rules(floor, 0, Rules::default());
    steps(&mut engine, 120);
    assert!(rests(&engine, lies));
    engine.set_rules(floor, 0, belt(1.0));
    steps(&mut engine, 60);
    assert!(!rests(&engine, lies) && engine.motion(lies).unwrap().velocity.x > 0.9);
}

#[test]
fn a_belt_lets_go_of_what_comes_to_its_end() {
    let (mut engine, _, lies) =
        on_surface(Rules { belt: Some(Belt::Straight { velocity: Vec3::X * 2.0 }), ..Rules::default() });
    let start = Pose { position: Vec3::new(8.0, 0.0, 0.5) * METER, rotation: Quat::IDENTITY };
    engine.change(lies, Change::Pose(start));
    steps(&mut engine, 120);
    // What lies on it is found anew on the way. So it tips over the end, and does not go on as if the floor did.
    let motion = engine.motion(lies).unwrap();
    assert!(motion.center.z < 0.0 && motion.axes.y > 0.1, "{} {}", motion.center, motion.axes);
}

#[test]
fn a_soft_surface_pushes_out_slowly() {
    let way_after = |rules: Rules| {
        let (mut engine, _, lies) = on_surface(rules);
        engine.set_gravity(Vec3::ZERO);
        let pose = Pose { position: Vec3::Z * 0.2 * METER, rotation: Quat::IDENTITY };
        engine.change(lies, Change::Pose(pose));
        steps(&mut engine, 10);
        place(&engine, lies).z - 0.2
    };
    let soft = Rules { soft: Some(Soft { force: 1.0, damping: 1.0, way_out: 0.1 }), ..Rules::default() };
    let [hard, soft] = [Rules::default(), soft].map(way_after);
    assert!(hard > 0.1 && (0.01..hard * 0.5).contains(&soft), "{hard} {soft}");
}

#[test]
fn a_push_that_is_too_hard_is_cut_and_told() {
    let rules = Rules { strongest: Some(Strongest { impulse: 0.1, left: 0.0 }), ..Rules::default() };
    let (mut engine, floor, lies) = on_surface(rules);
    engine.allow_rest(lies, false);
    steps(&mut engine, 30);
    // Its weight is 1.6 in each step, so it breaks through.
    assert!(place(&engine, lies).z < 0.3, "{}", place(&engine, lies));
    let [exceeded] = engine.exceeded() else { panic!("{:?}", engine.exceeded()) };
    assert!(exceeded.bodies == [floor, lies] && exceeded.impulse > 0.1, "{exceeded:?}");
}

#[test]
fn debris_bounces_off_what_is_heavy() {
    let speeds_after = |hefts: [Option<Heft>; 2]| {
        let mut engine = engine();
        engine.set_gravity(Vec3::ZERO);
        let [comes, stands] = [0.0, 1.5].map(|x| add_block(&mut engine, x, 0).1);
        for (body, heft) in [comes, stands].into_iter().zip(hefts) {
            engine.set_rules(body, 0, Rules { heft, ..Rules::default() });
        }
        engine.change(comes, fast(Vec3::X * 2.0));
        steps(&mut engine, 60);
        [comes, stands].map(|body| engine.motion(body).unwrap().velocity.x)
    };
    let [comes, stands] = speeds_after([None; 2]);
    assert!((comes - 1.0).abs() < 0.01 && (stands - 1.0).abs() < 0.01, "{comes} {stands}");
    // Three times as heavy: both go on together at 3 / 4 of the speed.
    let [comes, stands] = speeds_after([Some(Heft::Heavy { factor: 3.0 }), Some(Heft::Debris)]);
    assert!((comes - 1.5).abs() < 0.02 && (stands - 1.5).abs() < 0.02, "{comes} {stands}");
}

/// A square of 10 meters whose front is above it.
fn square() -> Shape {
    let corner = |x: f32, y: f32| Vec3::new(x, y, 0.0) * 5.0 * METER;
    let triangle = |corners: [u32; 3]| Triangle { corners, material: 0 };
    Shape::Mesh(Mesh {
        points: vec![corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)],
        triangles: vec![triangle([0, 1, 2]), triangle([0, 2, 3])],
        ..Mesh::default()
    })
}

#[test]
fn triangles_stop_only_what_comes_from_their_front() {
    for (from, goes_through) in [(1.0, false), (-1.0, true)] {
        let mut engine = engine();
        engine.set_gravity(Vec3::ZERO);
        add(&mut engine, body(square(), Motion::Fixed), Vec3::ZERO);
        let (_, comes) = add(&mut engine, body(block(Vec3::splat(0.5)), Motion::Dynamic), Vec3::Z * from);
        engine.change(comes, fast(Vec3::NEG_Z * from * 2.0));
        steps(&mut engine, 60);
        let goes = place(&engine, comes).z * from < 0.0;
        assert_eq!(goes, goes_through, "from {from}: {}", place(&engine, comes));
    }
}

#[test]
fn a_falling_triangle_is_stopped_only_at_its_front() {
    // Of two that have several pieces, the one that can move comes first.
    let part = |x: f32| {
        let place = Transform { translation: Vec3::X * x * METER, ..Transform::IDENTITY };
        Part { shape: Arc::new(block(Vec3::ONE)), place, material: 0 }
    };
    for (speed, goes_through) in [(2.0_f32, false), (-2.0, true)] {
        let mut engine = engine();
        engine.set_gravity(Vec3::ZERO);
        let (_, falls) = add(&mut engine, body(square(), Motion::Dynamic), Vec3::Z * -speed.signum() * 1.5);
        add(&mut engine, body(Shape::Compound(vec![part(-1.0), part(1.0)]), Motion::Fixed), Vec3::ZERO);
        engine.change(falls, fast(Vec3::Z * speed));
        steps(&mut engine, 90);
        let goes = place(&engine, falls).z * speed > 0.0;
        assert_eq!(goes, goes_through, "at {speed}: {}", place(&engine, falls));
    }
}
