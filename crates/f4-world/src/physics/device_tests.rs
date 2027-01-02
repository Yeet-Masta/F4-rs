use std::{sync::Arc, time::Duration};

use f4_core::{maths::Transform, name::Name};
use f4_physics::{
    Body, BodyKey, Bounds, Change, Event, Filter, Layers, METER, Material, Motion, Physics, System, Velocity,
    engine::Start,
};
use glam::Vec3;
use slotmap::SlotMap;

use super::{
    Belt, CellPhysics, Motor, Pace,
    edge::{Edge, Guide, Lost},
    impacts::{Aftermath, ImpactSounds},
    tests::{FRAME, add, ball, body, go_on, outside},
    visits::{Notice, VisitSettings, VisitorKind, Visitors, Visits},
};
use crate::{
    ReferenceKey,
    body::{Blueprint, Bodies, Leader, Node, Tie, TieFlags},
};

/// The layer of triggers here.
const TRIGGER: u8 = 12;

/// A thing with a body that turns or runs, below an object with another name.
fn device(physics: &mut CellPhysics, name: &str, motion: Motion) -> (Bodies, BodyKey) {
    let node = |name: &str, block, parent, place| Node { name: Name::new(name), block, parent, place, tie: None };
    let velocity = Transform { translation: Vec3::X * 2.0 * METER, ..Transform::IDENTITY };
    let tie = Tie { system: 0, body: 0, flags: TieFlags::empty() };
    let blueprint = Blueprint {
        nodes: vec![
            node("Root", 0, None, Transform::IDENTITY),
            Node { tie: Some(tie), ..node(name, 1, Some(0), Transform::IDENTITY) },
            node("ConveyorBeltVelocityNode", 2, Some(0), velocity),
        ],
        systems: vec![Arc::new(System { bodies: vec![rough(motion)], joints: Vec::new() })],
    };
    let mut thing = Bodies::new(&blueprint, 1.0);
    physics.enter(&mut thing, Start::Awake, Leader::Place);
    let body = thing.body(&physics.engine, 1).unwrap();
    (thing, body)
}

/// Something that holds on to what slides over it.
fn rough(motion: Motion) -> Body {
    Body { materials: vec![Material { friction: 0.8, ..Material::default() }], ..body(motion) }
}

fn velocity(physics: &CellPhysics, body: BodyKey) -> Velocity {
    physics.engine.body(body).unwrap().velocity
}

#[test]
fn a_belt_carries_what_lies_on_it() {
    let (mut physics, mut pace) = (outside(), Pace::default());
    let (thing, _) = device(&mut physics, "ConveyorBeltsNode", Motion::Fixed);
    // The ball begins to roll, and is as fast as the belt at last where it touches it.
    let place = Transform { translation: Vec3::Z * METER, ..Transform::IDENTITY };
    let ball = physics.engine.add(&System { bodies: vec![rough(Motion::Dynamic)], joints: Vec::new() }, &place);
    let ball = physics.engine.bodies(ball)[0];
    let mut belt = Belt::of_mesh(&thing).unwrap();
    assert_eq!(belt.velocity, Vec3::X * 2.0);
    belt.is_reversed = true;
    physics.run_belt(&thing, &belt);
    (0..30).for_each(|_| _ = go_on(&mut physics, &mut pace));
    assert!(velocity(&physics, ball).linear.x < -0.1 * METER, "{:?}", velocity(&physics, ball));
    belt.is_on = false;
    physics.run_belt(&thing, &belt);
    let speed = velocity(&physics, ball).linear.x;
    (0..30).for_each(|_| _ = go_on(&mut physics, &mut pace));
    assert!(velocity(&physics, ball).linear.x >= speed - 1.0, "it goes on without the belt");
}

#[test]
fn a_motor_turns_no_faster_than_it_should() {
    let (mut physics, mut pace) = (outside(), Pace::default());
    physics.engine.set_gravity(Vec3::ZERO);
    let (thing, body) = device(&mut physics, "Fan", Motion::Dynamic);
    // Around an axis with a number below 0, nothing turns, and a strength below 0 turns the other way.
    let speed = Vec3::new(0.0, -2.0, 3.0);
    let motor = Motor { target: Name::new("fan"), speed, strength: -4.0, is_on: true };
    physics.run_motor(&thing, &motor);
    (0..300).for_each(|_| _ = go_on(&mut physics, &mut pace));
    let spin = velocity(&physics, body).angular;
    assert!(spin.truncate().length() < 0.01 && spin.z < -2.9 && spin.z > -3.5, "{spin}");
    physics.stop_motor(&thing, &motor);
    physics.engine.change(body, Change::Velocity(Velocity::default()));
    (0..10).for_each(|_| _ = go_on(&mut physics, &mut pace));
    assert!(velocity(&physics, body).angular.length() < 0.01);
}

/// Knows the thing of each body, of which the last one is somebody.
struct Known {
    bodies: Vec<(BodyKey, ReferenceKey)>,
    somebody: ReferenceKey,
    is_dead: bool,
}

impl Visitors for Known {
    fn thing_of(&self, body: BodyKey) -> Option<ReferenceKey> {
        self.bodies.iter().find(|(known, _)| *known == body).map(|(_, thing)| *thing)
    }
    fn bodies_of(&self, thing: ReferenceKey) -> Vec<BodyKey> {
        // The first body of somebody is what they stand with.
        let first = usize::from(thing == self.somebody);
        self.bodies.iter().filter(|(_, other)| *other == thing).skip(first).map(|(body, _)| *body).collect()
    }
    fn kind_of(&self, thing: ReferenceKey) -> VisitorKind {
        let Self { somebody, is_dead, .. } = *self;
        let somebody =
            (thing == somebody).then_some(VisitorKind::Somebody { is_dead, is_unconscious: false, is_limp: is_dead });
        somebody.unwrap_or(VisitorKind::Thing)
    }
    fn can_interact(&self, _: ReferenceKey, _: ReferenceKey) -> bool {
        true
    }
}

#[test]
fn who_falls_dead_in_an_area_stays_in_it() {
    let layers = Layers { collides: [u64::MAX; 64], triggers: 1 << TRIGGER };
    let mut physics = CellPhysics::of_room(layers, Vec3::ZERO);
    let filter = Filter { layer: TRIGGER, ..Filter::default() };
    let area = System { bodies: vec![Body { is_trigger: true, filter, ..body(Motion::Fixed) }], ..System::default() };
    let area = physics.engine.add(&area, &Transform::IDENTITY);
    let area = physics.engine.bodies(area)[0];
    let [stood, limb] = [(); 2].map(|()| ball(&mut physics, Vec3::ZERO));
    for (body, layer) in [(stood, Layers::CHARACTER), (limb, Layers::BIPED)] {
        physics.engine.change(body, Change::Filter(Filter { layer, ..Filter::default() }));
    }
    let mut keys = SlotMap::<ReferenceKey, ()>::with_key();
    let [place, somebody] = [(); 2].map(|()| keys.insert(()));
    let mut known =
        Known { bodies: vec![(area, place), (stood, somebody), (limb, somebody)], somebody, is_dead: false };
    let (mut visits, settings) = (Visits::default(), VisitSettings::default());
    let mut hear = |event: Event, known: &Known, milliseconds: u64| {
        let (mut notices, now) = (Vec::new(), Duration::from_millis(milliseconds));
        visits.hear(&event, &physics.engine, known, &settings, now, &mut notices);
        (notices, visits.count(place))
    };
    let enters = |body| Event::Entered { trigger: area, body };
    let leaves = |body| Event::Left { trigger: area, body };
    // The limbs of the living do not count.
    assert_eq!(hear(enters(limb), &known, 0), (vec![], 0));
    assert_eq!(hear(enters(stood), &known, 0), (vec![Notice::Entered { area: place, who: somebody }], 1));
    assert_eq!(hear(enters(stood), &known, 500), (vec![], 1));
    assert_eq!(hear(enters(stood), &known, 501), (vec![Notice::Stays { area: place, who: somebody }], 1));
    known.is_dead = true;
    assert_eq!(hear(leaves(stood), &known, 600), (vec![], 1));
    assert_eq!(hear(leaves(limb), &known, 700), (vec![Notice::Left { area: place, who: somebody }], 0));
}

/// Nobody knows anything about what falls.
impl Guide for () {
    fn thing_of(&self, _: BodyKey) -> Option<Lost> {
        None
    }
    fn nearest_way(&self, _: ReferenceKey, _: Vec3) -> Option<Vec3> {
        None
    }
    fn home(&self, _: ReferenceKey) -> Option<Vec3> {
        None
    }
    fn height_of_way(&self, _: ReferenceKey, _: Vec3) -> Option<f32> {
        None
    }
    fn arrival(&self, _: Option<ReferenceKey>, _: Vec3) -> Option<Vec3> {
        Some(Vec3::Z * 3.0 * METER)
    }
    fn put(&mut self, _: ReferenceKey, _: Vec3) {}
    fn free_limbs(&mut self, _: ReferenceKey) {}
}

#[test]
fn what_falls_out_of_a_room_comes_back() {
    let layers = Layers { collides: [u64::MAX; 64], triggers: 0 };
    let (mut physics, mut pace) = (CellPhysics::of_room(layers, Vec3::ZERO), Pace::default());
    add(&mut physics, Vec3::ZERO, Motion::Fixed);
    let size = physics.size_of_room().unwrap();
    // The edge is made of whole cells of the space.
    assert!(size.min.abs_diff_eq(Vec3::new(-5.0, -5.0, -0.5) * METER, 10.0), "{size:?}");
    let mut edge = Edge::default();
    edge.build(&mut physics, size, &mut ());
    let ball = ball(&mut physics, Vec3::new(5.8, 0.0, 0.0) * METER);
    let mut lowest = f32::MAX;
    for _ in 0..200 {
        let steps = pace.begin_frame(FRAME, 1.0);
        let mut events = Vec::new();
        physics.update(&mut pace, &steps, &mut [], &mut events);
        events.iter().for_each(|event| edge.hear(event, &physics.engine));
        edge.update(&mut physics.engine, &mut ());
        lowest = lowest.min(physics.engine.body(ball).unwrap().center.z);
    }
    let center = physics.engine.body(ball).unwrap().center;
    assert!(lowest > -3.0 * METER && center.truncate().length() < 1.0 && center.z > 0.5 * METER, "{center}, {lowest}");
    edge.clear(&mut physics.engine);
    assert!(edge.inside().is_none() && physics.engine.triggers().is_empty());
}

#[test]
fn lands_have_room_above_and_below() {
    let mut physics = outside();
    let ground = add(&mut physics, Vec3::ZERO, Motion::Fixed);
    let ground = physics.engine.bodies(ground).to_vec();
    let size = |highest| physics.size_of_lands(&[super::edge::Land { ground: ground.clone(), highest }]).unwrap();
    let Bounds { min, max } = size(None);
    assert!(min.abs_diff_eq(Vec3::new(-5.0, -5.0, -30.5) * METER, 0.1), "{min}");
    assert!(max.abs_diff_eq(Vec3::new(5.0, 5.0, 200.5) * METER, 0.1), "{max}");
    assert!((size(Some(1000.0)).max.z - (1000.0 + 200.0 * METER)).abs() < 0.1);
    assert_eq!(physics.size_of_lands(&[]), None);
}

#[test]
fn only_what_reports_it_is_heard() {
    let fall = |reports_hits| {
        let (mut physics, mut pace) = (outside(), Pace::default());
        add(&mut physics, Vec3::ZERO, Motion::Fixed);
        let body = Body { reports_hits, ..body(Motion::Dynamic) };
        let place = Transform { translation: Vec3::Z * 3.0 * METER, ..Transform::IDENTITY };
        physics.engine.add(&System { bodies: vec![body], ..System::default() }, &place);
        let mut events = Vec::new();
        for _ in 0..60 {
            let steps = pace.begin_frame(FRAME, 1.0);
            physics.update(&mut pace, &steps, &mut [], &mut events);
        }
        let hits =
            events.into_iter().filter_map(|event| if let Event::Hit(impact) = event { Some(impact) } else { None });
        hits.map(|impact| (impact, ImpactSounds::default().aftermath(&physics.engine, &impact))).collect::<Vec<_>>()
    };
    assert!(fall(false).is_empty());
    let hits = fall(true);
    // It falls for 2 meters, and so has 6.3 meters a second.
    let (impact, Aftermath::Sound(bump)) = hits[0] else { panic!("{hits:?}") };
    assert!((bump.speed / METER - 6.3).abs() < 0.3, "{bump:?}");
    assert!((impact.point.z / METER - 0.5).abs() < 0.1 && impact.normal.z.abs() > 0.99, "{impact:?}");
}
