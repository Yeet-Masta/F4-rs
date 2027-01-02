use std::sync::Arc;

use f4_core::{maths::Transform, name::Name, random::Random};
use f4_forms::FormId;
use f4_physics::{
    Body, BodyKey, Change, Engine, Filter, Layers, METER, Motion, Physics, Pose, Shape, System, SystemKey, Velocity,
    body::{Damping, Mass, TopSpeed},
    engine::{
        Start, Waking,
        carry::{Pull, Spring},
    },
    shape::Material,
};
use f4_save::change::ReferenceChanges;
use glam::{Mat3, Quat, Vec2, Vec3};

use super::{
    CellPhysics, Command, Commands, Listener, Moment, Pace, PhysicsWindSettings, Steps, Stir, Winds,
    rest::{self, Branch, Kind, Task, Thing},
};
use crate::{
    body::{Blueprint, Bodies, Leader, Node, Tie, TieFlags},
    weather::Gusts,
};

pub(super) const FRAME: f32 = 1.0 / 60.0;

pub(super) fn outside() -> CellPhysics {
    CellPhysics::outside(Layers { collides: [u64::MAX; 64], triggers: 0 }, Vec3::ZERO)
}

/// Adds a ball of 10 kilograms and half a meter.
pub(super) fn ball(physics: &mut CellPhysics, place: Vec3) -> BodyKey {
    let system = add(physics, place, Motion::Dynamic);
    physics.engine.bodies(system)[0]
}

/// Adds such a ball, or something flat and a meter thick that never moves.
pub(super) fn add(physics: &mut CellPhysics, place: Vec3, motion: Motion) -> SystemKey {
    let place = Transform { translation: place, ..Transform::IDENTITY };
    physics.engine.add(&System { bodies: vec![body(motion)], joints: Vec::new() }, &place)
}

pub(super) fn body(motion: Motion) -> Body {
    let shape = match motion {
        Motion::Fixed => Shape::block(Vec3::new(5.0, 5.0, 0.5) * METER),
        _ => Shape::Sphere { center: Vec3::ZERO, radius: 0.5 * METER },
    };
    Body {
        shape: Arc::new(shape),
        materials: vec![Material::default()],
        pose: Pose::default(),
        motion,
        mass: Mass { kilograms: 10.0, ..Mass::default() },
        shape_mass: None,
        damping: Damping::default(),
        top_speed: TopSpeed::default(),
        filter: Filter { layer: 4, ..Filter::default() },
        is_trigger: false,
        reports_hits: false,
        starts_held: false,
    }
}

/// One frame of 1/60 second at the usual speed of time, which has a step sooner or later.
pub(super) fn go_on(physics: &mut CellPhysics, pace: &mut Pace) -> Steps {
    let steps = pace.begin_frame(FRAME, 1.0);
    physics.update(pace, &steps, &mut [], &mut Vec::new());
    steps
}

#[test]
fn time_that_is_left_over_comes_later() {
    let (mut physics, mut pace) = (outside(), Pace::default());
    // The first steps are 1/30 second long.
    assert_eq!(go_on(&mut physics, &mut pace).count, 0);
    assert_eq!(pace.left(), FRAME);
    let steps = go_on(&mut physics, &mut pace);
    assert_eq!(steps.count, 1);
    assert!(steps.seconds > 0.033 && steps.seconds < 1.0 / 30.0, "{steps:?}");
    assert!((pace.left() - (2.0 * FRAME - steps.seconds)).abs() < 1e-6);
}

#[test]
fn steps_follow_the_length_of_frames() {
    let (mut physics, mut pace) = (outside(), Pace::default());
    let mut go = |seconds: f32| {
        let steps = pace.begin_frame(seconds, 1.0);
        physics.update(&mut pace, &steps, &mut [], &mut Vec::new());
        steps
    };
    let seconds = (0..1000).map(|_| go(0.001).seconds).last().unwrap();
    assert!((seconds - 1.0 / 60.0).abs() < 1e-6, "short frames: {seconds}");
    // Each is 1.05 times as long as the one before.
    let (first, second) = (go(0.036).seconds, go(0.036).seconds);
    assert!((first / seconds - 1.05).abs() < 1e-5 && (second / first - 1.05).abs() < 1e-5);
    // No frame has more than six steps, however long it is, and what is missing is made up for.
    assert_eq!(go(1.0).count, 6);
    assert_eq!(go(0.0).count, 6);
}

#[test]
fn time_is_lost_while_physics_stands_still() {
    let (mut physics, mut pace) = (outside(), Pace::default());
    physics.is_on = false;
    for _ in 0..10 {
        assert_eq!(go_on(&mut physics, &mut pace).count, 0);
        assert_eq!(pace.left(), 0.0);
    }
}

#[test]
fn slow_time_has_short_steps() {
    let mut pace = Pace::default();
    pace.begin_frame(FRAME, 1.0);
    let steps = pace.begin_frame(0.25 * FRAME, 0.25);
    assert!((steps.seconds - 0.25 / 30.0).abs() < 1e-7);
    // And none if time stands still. The next frame is like the first one again.
    assert_eq!(pace.begin_frame(0.0, 0.0), Steps::default());
    assert_eq!(pace.begin_frame(FRAME, 2.0).seconds, 1.0 / 30.0);
}

#[test]
fn cloth_has_a_step_in_each_frame() {
    let mut pace = Pace::default();
    let steps = pace.begin_frame(0.01, 1.0);
    let cloth = pace.cloth(&steps, 0.01, 1.0).unwrap();
    assert_eq!((steps.count, cloth.steps.count, cloth.length), (0, 1, 1.0 / 30.0));
    let steps = pace.begin_frame(0.08, 1.0);
    let cloth = pace.cloth(&steps, 0.08, 1.0).unwrap();
    assert_eq!((cloth.steps.count, cloth.length), (2, 0.08));
    assert!((cloth.left[1] - (0.08 - 2.0 / 30.0)).abs() < 1e-6, "{cloth:?}");
    assert_eq!(pace.cloth(&Steps::default(), 0.1, 1.0), None);
}

/// Writes down what it hears.
#[derive(Default)]
struct Ear(Vec<(&'static str, f32)>);

impl Listener for Ear {
    fn before_all(&mut self, _: &mut Engine) {
        self.0.push(("before all", 0.0));
    }
    fn before_step(&mut self, _: &mut Engine, moment: Moment) {
        self.0.push(("before", moment.part));
    }
    fn between(&mut self, engine: &mut Engine, moment: Moment) {
        // Contacts are known here, and nothing has moved.
        assert_eq!(engine.contacts().found().len(), 1);
        self.0.push(("between", moment.part));
    }
    fn after_step(&mut self, _: &mut Engine, moment: Moment) {
        self.0.push(("after", moment.part));
    }
    fn after_all(&mut self, _: &mut Engine) {
        self.0.push(("after all", 0.0));
    }
}

#[test]
fn who_listens_hears_of_each_step() {
    let (mut physics, mut pace, mut ear) = (outside(), Pace::default(), Ear::default());
    ball(&mut physics, Vec3::ZERO);
    add(&mut physics, Vec3::NEG_Z * 1.01 * METER, Motion::Fixed);
    let steps = pace.begin_frame(0.08, 1.0);
    physics.update(&mut pace, &steps, &mut [&mut ear], &mut Vec::new());
    let what: Vec<_> = ear.0.iter().map(|(what, _)| *what).collect();
    assert_eq!(what, ["before all", "before", "between", "after", "before", "between", "after", "after all"]);
    // The first step ends after 1/30 second of 0.08, and the second one after 1/15.
    assert!((ear.0[1].1 - 0.416_67).abs() < 1e-4 && (ear.0[4].1 - 0.833_33).abs() < 1e-4, "{:?}", ear.0);
}

#[test]
fn bodies_tell_when_they_rest_and_wake() {
    let (mut physics, mut pace) = (outside(), Pace::default());
    let body = ball(&mut physics, Vec3::ZERO);
    add(&mut physics, Vec3::NEG_Z * METER, Motion::Fixed);
    let mut stirs: Vec<(BodyKey, Stir)> = Vec::new();
    for frame in 0..600 {
        if frame == 500 {
            physics.engine.change(body, Change::Wake);
        }
        go_on(&mut physics, &mut pace);
        stirs.extend(physics.stirs());
    }
    assert_eq!(stirs[..2], [(body, Stir::Rested), (body, Stir::Woke)]);
}

#[test]
fn commands_come_by_their_kind_and_then_by_their_order() {
    let mut physics = outside();
    let body = ball(&mut physics, Vec3::ZERO);
    let mut all = [Commands::default(), Commands::default()];
    let at = |x: f32| Pose { position: Vec3::X * x, ..Pose::default() };
    let velocity = |x: f32| Velocity { linear: Vec3::X * x, angular: Vec3::ZERO };
    // Where it is led to is worked out now, and not from where the other commands put it: 70 units in a second.
    all[0].lead(&physics.engine, body, at(70.0), 1.0);
    all[0].give(body, Command::Shift(Vec3::Y * 9.0, Waking::All));
    all[0].give(body, Command::Put(at(5.0), Waking::All));
    Commands::run(&mut all, &mut physics.engine);
    let state = physics.engine.body(body).unwrap();
    assert!(state.pose.position.abs_diff_eq(Vec3::Y * 9.0, 1e-3), "{state:?}");
    assert!(state.velocity.linear.abs_diff_eq(Vec3::X * 70.0, 1e-3), "{state:?}");
    // The second one has the last word, also with a kind that comes before those of the first one.
    all[1].give(body, Command::Put(at(1.0), Waking::All));
    all[0].give(body, Command::Shift(Vec3::Y, Waking::All));
    all[0].give(body, Command::Move(velocity(1.0)));
    all[0].give(body, Command::Move(velocity(2.0)));
    all[0].give(body, Command::Weigh(0.0));
    all[0].give(BodyKey::default(), Command::Weigh(1.0));
    Commands::run(&mut all, &mut physics.engine);
    let state = physics.engine.body(body).unwrap();
    assert!(state.pose.position.abs_diff_eq(Vec3::X, 1e-3), "{state:?}");
    assert!(state.velocity.linear.abs_diff_eq(Vec3::X * 2.0, 1e-3), "{state:?}");
    assert_eq!(state.motion, Motion::Keyframed);
    // Nothing is done twice.
    physics.engine.change(body, Change::Pose(at(3.0)));
    Commands::run(&mut all, &mut physics.engine);
    assert!(physics.engine.body(body).unwrap().pose.position.abs_diff_eq(Vec3::X * 3.0, 1e-3));
}

#[test]
fn the_middle_follows_whoever_goes_far() {
    let mut physics = outside();
    let near = ball(&mut physics, Vec3::ZERO);
    assert!(physics.follow(Vec3::new(63_000.0, -63_000.0, 0.0)).is_empty());
    assert_eq!(physics.engine.center(), Vec3::ZERO);
    // 90,000 units away, what is at the old middle is out of sight: that is 73,728 units.
    assert_eq!(physics.follow(Vec3::X * 90_000.0), [near]);
    assert!(physics.engine.center().abs_diff_eq(Vec3::X * 90_000.0, 5.0), "{}", physics.engine.center());
    // The world ends 262,144 units from its middle.
    physics.follow(Vec3::Y * -250_000.0);
    assert!(physics.engine.center().abs_diff_eq(Vec3::Y * -188_416.0, 5.0), "{}", physics.engine.center());
}

fn hold(physics: &mut CellPhysics, body: BodyKey) {
    let pull = Pull { elasticity: 0.2, damping: 0.5, kept: 0.75, strongest: 250.0 };
    physics.hold(Spring::new(&physics.engine, body, pull, Vec3::ZERO, Mat3::IDENTITY).unwrap());
}

#[test]
fn what_is_carried_stays_up_and_follows_the_eyes() {
    let (mut physics, mut pace) = (outside(), Pace::default());
    let body = ball(&mut physics, Vec3::ZERO);
    hold(&mut physics, body);
    assert!(physics.engine.is_gentle(body));
    let eyes = Mat3::from_rotation_z(1.0);
    for _ in 0..200 {
        physics.springs[0].target = Vec3::new(100.0, 0.0, 50.0);
        physics.springs[0].face(eyes, Mat3::IDENTITY);
        go_on(&mut physics, &mut pace);
    }
    let state = physics.engine.body(body).unwrap();
    // It hangs a little lower, by its weight.
    assert!(state.center.abs_diff_eq(Vec3::new(100.0, 0.0, 50.0), 6.0), "{state:?}");
    assert!(state.pose.rotation.angle_between(Quat::from_rotation_z(1.0)) < 0.01, "{state:?}");
    physics.drop_all();
    assert!(physics.springs.is_empty() && !physics.engine.is_gentle(body));
    (0..60).for_each(|_| _ = go_on(&mut physics, &mut pace));
    assert!(physics.engine.body(body).unwrap().center.z < -100.0, "it does not fall");
}

#[test]
fn what_is_held_still_rests_until_somebody_moves() {
    let (mut physics, mut pace) = (outside(), Pace::default());
    let body = ball(&mut physics, Vec3::ZERO);
    hold(&mut physics, body);
    (0..1000).for_each(|_| _ = go_on(&mut physics, &mut pace));
    assert!(!physics.engine.body(body).unwrap().is_awake);
    // Less than a third of a unit does not count.
    physics.springs[0].target.x += 0.1;
    (0..10).for_each(|_| _ = go_on(&mut physics, &mut pace));
    assert!(!physics.engine.body(body).unwrap().is_awake);
    physics.springs[0].target.x += 1.0;
    (0..10).for_each(|_| _ = go_on(&mut physics, &mut pace));
    assert!(physics.engine.body(body).unwrap().is_awake);
}

#[test]
fn nobody_carries_what_is_gone() {
    let (mut physics, mut pace) = (outside(), Pace::default());
    let system = add(&mut physics, Vec3::ZERO, Motion::Dynamic);
    let body = physics.engine.bodies(system)[0];
    hold(&mut physics, body);
    physics.throw_by_player(body);
    physics.engine.remove(system);
    go_on(&mut physics, &mut pace);
    go_on(&mut physics, &mut pace);
    assert!(physics.springs.is_empty());
    assert!(!physics.flight(body).is_by_player);
}

#[test]
fn a_thrown_body_is_as_before_once_it_rests() {
    let mut physics = outside();
    let body = ball(&mut physics, Vec3::ZERO);
    physics.throw_by_magic(body, 5.0);
    physics.throw_by_magic(body, 9.0);
    physics.spare(body, FormId(1));
    physics.spare(body, FormId(2));
    physics.weigh_for_now(body, 50.0);
    physics.weigh_for_now(body, 70.0);
    let flight = physics.flight(body);
    assert_eq!((flight.magic, flight.spares, flight.is_by_player), (Some(5.0), Some(FormId(1)), false));
    let mass = |physics: &CellPhysics| physics.engine.body(body).unwrap().kilograms;
    assert!((mass(&physics) - 50.0).abs() < 0.5);
    physics.calm(body);
    assert!((mass(&physics) - 10.0).abs() < 0.1);
    assert_eq!(physics.flight(body), Default::default());
}

#[test]
fn winds_blow_one_after_the_other_and_not_in_rooms() {
    let settings = PhysicsWindSettings::default();
    let mut winds = Winds::new(&settings);
    let gusts = Gusts { frequency: 2.0, weakest: 0.5, strongest: 1.0 };
    winds.follow(Some((Vec2::Y, gusts)), &settings);
    winds.go_on(1.0);
    let wind = winds.get(5).unwrap();
    assert_eq!((wind.direction, wind.speeds, wind.frequency), (Vec3::Y, [750.0, 1500.0], 2.0));
    assert!((wind.time - 1.4).abs() < 1e-6, "{wind:?}");
    winds.follow(None, &settings);
    winds.go_on(1.0);
    assert_eq!(winds.get(5), None);
    winds.follow(Some((Vec2::Y, gusts)), &settings);
    assert!((winds.get(5).unwrap().time - 1.4).abs() < 1e-6);
    let mut dice = Random::new(1);
    let chosen: std::collections::BTreeSet<_> = (0..200).map(|_| Winds::choose(&mut dice)).collect();
    assert_eq!(chosen.len(), Winds::COUNT);
}

/// A thing of two parts, which are 100 units apart and were made one by one.
fn pair(layer: u8) -> Bodies {
    let node = |name: &str, parent, system| Node {
        name: Name::new(name),
        block: 0,
        parent,
        place: Transform { translation: Vec3::X * 100.0, ..Transform::IDENTITY },
        tie: Some(Tie { system, body: 0, flags: TieFlags::FOLLOWS }),
    };
    let system = || {
        let mut body = body(Motion::Dynamic);
        body.filter.layer = layer;
        Arc::new(System { bodies: vec![body], joints: Vec::new() })
    };
    let nodes = vec![node("Lid", None, 0), node("Pot", Some(0), 1)];
    Bodies::new(&Blueprint { nodes, systems: vec![system(), system()] }, 1.0)
}

#[test]
fn a_thing_comes_wakes_and_goes_as_a_whole() {
    let mut physics = outside();
    let mut things = [pair(4), pair(4), pair(Layers::TREES), pair(Layers::TREES)];
    things.iter_mut().for_each(|thing| physics.enter(thing, Start::Resting, Leader::Place));
    let groups = |physics: &CellPhysics, thing: &Bodies| {
        let bodies = thing.bodies_below(&physics.engine, 0);
        assert_eq!(bodies.len(), 2);
        [0, 1].map(|at| physics.engine.world().filter(bodies[at]).unwrap().group)
    };
    let [[a, b], [c, d], tree, other_tree] = [0, 1, 2, 3].map(|at| groups(&physics, &things[at]));
    // Each thing has one of its own, and all trees share one.
    assert!(a == b && c == d && a != c && a != 0, "{a} {b} {c} {d}");
    assert_eq!((tree, tree), (other_tree, [tree[0]; 2]));

    let [thing, ..] = &mut things;
    assert!(!physics.is_awake(thing, 0));
    physics.stir(thing, 1, Stir::Woke);
    assert!(physics.is_awake(thing, 0) && physics.is_awake(thing, 1));
    physics.set_group(thing, 1, 77);
    physics.set_solid(thing, 0, false);
    let filters = [0, 1].map(|part| thing.filter(&physics.engine, part).unwrap());
    assert!(filters.iter().all(|filter| filter.is_off) && [filters[0].group, filters[1].group] == [a, 77]);
    physics.set_solid(thing, 0, true);
    assert!(!thing.filter(&physics.engine, 0).unwrap().is_off);

    let body = thing.body(&physics.engine, 1).unwrap();
    hold(&mut physics, body);
    physics.throw_by_player(body);
    physics.leave(thing);
    assert!(physics.springs.is_empty() && physics.engine.body(body).is_none());
}

const CUP: Thing = Thing {
    kind: Kind::Other,
    is_in_settlement: false,
    is_animated: false,
    is_attached: false,
    branch: Some(Branch::Still),
    fades: true,
    is_always_updated: false,
    is_blurred: false,
    has_many_bodies: false,
};

#[test]
fn a_cup_that_is_kicked_goes_to_what_moves_and_back() {
    let physics = ReferenceChanges::MOVED_BY_PHYSICS;
    let woke =
        [Task::Save(physics), Task::LeaveRooms, Task::MoveTo(Branch::Moving), Task::UpdateAlways(true), Task::LeaveBox];
    assert_eq!(rest::wake(&CUP), woke);
    let moving = Thing { branch: Some(Branch::Moving), ..CUP };
    let rested =
        [Task::Calm, Task::NoteMoving(false), Task::MoveTo(Branch::Still), Task::Settle, Task::UpdateAlways(false)];
    assert_eq!(rest::rest(Some(&moving), false, 4), rested);
    // Large debris stays where it lies then, also without a thing.
    assert_eq!(rest::rest(None, true, 20), [Task::Calm, Task::Hold]);
}

#[test]
fn somebody_dead_rests_when_all_their_limbs_do() {
    let dead = Thing {
        kind: Kind::Somebody { is_limp: true, was_always_dead: true },
        branch: Some(Branch::Actors),
        fades: false,
        ..CUP
    };
    assert_eq!(rest::rest(Some(&dead), false, 32), [Task::Calm, Task::NoteMoving(false)]);
    assert!(rest::rest(Some(&dead), true, 32).contains(&Task::LetCorpseMove(false)));
    assert!(rest::wake(&dead).contains(&Task::LetCorpseMove(true)));
    let alive = Thing { kind: Kind::Somebody { is_limp: false, was_always_dead: false }, ..dead };
    assert_eq!(rest::wake(&alive), [Task::LeaveBox]);
    assert!(rest::wake(&Thing { kind: Kind::Scenery, ..CUP }).is_empty());
}
