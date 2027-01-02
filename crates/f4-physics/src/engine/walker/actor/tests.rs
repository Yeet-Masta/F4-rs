//! Whole walks that one can work out by hand. Lengths are in meters, unless a name says otherwise.

use std::sync::Arc;

use f4_core::maths::Transform;
use glam::{Quat, Vec3};

use crate::{
    Body, BodyKey, Change, CharacterKey, Engine, Event, Filter, Layers, METER, Physics, Pose, Shape, System,
    body::{Damping, Mass, Motion, TopSpeed},
    character::{Character, Extent, Form, Kind, Leaning, Nudge, Skills, Stance, Steering, Temper, Water},
    engine::{
        Space,
        walker::{course::Fall, room::Hindrances},
    },
    query::{Ray, Sought},
    shape::{Material, Mesh, Triangle},
};

const SECONDS: f32 = 1.0 / 60.0;
const KINDS: [Kind; 2] = [Kind::Shape, Kind::Body];

fn world() -> Engine {
    Engine::new(Layers { collides: [u64::MAX; 64], triggers: 0 }, Space::EXTERIOR)
}

fn add(engine: &mut Engine, shape: Shape, place: Vec3, rotation: Quat, kilograms: f32) -> BodyKey {
    let body = Body {
        shape: Arc::new(shape),
        materials: vec![Material::default()],
        pose: Pose { position: place * METER, rotation },
        motion: if kilograms > 0.0 { Motion::Dynamic } else { Motion::Fixed },
        mass: Mass { kilograms, ..Mass::default() },
        shape_mass: None,
        damping: Damping::default(),
        top_speed: TopSpeed::default(),
        filter: Filter { layer: 1, ..Filter::default() },
        is_trigger: false,
        reports_hits: false,
        starts_held: false,
    };
    let system = engine.add(&System { bodies: vec![body], joints: Vec::new() }, &Transform::IDENTITY);
    engine.bodies(system)[0]
}

fn block(engine: &mut Engine, half_size: Vec3, place: Vec3) {
    add(engine, Shape::block(half_size * METER), place, Quat::IDENTITY, 0.0);
}

/// A floor of two triangles, at a height of 0.
fn floor(engine: &mut Engine) {
    floor_at(engine, 0.0);
}

fn floor_at(engine: &mut Engine, height: f32) {
    const SIZE: f32 = 30.0 * METER;
    let points = [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]].map(|[x, y]| Vec3::new(x, y, 0.0) * SIZE);
    let triangles = [[0, 1, 2], [1, 3, 2]].map(|corners| Triangle { corners, material: 0 });
    let mesh = Mesh { points: points.to_vec(), triangles: triangles.to_vec(), ..Mesh::default() };
    add(engine, Shape::Mesh(mesh), Vec3::Z * height, Quat::IDENTITY, 0.0);
}

fn person(kind: Kind) -> Character {
    Character {
        figure: Form { kind, ..Form::default() }.figure(&Extent::PERSON),
        kind,
        temper: Temper::default(),
        skills: Skills::default(),
        leaning: Leaning::default(),
        is_rooted: false,
        filter: Filter { layer: Layers::CHARACTER, ..Filter::default() },
    }
}

/// Somebody who is longer than tall, but not high above the ground.
fn animal(kind: Kind) -> Character {
    let extent = Extent { center: Vec3::ZERO, half_size: Vec3::new(20.0, 60.0, 20.0), scale: 1.0 };
    Character {
        figure: Form { kind, ..Form::default() }.figure(&extent),
        leaning: Leaning { pitches: true, rolls: true },
        ..person(kind)
    }
}

fn put(engine: &mut Engine, character: &Character, feet: Vec3) -> CharacterKey {
    engine.add_character(character, Pose { position: feet * METER, rotation: Quat::IDENTITY })
}

fn walk(engine: &mut Engine, who: CharacterKey, steering: &Steering, steps: u32) -> Vec<Event> {
    let mut events = Vec::new();
    engine.steer(who, steering);
    for _ in 0..steps {
        engine.step(SECONDS, &mut events);
    }
    events
}

fn feet(engine: &Engine, who: CharacterKey) -> Vec3 {
    engine.character(who).unwrap().pose.position / METER
}

fn north(speed: f32) -> Steering {
    Steering { velocity: Vec3::Y * speed * METER, lean: 0.1, ..Steering::default() }
}

#[test]
fn nobody_falls_through_a_mesh_from_any_height() {
    for kind in KINDS {
        for height in 1..40 {
            let mut engine = world();
            if height % 2 == 0 {
                waves(&mut engine, false);
            } else {
                floor(&mut engine);
            }
            let start = height as f32 * 0.37;
            let who = put(&mut engine, &person(kind), Vec3::new(1.0, 2.0, start));
            let events = walk(&mut engine, who, &Steering::default(), 240);
            let (state, height) = (engine.character(who).unwrap(), feet(&engine, who).z);
            assert!(height.abs() < 0.12 && state.stance == Stance::Ground, "{kind:?} is at {height}");
            assert!(state.support.is_some(), "{kind:?} stands on nothing");
            // Whoever sees the ground below them comes down without falling.
            let falls = events.iter().any(|event| matches!(event, Event::Changed { to: Stance::Air, .. }));
            assert_eq!(falls, start > 1.0, "{kind:?} from {start}");
        }
    }
}

#[test]
fn people_go_as_fast_as_they_want() {
    for kind in KINDS {
        let mut engine = world();
        floor(&mut engine);
        let who = put(&mut engine, &person(kind), Vec3::Z * 0.01);
        walk(&mut engine, who, &Steering::default(), 30);
        let start = feet(&engine, who);
        walk(&mut engine, who, &north(3.0), 60);
        let way = feet(&engine, who) - start;
        assert!(way.with_z(0.0).abs_diff_eq(Vec3::Y * 3.0, 0.02), "{kind:?} went {way}");
        // Whoever looks elsewhere goes the same way.
        walk(&mut engine, who, &Steering { heading: 1.2, ..north(3.0) }, 60);
        let way = feet(&engine, who) - start;
        assert!(way.with_z(0.0).abs_diff_eq(Vec3::Y * 6.0, 0.04), "{kind:?} went {way}");
        let looks = engine.character(who).unwrap().pose.rotation * Vec3::Y;
        assert!(looks.abs_diff_eq(Vec3::new(1.2_f32.sin(), 1.2_f32.cos(), 0.0), 1e-5));
    }
}

#[test]
fn a_jump_goes_as_high_as_it_should() {
    const HEIGHT: f32 = 1.5;
    for kind in KINDS {
        let mut engine = world();
        floor(&mut engine);
        let who = put(&mut engine, &person(kind), Vec3::Z * 0.01);
        walk(&mut engine, who, &Steering::default(), 60);
        let start = feet(&engine, who).z;
        assert!(engine.character(who).unwrap().can_jump);
        engine.steer(who, &Steering { jump: Some(HEIGHT * METER), ..Steering::default() });
        let (mut top, mut events) = (f32::MIN, Vec::new());
        for _ in 0..120 {
            engine.step(SECONDS, &mut events);
            top = top.max(feet(&engine, who).z);
        }
        // Each step begins with the velocity that it ends with, so that a little is missing.
        assert!(
            (start + HEIGHT - 0.12..start + HEIGHT + 0.01).contains(&top),
            "{kind:?} came up to {top} from {start}"
        );
        let changes: Vec<_> = events
            .iter()
            .filter_map(|event| if let Event::Changed { from, to, .. } = event { Some([*from, *to]) } else { None })
            .collect();
        assert_eq!(changes[..2], [[Stance::Ground, Stance::Jump], [Stance::Jump, Stance::Air]]);
        assert_eq!(changes.last(), Some(&[Stance::Air, Stance::Ground]));
    }
}

#[test]
fn who_goes_over_an_edge_falls_and_knows_how_far() {
    for kind in KINDS {
        let mut engine = world();
        block(&mut engine, Vec3::new(2.0, 2.0, 0.5), Vec3::Z * 9.5);
        floor(&mut engine);
        let who = put(&mut engine, &person(kind), Vec3::Z * 10.01);
        walk(&mut engine, who, &north(3.0), 70);
        let state = engine.character(who).unwrap();
        assert_eq!((state.stance, state.support), (Stance::Air, None), "{kind:?}");
        let fallen = 10.0 - feet(&engine, who).z;
        assert!((state.fall / METER - fallen).abs() < 0.15 && fallen > 0.3, "{kind:?} fell {fallen}");
    }
}

#[test]
fn people_go_up_low_steps_only() {
    for kind in KINDS {
        for (height, can) in [(0.25, true), (1.2, false)] {
            let mut engine = world();
            floor(&mut engine);
            block(&mut engine, Vec3::new(5.0, 5.0, height * 0.5), Vec3::new(0.0, 7.0, height * 0.5));
            let who = put(&mut engine, &person(kind), Vec3::Z * 0.01);
            walk(&mut engine, who, &north(2.0), 180);
            let feet = feet(&engine, who);
            assert_eq!(feet.z > height - 0.1 && feet.y > 2.5, can, "{kind:?} is at {feet}, with a step of {height}");
        }
    }
}

#[test]
fn nobody_goes_up_what_is_too_steep() {
    for kind in KINDS {
        for (degrees, can) in [(30.0_f32, true), (75.0, false)] {
            let mut engine = world();
            floor(&mut engine);
            let rotation = Quat::from_rotation_x(degrees.to_radians());
            let place = Vec3::Y * 1.0 + rotation * Vec3::new(0.0, 5.0, -0.5);
            add(&mut engine, Shape::block(Vec3::new(5.0, 5.0, 0.5) * METER), place, rotation, 0.0);
            let who = put(&mut engine, &person(kind), Vec3::Z * 0.01);
            walk(&mut engine, who, &north(2.0), 150);
            let height = feet(&engine, who).z;
            assert_eq!(height > 1.0, can, "{kind:?} is at {height} on {degrees} degrees");
        }
    }
}

#[test]
fn a_push_wears_off() {
    for kind in KINDS {
        let mut engine = world();
        floor(&mut engine);
        let who = put(&mut engine, &person(kind), Vec3::Z * 0.01);
        walk(&mut engine, who, &Steering::default(), 30);
        let push = Nudge { way: Vec3::X * 2.0 * METER, seconds: 0.5 };
        walk(&mut engine, who, &Steering { push: Some(push), ..Steering::default() }, 1);
        assert!(engine.character(who).unwrap().velocity.x > METER, "{kind:?} is not pushed");
        walk(&mut engine, who, &Steering::default(), 60);
        assert!(engine.character(who).unwrap().velocity.x.abs() < 0.01 * METER, "{kind:?} goes on");
    }
}

#[test]
fn whoever_runs_into_somebody_pushes_them() {
    for [runner, other] in [[Kind::Shape, Kind::Body], [Kind::Body, Kind::Shape], [Kind::Shape; 2], [Kind::Body; 2]] {
        for is_immovable in [false, true] {
            let mut engine = world();
            floor(&mut engine);
            let who = put(&mut engine, &person(runner), Vec3::Z * 0.01);
            let temper = Temper { is_immovable, ..Temper::default() };
            let other = put(&mut engine, &Character { temper, ..person(other) }, Vec3::new(0.0, 1.5, 0.01));
            walk(&mut engine, who, &Steering::default(), 30);
            let start = feet(&engine, other);
            let events = walk(&mut engine, who, &north(3.0), 90);
            assert!(events.contains(&Event::Met { character: who, other }), "{runner:?} met nobody");
            let way = feet(&engine, other).y - start.y;
            assert_eq!(way > 0.05, !is_immovable, "{runner:?} pushed by {way}, {is_immovable}");
            // They may have slipped past each other, but there is always room for both.
            let apart = feet(&engine, who).distance(feet(&engine, other));
            assert!(apart > 0.55, "{runner:?} is in somebody: {apart}");
        }
    }
}

#[test]
fn who_comes_first_does_not_count() {
    let run = |order: [usize; 3]| {
        let mut engine = world();
        floor(&mut engine);
        let places = [Vec3::ZERO, Vec3::new(0.2, 1.0, 0.0), Vec3::new(-0.3, 2.1, 0.0)];
        let mut keys = [CharacterKey::default(); 3];
        for index in order {
            keys[index] = put(&mut engine, &person(Kind::Shape), places[index] + Vec3::Z * 0.01);
        }
        for (key, speed) in keys.into_iter().zip([2.0, 0.0, -2.0]) {
            engine.steer(key, &north(speed));
        }
        (0..60).for_each(|_| engine.step(SECONDS, &mut Vec::new()));
        keys.map(|key| feet(&engine, key))
    };
    let places = run([0, 1, 2]);
    for (one, other) in places.into_iter().zip(run([2, 0, 1])) {
        assert!(one.abs_diff_eq(other, 1e-4), "{one} and {other}");
    }
}

#[test]
fn animals_lean_with_the_ground() {
    for kind in KINDS {
        let mut engine = world();
        let rotation = Quat::from_rotation_x(20.0_f32.to_radians());
        add(&mut engine, Shape::block(Vec3::new(20.0, 20.0, 0.5) * METER), rotation * Vec3::NEG_Z * 0.5, rotation, 0.0);
        let who = put(&mut engine, &animal(kind), Vec3::Z * 0.4);
        walk(&mut engine, who, &north(0.5), 150);
        let [pitch, roll] = engine.character(who).unwrap().lean;
        // Uphill, the front is higher.
        assert!((pitch.to_degrees() + 20.0).abs() < 2.0 && roll.abs() < 0.02, "{kind:?} leans by {pitch} and {roll}");
    }
}

#[test]
fn swimmers_stay_at_the_surface() {
    for kind in KINDS {
        let mut engine = world();
        let who = put(&mut engine, &person(kind), Vec3::Z * 2.0);
        let water = Water { height: 5.0 * METER, float_height: 0.8, covers_shoulders: true };
        let steering = Steering { stance: Some(Stance::Swim), water: Some(water), ..north(1.0) };
        walk(&mut engine, who, &steering, 2);
        walk(&mut engine, who, &Steering { stance: None, ..steering }, 60);
        let (state, feet) = (engine.character(who).unwrap(), feet(&engine, who));
        assert_eq!(state.stance, Stance::Swim, "{kind:?}");
        assert!((feet.z - 2.0).abs() < 0.2 && feet.y > 0.9, "{kind:?} is at {feet}");
    }
}

#[test]
fn the_free_go_through_walls() {
    for kind in KINDS {
        let mut engine = world();
        floor(&mut engine);
        block(&mut engine, Vec3::new(5.0, 0.2, 3.0), Vec3::new(0.0, 1.5, 3.0));
        let who = put(&mut engine, &person(kind), Vec3::Z * 0.01);
        walk(&mut engine, who, &Steering { is_free: true, ..north(3.0) }, 60);
        assert!(feet(&engine, who).abs_diff_eq(Vec3::new(0.0, 3.0, 0.01), 1e-3), "{kind:?}");
    }
}

#[test]
fn turrets_stay() {
    for kind in KINDS {
        let mut engine = world();
        floor(&mut engine);
        let who = put(&mut engine, &Character { is_rooted: true, ..person(kind) }, Vec3::Z * 0.01);
        walk(&mut engine, who, &north(3.0), 60);
        assert!(feet(&engine, who).with_z(0.0).length() < 1e-3, "{kind:?}");
    }
}

#[test]
fn somebody_can_be_put_elsewhere_and_become_larger() {
    for kind in KINDS {
        let mut engine = world();
        floor(&mut engine);
        let who = put(&mut engine, &person(kind), Vec3::Z * 0.01);
        let place = |feet: Vec3| Pose { position: feet * METER, rotation: Quat::from_rotation_z(-1.0) };
        engine.replace_character(who, &person(kind), place(Vec3::new(4.0, 5.0, 0.1)));
        assert!(feet(&engine, who).abs_diff_eq(Vec3::new(4.0, 5.0, 0.1), 1e-4));
        let giant = Form { kind, ..Form::default() }.figure(&Extent { scale: 2.0, ..Extent::PERSON });
        engine.replace_character(who, &Character { figure: giant, ..person(kind) }, place(Vec3::new(1.0, 5.0, 0.1)));
        walk(&mut engine, who, &Steering { heading: 1.0, ..Steering::default() }, 90);
        assert!(feet(&engine, who).abs_diff_eq(Vec3::new(1.0, 5.0, 0.0), 0.12), "{kind:?}");
        engine.remove_character(who);
        assert!(engine.character(who).is_none());
        engine.step(SECONDS, &mut Vec::new());
    }
}

#[test]
fn only_what_is_in_the_way_hinders() {
    for kind in KINDS {
        let mut engine = world();
        floor(&mut engine);
        block(&mut engine, Vec3::new(1.0, 1.0, 2.0), Vec3::new(5.0, 0.0, 2.0));
        let who = put(&mut engine, &person(kind), Vec3::Z * 0.01);
        put(&mut engine, &person(Kind::Body), Vec3::new(0.0, 6.0, 0.01));
        walk(&mut engine, who, &Steering::default(), 30);
        let buildings = Hindrances { buildings: true, ..Hindrances::default() };
        let actors = Hindrances { actors: true, ..Hindrances::default() };
        let has_room = |x, y, hindrances| engine.has_room(who, Vec3::new(x, y, 0.01) * METER, hindrances);
        assert!(has_room(-3.0, 0.0, buildings) && !has_room(5.0, 0.0, buildings), "{kind:?}");
        assert!(!has_room(0.0, 6.0, actors) && has_room(0.0, 6.0, buildings), "{kind:?}");
        // Where they are themselves, nobody is in their way.
        assert!(has_room(0.0, 0.0, actors) && !engine.is_stuck(who) || kind == Kind::Body);
        engine.replace_character(
            who,
            &person(kind),
            Pose { position: Vec3::new(4.2, 0.0, 0.05) * METER, rotation: Quat::IDENTITY },
        );
        engine.step(SECONDS, &mut Vec::new());
        assert!(engine.is_stuck(who), "{kind:?}");
    }
}

#[test]
fn nobody_collides_with_the_body_of_a_shape() {
    // Otherwise the solver would push things twice as hard as whoever walks into them.
    let mut engine = world();
    floor(&mut engine);
    let who = put(&mut engine, &person(Kind::Shape), Vec3::Z * 0.01);
    add(&mut engine, Shape::block(Vec3::splat(0.2) * METER), Vec3::new(0.0, 1.0, 0.2), Quat::IDENTITY, 20.0);
    walk(&mut engine, who, &north(2.0), 60);
    let own = engine.actor(who).unwrap().body();
    assert!(engine.contacts().pairs().all(|pair| !pair.contains(&own)));
    // Questions find them all the same.
    let middle = feet(&engine, who) + Vec3::Z;
    let [from, to] = [-3.0, 3.0].map(|x| (middle + Vec3::X * x) * METER);
    let ray = Ray { from, to, sought: Sought { filter: Filter::default(), layers: None } };
    assert_eq!(engine.ray(&ray).map(|hit| hit.body), Some(own));
}

/// A wavy floor of many triangles, whose front is up or down. In a corner of it is a mast, so that its box is high.
fn waves(engine: &mut Engine, is_upside_down: bool) {
    const COUNT: u32 = 24;
    const SIZE: f32 = 0.5;
    let point = |place: u32| {
        let (x, y) = ((place % COUNT) as f32, (place / COUNT) as f32);
        let height = (x * 2.1).sin() * 0.03 + (y * 1.7).cos() * 0.03;
        Vec3::new((x - COUNT as f32 * 0.5) * SIZE, (y - 2.0) * SIZE, height) * METER
    };
    let square = |place: u32| {
        let corners = [[0, 1, COUNT], [1, COUNT + 1, COUNT]].map(|corners| corners.map(|corner| corner + place));
        corners.map(|[a, b, c]| Triangle { corners: if is_upside_down { [a, c, b] } else { [a, b, c] }, material: 0 })
    };
    let squares = (0..COUNT * (COUNT - 1)).filter(|place| place % COUNT < COUNT - 1);
    let mast = Triangle { corners: [0, 1, COUNT * COUNT], material: 0 };
    let triangles = squares.flat_map(square).chain([mast]).collect();
    let points = (0..COUNT * COUNT).map(point).chain([point(0) + Vec3::Z * 20.0 * METER]).collect();
    let mesh = Mesh { points, triangles, ..Mesh::default() };
    add(engine, Shape::Mesh(mesh), Vec3::ZERO, Quat::IDENTITY, 0.0);
}

/// The lowest and the highest speed of somebody who runs over waves.
fn speeds(kind: Kind) -> [f32; 2] {
    let mut engine = world();
    waves(&mut engine, false);
    let who = put(&mut engine, &person(kind), Vec3::new(0.1, 0.0, 0.1));
    walk(&mut engine, who, &north(3.0), 20);
    (0..120).fold([f32::MAX, 0.0], |[least, most], _| {
        walk(&mut engine, who, &north(3.0), 1);
        let speed = engine.character(who).unwrap().velocity.with_z(0.0).length() / METER;
        [least.min(speed), most.max(speed)]
    })
}

#[test]
fn real_bodies_do_not_catch_on_edges_between_triangles() {
    let [least, most] = speeds(Kind::Body);
    assert!(least > 2.9 && most < 3.1, "{least} to {most}");
}

#[test]
fn shapes_go_through_the_back_of_a_floor() {
    for (kind, stands) in [(Kind::Shape, false), (Kind::Body, true)] {
        let mut engine = world();
        waves(&mut engine, true);
        let who = put(&mut engine, &person(kind), Vec3::new(0.1, 1.0, 0.5));
        walk(&mut engine, who, &Steering::default(), 90);
        assert_eq!(feet(&engine, who).z > -0.5, stands, "{kind:?}");
    }
}

#[test]
fn a_solid_just_under_a_floor_is_not_touched() {
    let mut engine = world();
    // The nearest triangle before a solid does not hide it, so there are two. Solids are only looked at again when another
    // triangle is found, which is the lowest floor.
    for height in [0.0, 0.0, -0.01] {
        floor_at(&mut engine, height);
    }
    let under = add(&mut engine, Shape::block(Vec3::new(5.0, 5.0, 0.5) * METER), Vec3::Z * -0.505, Quat::IDENTITY, 0.0);
    let who = put(&mut engine, &person(Kind::Shape), Vec3::Z * 0.01);
    walk(&mut engine, who, &Steering::default(), 30);
    let touches = engine.actor(who).unwrap().touches();
    assert!(!touches.is_empty() && touches.iter().all(|touch| touch.body != under));
}

#[test]
fn who_flies_goes_where_they_want() {
    for kind in KINDS {
        let mut engine = world();
        floor(&mut engine);
        let who = put(&mut engine, &person(kind), Vec3::Z * 0.01);
        walk(&mut engine, who, &Steering { stance: Some(Stance::Fly), ..Steering::default() }, 1);
        let start = feet(&engine, who);
        let way = Vec3::new(1.0, 2.0, 3.0);
        walk(&mut engine, who, &Steering { velocity: way * METER, ..Steering::default() }, 60);
        assert!((feet(&engine, who) - start).abs_diff_eq(way, 1e-2), "{kind:?} is at {}", feet(&engine, who));
        walk(&mut engine, who, &Steering { stance: Some(Stance::Air), ..Steering::default() }, 120);
        let state = engine.character(who).unwrap();
        assert!(state.stance == Stance::Ground && feet(&engine, who).z < 0.12, "{kind:?} is {:?}", state.stance);
    }
}

#[test]
fn who_hangs_between_slopes_gets_over_higher_steps() {
    let mut engine = world();
    for (side, degrees) in [(1.0, 70.0_f32), (-1.0, -70.0)] {
        let rotation = Quat::from_rotation_y(-degrees.to_radians());
        let place = rotation * Vec3::new(side * 3.0, 0.0, -0.5);
        add(&mut engine, Shape::block(Vec3::new(4.0, 5.0, 0.5) * METER), place, rotation, 0.0);
    }
    let who = put(&mut engine, &person(Kind::Shape), Vec3::Z * 0.8);
    walk(&mut engine, who, &Steering::default(), 30);
    let higher_steps = |engine: &Engine| engine.actor(who).unwrap().higher_steps;
    assert!(higher_steps(&engine) <= 0.0);
    // They have come down by 5 cm in more than 2 seconds.
    let course = engine.actor_mut(who).unwrap().course_mut();
    course.stance = Stance::Air;
    course.fall = Fall { start: course.feet.z + 0.05, seconds: 2.5 };
    walk(&mut engine, who, &Steering::default(), 1);
    assert!((higher_steps(&engine) - 4.0).abs() < 1e-6);
}

#[test]
fn some_things_are_pushed_softly_or_not_at_all() {
    /// Things that one can pick up, missiles, and furnishings.
    const CLUTTER: u8 = 4;
    const MISSILE: u8 = 6;
    const PROP: u8 = 10;
    let top_speed = |layer: u8, kilograms: f32| {
        let mut engine = world();
        floor(&mut engine);
        let size = Shape::block(Vec3::splat(0.3) * METER);
        let thing = add(&mut engine, size, Vec3::new(0.0, 1.0, 0.31), Quat::IDENTITY, kilograms);
        engine.change(thing, Change::Filter(Filter { layer, ..Filter::default() }));
        let who = put(&mut engine, &person(Kind::Shape), Vec3::Z * 0.01);
        (0..60).fold(0.0_f32, |top, _| {
            walk(&mut engine, who, &north(2.0), 1);
            top.max(engine.body(thing).unwrap().velocity.linear.y / METER)
        })
    };
    // Half of what they can push at all is 47.5 kg.
    let usual = top_speed(PROP, 47.0);
    assert!(usual > 0.3, "{usual}");
    let softly = top_speed(PROP, 48.0);
    assert!((0.001..usual * 0.06).contains(&softly), "{softly} instead of {usual}");
    // Who is too heavy is like a wall.
    assert!(top_speed(MISSILE, 60.0).abs() < 0.01 && top_speed(CLUTTER, 96.0).abs() < 0.01);
}
