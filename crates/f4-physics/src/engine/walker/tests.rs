//! Walks that one can work out by hand. Everything here is in meters, and steps are as long as in the game.

use std::sync::Arc;

use f4_core::maths::Transform;
use glam::{Mat3, Vec3};

use super::{
    footing::{Encounter, Footing, Others, Steps, Temper},
    *,
};
use crate::{
    Body, Change, Filter, Layers, METER, Physics, Pose, Shape, System, SystemKey, Velocity,
    body::{Damping, Mass, Motion as Mover, TopSpeed},
    engine::{Space, contact::PieceKey},
    shape::Material,
};

const SECONDS: f32 = 1.0 / 60.0;
/// The layer of triggers.
const TRIGGER: u8 = 12;
const PERSON: Filter = Filter { layer: Layers::CHARACTER, part: 0, group: 900, is_linked: false, is_off: false };

fn world() -> Engine {
    let layers = Layers { collides: [u64::MAX; 64], triggers: 1 << TRIGGER };
    Engine::new(layers, Space { gravity: Vec3::ZERO, ..Space::EXTERIOR })
}

/// Adds a block at a place, in a layer. `mover` says what can move it.
fn add(engine: &mut Engine, half_size: Vec3, place: Transform, layer: u8, mover: Mover) -> SystemKey {
    let body = Body {
        shape: Arc::new(Shape::block(half_size * METER)),
        materials: vec![Material::default()],
        pose: Pose::default(),
        motion: mover,
        mass: Mass { kilograms: if mover == Mover::Dynamic { 10.0 } else { 0.0 }, ..Mass::default() },
        shape_mass: None,
        damping: Damping::default(),
        top_speed: TopSpeed::default(),
        filter: Filter { layer, ..Filter::default() },
        is_trigger: false,
        reports_hits: false,
        starts_held: false,
    };
    let place = Transform { translation: place.translation * METER, ..place };
    engine.add(&System { bodies: vec![body], joints: Vec::new() }, &place)
}

fn at(translation: Vec3) -> Transform {
    Transform { translation, ..Transform::IDENTITY }
}

fn ball(radius: f32) -> Arc<Shape> {
    Arc::new(Shape::Sphere { center: Vec3::ZERO, radius: radius * METER })
}

/// A floor whose top is at a height of 0.
fn floor(engine: &mut Engine) -> SystemKey {
    add(engine, Vec3::new(20.0, 20.0, 1.0), at(Vec3::NEG_Z), 1, Mover::Fixed)
}

/// Somebody round of half a meter, who stands on the floor with their usual distance.
fn walker() -> ShapeWalker {
    let mut walker = ShapeWalker::new(ball(0.5), PERSON, Gait::default());
    walker.position = Vec3::Z * 0.55;
    walker
}

fn is_close(one: Vec3, other: Vec3) -> bool {
    one.abs_diff_eq(other, 2e-3)
}

/// Knows one body of somebody else, and takes everything for a step or nothing.
struct Known {
    other: Option<(BodyKey, Temper)>,
    has_steps: bool,
    shoves: Vec<Shove>,
}

const NOBODY: Known = Known { other: None, has_steps: false, shoves: Vec::new() };

impl Others for Known {
    fn temper(&self, body: BodyKey) -> Option<Temper> {
        self.other.filter(|(other, _)| *other == body).map(|(_, temper)| temper)
    }

    fn is_step(&mut self, _: &Engine, _: &Touch) -> bool {
        self.has_steps
    }

    fn shove(&mut self, _: &Engine, shove: &mut Shove) {
        self.shoves.push(*shove);
    }
}

/// Lets somebody want to go somewhere for some steps.
fn walk(
    engine: &mut Engine,
    walker: &mut ShapeWalker,
    way: Vec3,
    steps: usize,
    manners: &mut impl Manners,
) -> Vec<Notice> {
    let mut notices = Vec::new();
    for _ in 0..steps {
        walker.velocity = way;
        walker.step(engine, SECONDS, manners, &mut notices);
    }
    notices
}

#[test]
fn a_shape_stands_on_the_floor_and_stops_at_a_wall() {
    let mut engine = world();
    floor(&mut engine);
    add(&mut engine, Vec3::new(0.5, 20.0, 5.0), at(Vec3::X * 2.5), 1, Mover::Fixed);
    let mut walker = walker();
    // The wall begins at 2 meters, so the middle gets to 1.45. Along it, nothing stops them.
    walk(&mut engine, &mut walker, Vec3::new(2.0, 1.0, -1.0), 120, &mut ());
    assert!(is_close(walker.position, Vec3::new(1.45, 2.0, 0.55)), "{}", walker.position);
    assert!(is_close(walker.velocity, Vec3::Y));
    let ground = walker.ground(&engine, Vec3::NEG_Z, &mut ());
    assert_eq!((ground.hold, ground.velocity), (Hold::Stands, Vec3::ZERO));
    assert!(is_close(ground.normal, Vec3::Z));
}

#[test]
fn nothing_carries_somebody_in_the_air() {
    let mut engine = world();
    floor(&mut engine);
    let mut walker = walker();
    walker.position.z = 3.0;
    walk(&mut engine, &mut walker, Vec3::X, 2, &mut ());
    assert_eq!(walker.ground(&engine, Vec3::NEG_Z, &mut ()), Ground::default());
    // A fast fall ends on the floor, and not in it or behind it.
    walk(&mut engine, &mut walker, Vec3::NEG_Z * 500.0, 1, &mut ());
    assert!((walker.position.z - 0.55).abs() < 2e-3, "{}", walker.position);
}

#[test]
fn steep_slopes_are_walls() {
    for (degrees, holds) in [(40.0_f32, Hold::Stands), (70.0, Hold::Slides)] {
        let mut engine = world();
        let rotation = Mat3::from_rotation_y(-degrees.to_radians());
        let up = rotation * Vec3::Z;
        let slope = Transform { rotation, ..at(-up) };
        add(&mut engine, Vec3::new(20.0, 20.0, 1.0), slope, 1, Mover::Fixed);
        let mut walker = walker();
        walker.gait.steepest = 60.0_f32.to_radians().cos();
        walker.position = up * 0.55;
        walk(&mut engine, &mut walker, Vec3::X, 30, &mut ());
        // Uphill is to the east.
        let has_climbed = walker.position.z > up.z * 0.55 + 0.1;
        assert_eq!(has_climbed, holds == Hold::Stands, "{degrees}: {}", walker.position);
        assert_eq!(walker.ground(&engine, Vec3::NEG_Z, &mut ()).hold, holds, "{degrees}");
    }
}

#[test]
fn moving_ground_takes_them_along() {
    let mut engine = world();
    let platform = add(&mut engine, Vec3::new(3.0, 3.0, 0.5), at(Vec3::Z * -0.5), 1, Mover::Keyframed);
    let platform = engine.bodies(platform)[0];
    engine.change(platform, Change::Velocity(Velocity { linear: Vec3::X * METER, angular: Vec3::ZERO }));
    let mut walker = walker();
    walker.gait.friction.sticking = 1.0;
    walk(&mut engine, &mut walker, Vec3::NEG_Z, 1, &mut ());
    assert!(is_close(walker.velocity, Vec3::X), "{}", walker.velocity);
    assert!(is_close(walker.position, Vec3::new(SECONDS, 0.0, 0.55)));
    assert!(is_close(walker.ground(&engine, Vec3::NEG_Z, &mut ()).velocity, Vec3::X));
    assert!(is_close(walker.predicted(&engine, SECONDS), Vec3::new(SECONDS * 2.0, 0.0, 0.55)));
}

#[test]
fn what_is_known_is_told_once() {
    let mut engine = world();
    floor(&mut engine);
    let told = walk(&mut engine, &mut walker(), Vec3::new(1.0, 0.0, -1.0), 30, &mut ());
    assert!(matches!(told[..], [Notice::Touched(_)]), "{told:?}");
}

#[test]
fn ground_that_rises_has_moved_on_after_a_part_of_a_step() {
    let mut engine = world();
    let platform = add(&mut engine, Vec3::new(3.0, 3.0, 0.5), at(Vec3::Z * -0.5), 1, Mover::Keyframed);
    let platform = engine.bodies(platform)[0];
    engine.change(platform, Change::Velocity(Velocity { linear: Vec3::Z * 3.0 * METER, angular: Vec3::ZERO }));
    // The wall stops them after 4 of the 5 centimeters that they want to go, and then they look again.
    add(&mut engine, Vec3::new(0.5, 20.0, 5.0), at(Vec3::X * 1.09), 1, Mover::Fixed);
    let mut walker = walker();
    walk(&mut engine, &mut walker, Vec3::new(3.0, 0.0, -1.0), 1, &mut ());
    // The ground rises by 5 centimeters, and so do they.
    assert!(is_close(walker.position, Vec3::new(0.04, 0.0, 0.6)), "{}", walker.position);
}

#[test]
fn the_gap_is_kept_before_a_slanted_wall() {
    let mut engine = world();
    let platform = add(&mut engine, Vec3::new(3.0, 3.0, 0.5), at(Vec3::Z * -0.5), 1, Mover::Keyframed);
    let platform = engine.bodies(platform)[0];
    engine.change(platform, Change::Velocity(Velocity { linear: Vec3::X * 6.0 * METER, angular: Vec3::ZERO }));
    let rotation = Mat3::from_rotation_z(45.0_f32.to_radians());
    let to_wall = rotation * Vec3::X;
    let mut walker = walker();
    walker.position.z = 0.549;
    // It is a centimeter farther away than the gap, and nobody sees it before the platform takes them there.
    let wall = Transform { rotation, ..at(walker.position + to_wall * (0.5 + 0.06 + 0.5)) };
    add(&mut engine, Vec3::new(0.5, 5.0, 5.0), wall, 1, Mover::Fixed);
    (walker.gait.reach, walker.gait.looks, walker.gait.friction.sticking) = (0.0, 1, 1.0);
    // They are pressed down so hard that they stick to it.
    walk(&mut engine, &mut walker, Vec3::NEG_Z * 10.0, 1, &mut ());
    let way = walker.position.dot(to_wall);
    assert!((way - 0.01).abs() < 1e-3, "{way}");
}

#[test]
fn what_is_in_the_way_is_pushed() {
    // A block of 10 kg whose middle is as high as that of the walker, so it does not turn.
    let push = |strength: f32, origin: f32| {
        let mut engine = world();
        let thing = add(&mut engine, Vec3::splat(0.5), at(Vec3::new(1.0, 0.0, 0.55)), 4, Mover::Dynamic);
        let thing = engine.bodies(thing)[0];
        engine.set_center(thing, Vec3::new(1.0 + origin, 0.0, 0.55) * METER);
        let mut walker = walker();
        (walker.gait.strength, walker.gait.looks) = (strength, 1);
        let notices = walk(&mut engine, &mut walker, Vec3::X, 1, &mut ());
        assert!(matches!(notices[..], [Notice::Touched(touch)] if touch.body == thing));
        engine.motion(thing).unwrap().velocity.x
    };
    // Nine tenths of the speed between both, or what the strength gives in a step.
    assert!((push(f32::MAX, 0.0) - 0.9).abs() < 1e-3);
    assert!((push(300.0, 0.0) - 300.0 * SECONDS / 10.0).abs() < 1e-3);
    // The mistake of the original: it is kicked if its center of mass is behind its origin, here by 0.4 * 0.1 * 60.
    assert!((push(f32::MAX, 0.1) - (0.9 + 2.4)).abs() < 1e-2);
    assert!((push(f32::MAX, -0.1) - 0.9).abs() < 1e-2);
}

#[test]
fn nobody_is_stopped_by_their_own_body() {
    let way = |is_own: bool| {
        let mut engine = world();
        // The body in which others see them is a little before them, and a wall half a meter.
        let body = add(&mut engine, Vec3::new(0.1, 0.5, 0.5), at(Vec3::new(0.7, 0.0, 0.55)), 4, Mover::Keyframed);
        add(&mut engine, Vec3::new(0.5, 5.0, 5.0), at(Vec3::X * 1.55), 1, Mover::Fixed);
        let mut walker = walker();
        walker.body = is_own.then(|| engine.bodies(body)[0]);
        walk(&mut engine, &mut walker, Vec3::X, 120, &mut ());
        walker.position.x
    };
    assert!((way(true) - 0.5).abs() < 2e-3, "{}", way(true));
    assert!(way(false).abs() < 0.1, "{}", way(false));
}

#[test]
fn the_order_of_walkers_does_not_count_if_all_go_first() {
    // Two walk into the same thing from both sides, and each sees it as it was before the step.
    let speeds = [[0, 1], [1, 0]].map(|order| {
        let mut engine = world();
        let thing = add(&mut engine, Vec3::splat(0.5), at(Vec3::new(1.0, 0.0, 0.55)), 4, Mover::Dynamic);
        let thing = engine.bodies(thing)[0];
        let mut walkers = [walker(), walker()];
        (walkers[0].velocity, walkers[1].velocity) = (Vec3::X, Vec3::NEG_X * 2.0);
        walkers[1].position.x = 2.0;
        for walker in order {
            walkers[walker].go(&mut engine, SECONDS, &mut (), &mut Vec::new());
        }
        assert_eq!(engine.motion(thing).unwrap().velocity, Vec3::ZERO);
        walkers.iter_mut().for_each(|walker| walker.settle(&mut engine));
        engine.motion(thing).unwrap().velocity
    });
    assert!(speeds[0] == speeds[1] && is_close(speeds[0], Vec3::NEG_X * 0.9), "{speeds:?}");
}

#[test]
fn triggers_are_told_of_who_comes_and_goes() {
    let mut engine = world();
    let trigger = add(&mut engine, Vec3::splat(0.2), at(Vec3::new(3.0, 0.0, 0.55)), TRIGGER, Mover::Fixed);
    let trigger = engine.bodies(trigger)[0];
    engine.triggers.push(trigger);
    let mut walker = walker();
    let told = walk(&mut engine, &mut walker, Vec3::X * 3.0, 60, &mut ());
    assert_eq!(told, [Notice::Entered(trigger)]);
    assert!((walker.position.x - 3.0).abs() < 1e-3, "nothing stops them there");
    let told = walk(&mut engine, &mut walker, Vec3::X * 3.0, 60, &mut ());
    assert_eq!(told, [Notice::Exited(trigger)]);
    // Who was put there without walking is noticed too, and keeps their velocity.
    walker.position.x = 3.0;
    let mut told = Vec::new();
    walker.stay(&mut engine, SECONDS, &mut (), &mut told);
    assert_eq!((&told[..], walker.velocity), (&[Notice::Entered(trigger)][..], Vec3::X * 3.0));
    assert!(is_close(walker.position, Vec3::new(3.0, 0.0, 0.55)) && walker.filter == PERSON);
    // Who leaves the world leaves it as well.
    told.clear();
    walker.leave_triggers(&mut told);
    assert_eq!(told, [Notice::Exited(trigger)]);
}

#[test]
fn what_is_gone_is_not_touched() {
    let mut engine = world();
    let system = floor(&mut engine);
    let mut walker = walker();
    walk(&mut engine, &mut walker, Vec3::NEG_Z, 1, &mut ());
    assert_eq!(walker.touches().len(), 1);
    engine.remove(system);
    let told = walk(&mut engine, &mut walker, Vec3::NEG_Z, 1, &mut ());
    assert!(matches!(told[..], [Notice::Left(_)]) && walker.touches().is_empty());
}

#[test]
fn a_shape_takes_its_own_body_along() {
    let mut engine = world();
    let mut walker = walker();
    let body = add(&mut engine, Vec3::splat(0.5), at(walker.position), Layers::CHARACTER, Mover::Keyframed);
    let body = engine.bodies(body)[0];
    walker.body = Some(body);
    // It stands in the middle of that body, and is not stopped by it.
    let told = walk(&mut engine, &mut walker, Vec3::X, 60, &mut ());
    assert!(told.is_empty() && is_close(walker.position, Vec3::new(1.0, 0.0, 0.55)), "{}", walker.position);
    assert!(is_close(place_of(&engine, body), walker.position));
}

#[test]
fn two_people_cannot_walk_through_each_other() {
    let mut engine = world();
    let other = add(&mut engine, Vec3::splat(0.5), at(Vec3::new(1.5, 0.0, 0.55)), Layers::CHARACTER, Mover::Keyframed);
    let other = engine.bodies(other)[0];
    for (ignores_people, stops) in [(false, true), (true, false)] {
        let mut people = Known { other: Some((other, Temper { ignores_people, ..Temper::default() })), ..NOBODY };
        let mut walker = walker();
        let mut footing = Footing::new(Temper::default(), Vec3::X, &mut people);
        let told = walk(&mut engine, &mut walker, Vec3::X * 2.0, 60, &mut footing);
        assert_eq!(walker.position.x < 0.5, stops, "{}", walker.position);
        assert!(told.iter().any(|notice| matches!(notice, Notice::Met(met) if met.body == other)));
        assert_eq!(footing.encounters.iter().any(|met| matches!(met, Encounter::Person(_))), stops);
        assert_eq!(footing.found.support, None, "nobody stands on others");
    }
}

#[test]
fn friction_holds_who_hardly_wants_to_go() {
    let mut engine = world();
    floor(&mut engine);
    let mut others = NOBODY;
    let mut footing = Footing::new(Temper::default(), Vec3::ZERO, &mut others);
    // It is 5.77 on ground that is not steep, for each meter a second that they are pressed down.
    for (speed, goes) in [(0.5, false), (0.7, true)] {
        let mut walker = walker();
        walk(&mut engine, &mut walker, Vec3::new(speed, 0.0, -0.1), 10, &mut footing);
        assert_eq!(walker.position.x > 0.05, goes, "{}", walker.position);
    }
}

#[test]
fn a_step_is_no_wall() {
    // It is so high that the ball touches its edge at 60 degrees, which is too steep without a step.
    for has_steps in [false, true] {
        let mut engine = world();
        floor(&mut engine);
        add(&mut engine, Vec3::new(5.0, 5.0, 0.15), at(Vec3::new(6.0, 0.0, 0.15)), 1, Mover::Fixed);
        let mut others = Known { has_steps, ..NOBODY };
        let mut footing = Footing::new(Temper::default(), Vec3::X, &mut others);
        let mut walker = walker();
        walk(&mut engine, &mut walker, Vec3::new(2.0, 0.0, -0.2), 60, &mut footing);
        assert_eq!(walker.position.x > 1.0, has_steps, "{}", walker.position);
        assert!(footing.found.supports > 0);
    }
}

#[test]
fn a_bumper_carries_nobody() {
    let mut engine = world();
    floor(&mut engine);
    let mut others = NOBODY;
    let mut footing = Footing::new(Temper::default(), Vec3::ZERO, &mut others);
    let mut walker = walker();
    let part = |shape: Arc<Shape>| crate::shape::Part { shape, place: Transform::IDENTITY, material: 0 };
    walker.shape = Arc::new(Shape::Compound(vec![part(ball(0.2)), part(ball(0.5))]));
    footing.bumper = Some(1);
    walk(&mut engine, &mut walker, Vec3::NEG_Z, 30, &mut footing);
    // Only the smaller part keeps them from the floor.
    assert!((0.1..0.3).contains(&walker.position.z), "{}", walker.position);
    assert_eq!(footing.found.support.and_then(|touch| touch.own_part), Some(0));
}

/// A body that walks, and how it goes on in a step with its contacts.
fn body_walker(engine: &mut Engine, position: Vec3) -> BodyWalker {
    let pose = Pose { position: position * METER, ..Pose::default() };
    let system = engine.add_walker(ball(0.5), Material::default(), PERSON, 80.0, pose);
    BodyWalker::new(engine.bodies(system)[0])
}

fn step(engine: &mut Engine, walker: &mut BodyWalker, velocity: Vec3, steps: Option<&mut Steps<'_, Known>>) -> Ground {
    engine.change(walker.body, Change::Velocity(Velocity { linear: velocity * METER, angular: Vec3::ZERO }));
    engine.begin_step(SECONDS, &mut Vec::new());
    let mut extra = Extra::default();
    match steps {
        None => walker.look(engine, &mut extra, |_, _| Kept::Yes),
        Some(steps) => {
            walker.look(engine, &mut extra, |engine, footfall| steps.keep(engine, footfall));
            steps.replace(engine, walker, &mut extra);
        }
    }
    let ground = walker.ground(engine, SECONDS);
    engine.solve(&mut extra);
    engine.finish();
    ground
}

fn place_of(engine: &Engine, body: BodyKey) -> Vec3 {
    engine.motion(body).unwrap().center
}

#[test]
fn a_body_stands_and_stops_at_a_wall() {
    let mut engine = world();
    floor(&mut engine);
    add(&mut engine, Vec3::new(0.5, 20.0, 5.0), at(Vec3::X * 2.5), 1, Mover::Fixed);
    let mut walker = body_walker(&mut engine, Vec3::Z * 0.5);
    let mut ground = Ground::default();
    for _ in 0..120 {
        ground = step(&mut engine, &mut walker, Vec3::new(2.0, 1.0, -0.2), None);
    }
    let place = place_of(&engine, walker.body);
    assert!(place.abs_diff_eq(Vec3::new(1.5, 2.0, 0.5), 0.02), "{place}");
    assert_eq!((ground.hold, ground.is_loose), (Hold::Stands, false));
    assert_eq!(engine.details(walker.body).unwrap().place.rotation, Mat3::IDENTITY);
}

#[test]
fn a_body_knows_how_far_the_ground_is() {
    for (mover, gap) in [(Mover::Fixed, 0.02 - 0.005), (Mover::Dynamic, 0.01)] {
        for is_first in [false, true] {
            let mut engine = world();
            let size = Vec3::new(2.0, 2.0, 1.0);
            let mut walker = None;
            if is_first {
                walker = Some(body_walker(&mut engine, Vec3::Z * 0.52));
            }
            add(&mut engine, size, at(Vec3::NEG_Z), 1, mover);
            let mut walker = walker.unwrap_or_else(|| body_walker(&mut engine, Vec3::Z * 0.52));
            walker.gap = 0.005;
            let ground = step(&mut engine, &mut walker, Vec3::ZERO, None);
            assert!((ground.gap - gap).abs() < 1e-4, "{ground:?}");
            assert_eq!((ground.hold, ground.is_loose), (Hold::Stands, mover == Mover::Dynamic));
            // Where they touch is on the ground and not on them, whoever of both came first.
            assert!(walker.footfalls[0].point.abs_diff_eq(Vec3::ZERO, 1e-4), "{}", walker.footfalls[0].point);
        }
    }
}

#[test]
fn a_wall_is_made_up_before_a_steep_slope() {
    let mut engine = world();
    let rotation = Mat3::from_rotation_y(-70.0_f32.to_radians());
    let up = rotation * Vec3::Z;
    add(&mut engine, Vec3::new(20.0, 20.0, 1.0), Transform { rotation, ..at(-up) }, 1, Mover::Fixed);
    let mut walker = body_walker(&mut engine, up * 0.5);
    for _ in 0..30 {
        let ground = step(&mut engine, &mut walker, Vec3::X * 2.0, None);
        assert!(
            matches!(walker.footfalls[..], [slope, wall] if !slope.is_wall && wall.is_wall && wall.normal.z == 0.0)
        );
        assert_ne!(ground.hold, Hold::Stands);
    }
    let place = place_of(&engine, walker.body);
    assert!((place.z - up.z * 0.5).abs() < 0.02, "nobody goes up there: {place}");
}

#[test]
fn bodies_do_not_kick_what_they_walk_into() {
    let mut others = NOBODY;
    let mut engine = world();
    let thing = add(&mut engine, Vec3::splat(0.5), at(Vec3::new(1.0, 0.0, 0.5)), 4, Mover::Dynamic);
    let thing = engine.bodies(thing)[0];
    let mut walker = body_walker(&mut engine, Vec3::Z * 0.5);
    let mut steps = Steps::new(Temper::default(), &mut others);
    for _ in 0..20 {
        step(&mut engine, &mut walker, Vec3::X, Some(&mut steps));
    }
    let way = place_of(&engine, thing).x - 1.0;
    assert!((way - 20.0 * SECONDS).abs() < 0.03, "it goes along with them: {way}");

    // What weighs too much is like a wall, although it is loose.
    steps.temper.heaviest = 5.0;
    let before = place_of(&engine, thing);
    engine.change(thing, Change::Velocity(Velocity::default()));
    for _ in 0..20 {
        step(&mut engine, &mut walker, Vec3::X, Some(&mut steps));
    }
    assert!(place_of(&engine, thing).abs_diff_eq(before, 1e-3) && place_of(&engine, walker.body).x < 0.4);
}

#[test]
fn made_up_contacts_leave_the_room_that_there_is() {
    let mut engine = world();
    add(&mut engine, Vec3::splat(0.5), at(Vec3::new(1.02, 0.0, 0.5)), 4, Mover::Dynamic);
    let mut walker = body_walker(&mut engine, Vec3::Z * 0.5);
    let mut others = NOBODY;
    let mut steps = Steps::new(Temper { heaviest: 5.0, ..Temper::default() }, &mut others);
    for _ in 0..20 {
        step(&mut engine, &mut walker, Vec3::X, Some(&mut steps));
    }
    let way = place_of(&engine, walker.body).x;
    assert!((way - 0.02).abs() < 3e-3, "{way}");
}

#[test]
fn bodies_go_up_steps() {
    let mut others = Known { has_steps: true, ..NOBODY };
    let mut engine = world();
    floor(&mut engine);
    add(&mut engine, Vec3::new(5.0, 5.0, 0.15), at(Vec3::new(5.45, 0.0, 0.15)), 1, Mover::Fixed);
    let mut walker = body_walker(&mut engine, Vec3::Z * 0.5);
    let mut steps = Steps::new(Temper::default(), &mut others);
    for _ in 0..60 {
        step(&mut engine, &mut walker, Vec3::new(2.0, 0.0, -0.1), Some(&mut steps));
        let steepest = steps.temper.steepest;
        assert!(walker.footfalls.iter().all(|footfall| footfall.normal.z >= steepest), "a step counts as ground");
    }
    let place = place_of(&engine, walker.body);
    assert!(steps.is_on_step && place.x > 1.0 && (place.z - 0.8).abs() < 0.03, "{place}");
}

#[test]
fn nobody_pushes_who_cannot_be_moved() {
    let mut engine = world();
    let other = body_walker(&mut engine, Vec3::new(1.0, 0.0, 0.5)).body;
    let mut walker = body_walker(&mut engine, Vec3::Z * 0.5);
    let filter = Filter { group: 901, ..PERSON };
    engine.change(other, Change::Filter(filter));
    let mut others = Known { other: Some((other, Temper { is_immovable: true, ..Temper::default() })), ..NOBODY };
    let mut steps = Steps::new(Temper::default(), &mut others);
    for _ in 0..30 {
        step(&mut engine, &mut walker, Vec3::X, Some(&mut steps));
    }
    assert!(place_of(&engine, other).abs_diff_eq(Vec3::new(1.0, 0.0, 0.5), 1e-4));
    assert!(place_of(&engine, walker.body).x < 0.02);
    assert!(steps.encounters.iter().any(|met| matches!(met, Encounter::Person(met) if met.body == other)));
}

#[test]
fn a_piece_that_only_people_bump_into_stops_at_nothing_else() {
    let mut engine = world();
    add(&mut engine, Vec3::splat(0.5), at(Vec3::new(1.0, 0.0, 0.5)), 1, Mover::Fixed);
    let mut walker = body_walker(&mut engine, Vec3::Z * 0.5);
    let mut others = NOBODY;
    let mut steps = Steps::new(Temper::default(), &mut others);
    steps.bumper = Some(PieceKey { part: None, piece: 0 });
    for _ in 0..30 {
        step(&mut engine, &mut walker, Vec3::X, Some(&mut steps));
    }
    assert!((place_of(&engine, walker.body).x - 0.5).abs() < 1e-3);
}
