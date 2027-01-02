//! Debris in a room of our own: what one sees, and what it costs.

use std::{cell::Cell, sync::Arc};

use f4_core::{maths::Transform, random::Random};
use f4_physics::{Bounds, Filter, Layers, Shape, debris::Form};
use glam::Vec3;
use slotmap::SlotMap;

use super::{Debris, Hit, Kind, List, Model, Moment, Near, Pace, Preferences, Shapes, Surroundings, solids};

const LIST: &str = "DT_STONE, stone.nif, 2, 1, 100, 30, 1, 10\nDT_WOOD, none.nif, 1, 1";

/// A floor, and how often somebody asked for it.
struct Floor {
    shape: Arc<Shape>,
    key: f4_physics::BodyKey,
    asked: Cell<u32>,
}

impl Floor {
    fn new() -> Self {
        let shape = Arc::new(Shape::block(Vec3::new(900.0, 900.0, 10.0)));
        Self { shape, key: SlotMap::<f4_physics::BodyKey, ()>::with_key().insert(()), asked: Cell::new(0) }
    }
}

impl Surroundings for Floor {
    fn each_body(&self, _: Bounds, each: &mut dyn FnMut(Near<'_>)) {
        self.asked.set(self.asked.get() + 1);
        let place = Transform { translation: Vec3::Z * -10.0, ..Transform::IDENTITY };
        each(Near {
            key: self.key,
            shape: &self.shape,
            place,
            last_place: place,
            filter: Filter { layer: 1, ..Filter::default() },
            is_trigger: false,
            is_shown: true,
        });
    }
}

/// A small block.
fn load(path: &str) -> Option<Model> {
    let Shape::Convex { points, .. } = Shape::block(Vec3::new(2.0, 1.5, 1.0)) else { return None };
    let sides = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]];
    let triangles = sides.iter().flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]]).collect();
    (path == "stone.nif").then_some(Model { points, triangles })
}

fn debris(preferences: Preferences) -> Debris {
    Debris::new(preferences, List::read(LIST), load)
}

fn hit(kind: Kind, count: u32) -> Hit {
    Hit { kind, count, mark: 0.0, place: Vec3::new(0.0, 0.0, 30.0), direction: Vec3::X }
}

fn run(debris: &mut Debris, floor: &Floor, frames: u32, seconds: f32) {
    let mut random = Random::new(5);
    for _ in 0..frames {
        debris.frame(Moment {
            seconds,
            time_scale: 1.0,
            player: Vec3::ZERO,
            surroundings: floor,
            look: &|_, _| None,
            random: &mut random,
        });
    }
}

const ON: fn() -> Preferences = || Preferences { is_on: true, ..Preferences::default() };

#[test]
fn nothing_happens_while_it_is_off() {
    let floor = Floor::new();
    let list = List::read(LIST);
    let mut debris = Debris::new(Preferences::default(), list, |_| panic!("no model is needed"));
    debris.hit(hit(Kind::Stone, 9));
    run(&mut debris, &floor, 10, 1.0 / 60.0);
    assert!(debris.instances().is_empty() && debris.causes.hits.is_empty());
    assert_eq!(floor.asked.get(), 0);
}

#[test]
fn pieces_fall_lie_there_and_go() {
    let floor = Floor::new();
    let mut debris = debris(ON());
    debris.hit(hit(Kind::Stone, 9));
    // Its model is missing, however often one asks.
    debris.hit(hit(Kind::Wood, u32::MAX));
    run(&mut debris, &floor, 1, 1.0 / 60.0);
    let instances = debris.instances();
    let [all] = &instances[..] else { panic!("one model") };
    assert_eq!((all.model, all.places.len()), ("stone.nif", 9));
    assert!(all.places.iter().all(|place| place.scale == 2.0 && place.translation.x > 10.0));

    run(&mut debris, &floor, 300, 1.0 / 60.0);
    let lying = debris.instances();
    assert!(lying[0].places.iter().all(|place| (1.0..5.0).contains(&place.translation.z)), "{lying:?}");
    assert_eq!(debris.solver.moving_balls(), 0);
    let lying = lying[0].places.clone();
    run(&mut debris, &floor, 60, 1.0 / 60.0);
    assert_eq!(debris.instances()[0].places, lying);
    run(&mut debris, &floor, 300, 1.0 / 60.0);
    assert!(debris.instances().is_empty() && debris.states().next().is_none());
}

#[test]
fn hidden_debris_is_there() {
    let mut debris = debris(Preferences { is_shown: false, ..ON() });
    debris.hit(hit(Kind::Stone, 3));
    run(&mut debris, &Floor::new(), 1, 1.0 / 60.0);
    assert!(debris.instances().is_empty());
    assert_eq!(debris.states().count(), 3);
    debris.clear();
    assert_eq!(debris.states().count(), 0);
}

#[test]
fn short_frames_look_as_smooth_as_long_ones() {
    let floor = Floor::new();
    let mut debris = debris(ON());
    debris.hit(hit(Kind::Stone, 1));
    run(&mut debris, &floor, 8, 1.0 / 400.0);
    let mut places = Vec::new();
    for _ in 0..40 {
        run(&mut debris, &floor, 1, 1.0 / 400.0);
        places.push(debris.instances()[0].places[0].translation);
    }
    // It goes on in each frame, and nowhere much farther than in others.
    let ways: Vec<_> = places.windows(2).map(|pair| pair[0].distance(pair[1])).collect();
    let usual = ways.iter().sum::<f32>() / ways.len() as f32;
    assert!(usual > 0.1 && ways.iter().all(|&way| way > 0.2 * usual && way < 3.0 * usual), "{ways:?}");
}

#[test]
fn a_slow_processor_gets_less_to_do() {
    let floor = Floor::new();
    let mut debris = debris(ON());
    for _ in 0..60 {
        debris.hit(hit(Kind::Stone, 100));
        run(&mut debris, &floor, 1, 1.0 / 60.0);
        // Each ball takes ten times as long as it may.
        debris.took(debris.solver.moving_balls() as f32 * 1e-5);
        assert!(debris.solver.moving_balls() <= Pace::default().most());
    }
    assert!(debris.solver.moving_balls() <= 400, "{}", debris.solver.moving_balls());
    debris.limit_time(1.0);
    debris.hit(hit(Kind::Stone, 100));
    run(&mut debris, &floor, 1, 1.0 / 60.0);
    assert!(debris.solver.moving_balls() > 400);
    // Numbers that make no sense do not stop everything.
    for wrong in [f32::NAN, f32::INFINITY, -1.0, 0.0] {
        debris.took(wrong);
        assert!(debris.pace.most() >= Pace::LEAST);
    }
}

#[test]
fn shapes_are_kept_while_they_are_near() {
    let floor = Floor::new();
    let mut shapes = Shapes::default();
    let all = [Bounds { min: Vec3::splat(-1.0), max: Vec3::splat(1.0) }; 2];
    // The body is in both boxes, and there once.
    assert_eq!(shapes.obstacles(&floor, &all).len(), 1);
    let uses = || Arc::strong_count(&floor.shape);
    assert_eq!(uses(), 2);
    for _ in 0..600 {
        assert!(shapes.obstacles(&floor, &[]).is_empty());
    }
    assert_eq!(uses(), 2);
    shapes.obstacles(&floor, &[]);
    assert_eq!(uses(), 1);
}

#[test]
fn bodies_say_what_debris_touches_and_where_it_was() {
    /// A body that stands for others.
    struct Only<'a>(Near<'a>);
    impl Surroundings for Only<'_> {
        fn each_body(&self, _: Bounds, each: &mut dyn FnMut(Near<'_>)) {
            each(self.0);
        }
    }

    let floor = Floor::new();
    let mut wall = None;
    let all = Bounds { min: Vec3::splat(-9.0), max: Vec3::splat(9.0) };
    floor.each_body(all, &mut |near| wall = Some((near.place, near.filter)));
    let (place, filter) = wall.unwrap();
    let last_place = Transform { translation: place.translation - Vec3::X * 7.0, ..place };
    let near =
        Near { key: floor.key, shape: &floor.shape, place, last_place, filter, is_trigger: false, is_shown: true };
    let obstacles = Shapes::default().obstacles(&Only(near), &[all]);
    let [obstacle] = &obstacles[..] else { panic!("one body") };
    assert_eq!((obstacle.pose.position, obstacle.last_pose.position), (place.translation, last_place.translation));

    let on = |layer, is_shown, is_trigger| {
        Near { filter: Filter { layer, ..filter }, is_shown, is_trigger, ..near }.is_solid()
    };
    assert!(on(Layers::BIPED, true, false) && !on(1, true, true) && !on(1, false, false));
    // Questions do not find the limbs of the living, but debris lies on them.
    assert!(on(Layers::BIPED, false, false) && on(Layers::BIPED_ALONE, false, false));
}

#[test]
fn flat_shapes_have_two_sides_and_round_edges_if_they_are_thick() {
    let corners = [[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0], [20.0, 10.0]];
    let points: Vec<_> = corners.iter().map(|&[x, y]| Vec3::new(x, 5.0, y)).collect();
    let sheet =
        |radius| solids(&Shape::Convex { points: points.clone(), sides: Vec::new(), corners: Vec::new(), radius }, 1.0);
    for (radius, count) in [(1.0, 1), (4.0, 5)] {
        let solids = sheet(radius);
        assert_eq!(solids.len(), count);
        let Form::Surface { surface, .. } = &solids[0].form else { panic!("a surface") };
        let triangles: Vec<_> = surface.triangles().collect();
        assert_eq!(triangles.len(), 4);
        for [a, b, c] in triangles {
            // All look away from the middle.
            let normal = (b - a).cross(c - a).normalize();
            assert!((normal.y * (a.y - 5.0) - radius).abs() < 1e-4, "{normal} at {a}");
        }
        for edge in &solids[1..] {
            let Form::Capsule { half_length, radius: own } = edge.form else { panic!("an edge") };
            assert!(own == radius && (half_length == 20.0 || half_length == 15.0), "{half_length}");
        }
    }
    let line = Shape::Convex {
        points: vec![Vec3::ZERO, Vec3::X, Vec3::X * 2.0],
        sides: Vec::new(),
        corners: Vec::new(),
        radius: 1.0,
    };
    assert!(solids(&line, 1.0).is_empty());
}
