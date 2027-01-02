//! Things with bodies in the real engine, without the game.

use f4_physics::{
    Change, Engine, Filter, Layers, METER, Material, Physics, Shape, Velocity,
    body::{Damping, Joint, Limit, Mass, TopSpeed},
    engine::Space,
};
use f4_save::reference::Block;
use glam::Vec3;

use super::*;

const ROOT: usize = 0;
const ARM: usize = 1;
const HAND: usize = 2;
const HAT: usize = 3;

fn engine() -> Engine {
    Engine::new(Layers { collides: [u64::MAX; 64], triggers: 0 }, Space::EXTERIOR)
}

/// A block with sides of a meter.
fn block(kilograms: f32, group: u16) -> f4_physics::Body {
    f4_physics::Body {
        shape: Arc::new(Shape::block(Vec3::splat(METER * 0.5))),
        materials: vec![Material::default()],
        pose: Pose::default(),
        motion: Motion::Dynamic,
        mass: Mass { kilograms, ..Mass::default() },
        shape_mass: None,
        damping: Damping::default(),
        top_speed: TopSpeed::default(),
        filter: Filter { group, ..Filter::default() },
        is_trigger: false,
        reports_hits: false,
        starts_held: false,
    }
}

fn joint(first: usize, second: usize) -> Joint {
    Joint {
        bodies: (first, Some(second)),
        frames: [Pose::default(); 2],
        slide: [Limit::default(); 3],
        turn: [Limit::default(); 3],
        lean: [None; 2],
        length: None,
        stiffness: 1.0,
        friction: 0.0,
        motor: None,
        pull: None,
        strength: None,
    }
}

fn to(x: f32, y: f32, z: f32) -> Transform {
    Transform { translation: Vec3::new(x, y, z), ..Transform::IDENTITY }
}

/// A doll: an arm 100 units to the east, with a hand 50 farther, and a hat 200 above. A joint is between arm and hand, and
/// one between arm and hat.
fn doll() -> Blueprint {
    let node = |name: &str, parent, place, body: Option<usize>| Node {
        name: Name::new(name),
        block: 0,
        parent,
        place,
        tie: body.map(|body| Tie { system: 0, body, flags: TieFlags::FOLLOWS }),
    };
    let system =
        System { bodies: vec![block(1.0, 0), block(2.0, 0), block(4.0, 0)], joints: vec![joint(1, 0), joint(2, 0)] };
    Blueprint {
        nodes: vec![
            node("Doll", None, Transform::IDENTITY, None),
            node("Arm", Some(ROOT), to(100.0, 0.0, 0.0), Some(0)),
            node("Hand", Some(ARM), to(50.0, 0.0, 0.0), Some(1)),
            node("Hat", Some(ROOT), to(0.0, 0.0, 200.0), Some(2)),
        ],
        systems: vec![Arc::new(system)],
    }
}

fn added(blueprint: &Blueprint, size: f32, leader: Leader) -> (Engine, Bodies) {
    let (mut physics, mut thing) = (engine(), Bodies::new(blueprint, size));
    thing.set_place(ROOT, Transform { scale: size, ..to(1000.0, 0.0, 0.0) });
    thing.enter(&mut physics, Start::Awake, leader, 7);
    (physics, thing)
}

fn position(physics: &Engine, thing: &Bodies, part: usize) -> Vec3 {
    physics.body(thing.body(physics, part).unwrap()).unwrap().pose.position
}

fn kilograms(physics: &Engine, thing: &Bodies) -> [f32; 3] {
    [ARM, HAND, HAT].map(|part| thing.mass(physics, part))
}

#[track_caller]
fn close(one: Vec3, other: Vec3) {
    assert!(one.abs_diff_eq(other, 0.05), "{one} is not {other}");
}

#[test]
fn bodies_enter_where_their_objects_are() {
    let (physics, thing) = added(&doll(), 2.0, Leader::Place);
    close(position(&physics, &thing, ARM), Vec3::new(1200.0, 0.0, 0.0));
    close(position(&physics, &thing, HAND), Vec3::new(1300.0, 0.0, 0.0));
    close(position(&physics, &thing, HAT), Vec3::new(1000.0, 0.0, 400.0));
    // Twice as large is eight times as heavy.
    for (kilograms, expected) in kilograms(&physics, &thing).into_iter().zip([8.0, 16.0, 32.0]) {
        assert!((kilograms / expected - 1.0).abs() < 0.01, "{kilograms} kg instead of {expected}");
    }
    let groups = [ARM, HAND, HAT].map(|part| thing.filter(&physics, part).unwrap().group);
    assert_eq!(groups, [7; 3]);
}

#[test]
fn what_falls_takes_its_object_along() {
    let (mut physics, mut thing) = added(&doll(), 1.0, Leader::FirstBody);
    let body = thing.body(&physics, ARM).unwrap();
    let pose = Pose { position: Vec3::new(1100.0, 30.0, -40.0), ..Pose::default() };
    physics.change(body, Change::Pose(pose));
    let moved = thing.update(&mut physics, Times::default());
    assert_eq!((thing.part_of(&physics, body), thing.find(Name::new("hat"))), (Some(ARM), Some(HAT)));
    // The whole thing goes along with its first body, and says so.
    assert_eq!(moved, [Moved { part: ROOT, position: true, rotation: false }]);
    close(thing.parts()[ROOT].place().translation, Vec3::new(1000.0, 30.0, -40.0));
    close(thing.parts()[ARM].world().translation, pose.position);
    // The hat has a body of its own, which nothing has moved.
    close(thing.parts()[HAT].world().translation, Vec3::new(1000.0, 0.0, 200.0));
    assert_eq!(thing.update(&mut physics, Times::default()), []);
}

#[test]
fn what_hangs_on_something_does_not_take_the_whole_thing_along() {
    let mut sign = doll();
    // Its first object has the body that hangs on the post, which is the first body.
    sign.nodes[ARM].tie = Some(Tie { system: 0, body: 1, flags: TieFlags::FOLLOWS });
    sign.nodes[HAND].tie = Some(Tie { system: 0, body: 0, flags: TieFlags::FOLLOWS });
    let (physics, thing) = added(&sign, 1.0, Leader::FirstBody);
    assert!(thing.is_anchored(ARM) && thing.motion(&physics, ARM) == Some(Motion::Dynamic));
    assert_eq!(thing.parts()[ROOT].flags(), TieFlags::empty());
}

#[test]
fn what_the_game_moves_goes_to_its_object() {
    let (mut physics, mut thing) = added(&doll(), 1.0, Leader::Place);
    thing.set_motion_below(&mut physics, ROOT, Motion::Keyframed);
    thing.set_place(ARM, to(100.0, 3.0, 0.0));
    thing.update(&mut physics, Times { step: 0.5, ahead: 0.0 });
    // 3 units in half a second, and the hand hangs on the arm.
    for part in [ARM, HAND] {
        let state = physics.body(thing.body(&physics, part).unwrap()).unwrap();
        close(state.velocity.linear, Vec3::Y * 6.0);
    }
    close(physics.body(thing.body(&physics, HAT).unwrap()).unwrap().velocity.linear, Vec3::ZERO);
    // The same before an update, for animations.
    thing.set_place(ARM, to(100.0, 0.0, 1.0));
    thing.lead(&mut physics, ARM, 0.25);
    close(physics.body(thing.body(&physics, HAND).unwrap()).unwrap().velocity.linear, Vec3::Z * 4.0);

    thing.set_motion(&mut physics, ARM, Motion::Dynamic);
    assert!((thing.mass(&physics, ARM) - 1.0).abs() < 0.01, "it weighs what its mesh says");
}

#[test]
fn what_was_put_somewhere_takes_its_bodies_there() {
    let (mut physics, mut thing) = added(&doll(), 1.0, Leader::Place);
    thing.set_place(ROOT, to(-500.0, 0.0, 0.0));
    thing.update(&mut physics, Times::default());
    close(thing.parts()[ARM].world().translation, Vec3::new(1100.0, 0.0, 0.0));
    thing.jump(&physics, HAND);
    thing.jump(&physics, ARM);
    thing.update(&mut physics, Times::default());
    close(position(&physics, &thing, ARM), Vec3::new(-400.0, 0.0, 0.0));
    close(position(&physics, &thing, HAND), Vec3::new(-350.0, 0.0, 0.0));
    close(position(&physics, &thing, HAT), Vec3::new(1000.0, 0.0, 200.0));
}

#[test]
fn what_never_moved_can_fall_around_its_own_center() {
    let (mut physics, thing) = added(&doll(), 1.0, Leader::Place);
    thing.set_motion(&mut physics, HAT, Motion::Fixed);
    assert_eq!((thing.motion(&physics, HAT), thing.mass(&physics, HAT)), (Some(Motion::Fixed), 0.0));
    thing.set_motion(&mut physics, HAT, Motion::Dynamic);
    let state = physics.body(thing.body(&physics, HAT).unwrap()).unwrap();
    assert!(state.motion == Motion::Dynamic && (state.kilograms - 4.0).abs() < 0.1, "{state:?}");
    close(state.center, Vec3::new(1000.0, 0.0, 200.0));
}

#[test]
fn joined_bodies_weigh_as_much_as_all() {
    let (mut physics, thing) = added(&doll(), 1.0, Leader::Place);
    thing.scale_mass(&mut physics, HAT, 3.0);
    let expect = |physics: &Engine, expected: [f32; 3]| {
        let now = kilograms(physics, &thing);
        assert!(now.iter().zip(expected).all(|(now, kilograms)| (now - kilograms).abs() < 0.1), "{now:?}");
    };
    expect(&physics, [1.0, 2.0, 12.0]);
    let (center, sum) = thing.center_of_mass(&physics, ROOT);
    // (1 * 1100 + 2 * 1150 + 12 * 1000) / 15 and 12 * 200 / 15
    assert!(center.abs_diff_eq(Vec3::new(1026.67, 0.0, 160.0), 1.0) && (sum - 15.0).abs() < 0.1, "{center}, {sum}");

    thing.join(&mut physics, ROOT, JoinedMass::Sum);
    expect(&physics, [15.0, 0.0, 0.0]);
    thing.join(&mut physics, ROOT, JoinedMass::Anew);
    expect(&physics, [7.0, 0.0, 0.0]);
    let [arm, hand, hat] = [ARM, HAND, HAT].map(|part| thing.body(&physics, part).unwrap());
    assert_eq!(connected(&physics, hand).len(), 2);
    assert!(BodyWorld::held_with(&physics, arm).contains(&hat));

    thing.take_apart(&mut physics, ROOT, true);
    expect(&physics, [1.0, 2.0, 4.0]);
}

#[test]
fn the_first_of_joined_bodies_speaks_for_all() {
    let (mut physics, mut thing) = added(&doll(), 1.0, Leader::Place);
    thing.join(&mut physics, ROOT, JoinedMass::Sum);
    // An animation has bent the arm, which the stiff body cannot do.
    thing.set_place(HAND, to(0.0, 50.0, 0.0));
    thing.jump(&physics, ARM);
    thing.update(&mut physics, Times::default());
    close(position(&physics, &thing, ARM), Vec3::new(1100.0, 0.0, 0.0));
    close(position(&physics, &thing, HAND), Vec3::new(1150.0, 0.0, 0.0));
}

#[test]
fn a_part_that_comes_off_keeps_its_own_joints() {
    let (mut physics, mut thing) = added(&doll(), 1.0, Leader::FirstBody);
    assert!(thing.is_anchored(HAND) && thing.hangs(HAT) && !thing.hangs(ARM));
    let old = [ARM, HAND].map(|part| thing.body(&physics, part).unwrap());
    let mut limb = thing.split_off(&mut physics, ARM);
    assert!(old.iter().all(|&body| !BodyWorld::is_there(&physics, body)));
    assert_eq!((thing.tie(ARM), thing.tie(HAND), thing.first_tied(ROOT)), (None, None, Some(HAT)));
    assert_eq!(thing.parts()[ROOT].flags(), TieFlags::empty());
    let hat = thing.body(&physics, HAT).unwrap();
    assert_eq!(connected(&physics, hat), [], "the joint to the arm is gone");

    let names: Vec<_> = limb.parts().iter().map(|part| part.name).collect();
    assert_eq!(names, ["Arm", "Hand"].map(Name::new));
    // The hand hangs on the arm still, but the joint to the hat is gone.
    assert_eq!(limb.systems[0].system.joints.iter().map(|joint| joint.bodies).collect::<Vec<_>>(), [(1, Some(0))]);
    limb.enter(&mut physics, Start::Awake, Leader::Place, 8);
    close(position(&physics, &limb, 1), Vec3::new(1150.0, 0.0, 0.0));
    limb.leave(&mut physics);
    assert_eq!(limb.body(&physics, 0), None);
}

#[test]
fn bodies_can_get_another_object() {
    let mut arrow = Bodies::new(&doll(), 1.0);
    arrow.tie_first_to_root();
    assert_eq!((arrow.tie(ROOT).map(|tie| tie.body), arrow.tie(ARM)), (Some(0), None));
    assert_eq!(arrow.parts()[ARM].place(), &Transform::IDENTITY);

    let (mut physics, mut whole) = added(&doll(), 1.0, Leader::Place);
    let mut blueprint = doll();
    blueprint.nodes[HAT].name = Name::new("Helmet");
    let mut torn = Bodies::new(&blueprint, 1.0);
    let hand = whole.body(&physics, HAND);
    whole.hand_over(&mut physics, &mut torn);
    assert!(whole.first_tied(ROOT).is_none() && torn.body(&physics, HAND) == hand && hand.is_some());
    assert_eq!(torn.tie(HAT), None, "it has another name");
}

/// The bytes of a save, which physics has to read and write.
fn saved_bytes(head: u8, counts: &[u8], numbers: &[f32]) -> Vec<u8> {
    let numbers = numbers.iter().flat_map(|number| number.to_le_bytes());
    [head].into_iter().chain(counts.iter().map(|count| count << 2)).chain(numbers).collect()
}

#[test]
fn saves_have_places_with_the_real_part_first() {
    // All awake, one body, and the first is that of the whole thing.
    let moving = saved_bytes(0b11, &[1], &[1.0, 2.0, 3.0, METER, 0.0, 0.0]);
    let block = Block { layout: 68, contents: moving };
    let saved = SavedBodies::read(&block).unwrap().unwrap();
    let velocity = Velocity { linear: Vec3::new(1.0, 2.0, 3.0), angular: Vec3::X * METER };
    assert_eq!(saved.bodies, [SavedBody { pose: None, state: None, velocity: Some(velocity) }]);
    assert_eq!(saved.write(68), block);

    // One body that came off, and somebody who leans.
    let limb = saved_bytes(0b11_0000, &[1, 1], &[0.5, -0.5, 7.0, 8.0, 9.0, 0.0, 1.0, 0.0, 0.0]);
    let block = Block { layout: 68, contents: limb };
    let mut saved = SavedBodies::read(&block).unwrap().unwrap();
    let pose = Pose { position: Vec3::new(7.0, 8.0, 9.0), rotation: Quat::from_xyzw(1.0, 0.0, 0.0, 0.0) };
    assert_eq!((saved.lean, saved.severed, saved.bodies[0].pose), (Some([0.5, -0.5]), 1, Some(pose)));
    assert_eq!(saved.write(68), block);
    saved.go_along(Vec3::X * 10.0, Vec3::ZERO);
    assert_eq!(saved.bodies[0].pose.unwrap().position, Vec3::new(17.0, 8.0, 9.0));

    let nothing = Block { layout: 68, contents: Vec::new() };
    assert_eq!(SavedBodies::read(&nothing).unwrap(), None);
    let broken = Block { layout: 68, contents: vec![0, 4, 1, 2] };
    assert!(SavedBodies::read(&broken).is_err());
}

#[test]
fn bodies_come_back_from_what_was_saved() {
    let (mut physics, mut thing) = added(&doll(), 1.0, Leader::Place);
    for (part, way) in [(ARM, 11.0), (HAND, 22.0), (HAT, 33.0)] {
        let pose = Pose { position: Vec3::new(1000.0, way, 0.0), ..Pose::default() };
        physics.change(thing.body(&physics, part).unwrap(), Change::Pose(pose));
    }
    thing.update(&mut physics, Times::default());
    thing.set_velocity(&mut physics, HAT, Vec3::Z * 50.0, Velocities::Replace);
    let saved = thing.saved(&physics, None);

    let home = Pose { position: Vec3::X * 1000.0, ..Pose::default() };
    let (mut physics, mut fresh) = added(&doll(), 1.0, Leader::Place);
    assert_eq!(fresh.restore(&mut physics, &saved, home, Owner::Thing), Ok(Vec::new()));
    close(position(&physics, &fresh, HAND), Vec3::new(1000.0, 22.0, 0.0));
    close(fresh.parts()[HAT].world().translation, Vec3::new(1000.0, 33.0, 0.0));
    close(physics.body(fresh.body(&physics, HAT).unwrap()).unwrap().velocity.linear, Vec3::Z * 50.0);

    // Animations move somebody who walks around, whatever the save says.
    let (mut physics, mut somebody) = added(&doll(), 1.0, Leader::Place);
    assert_eq!(somebody.restore(&mut physics, &saved, home, Owner::Somebody), Ok(Vec::new()));
    assert_eq!(somebody.motion(&physics, ARM), Some(Motion::Keyframed));

    // The hat came off when this was saved, and is not in the mesh now.
    let mut blueprint = doll();
    blueprint.nodes.pop();
    let (mut physics, mut torn) = added(&blueprint, 1.0, Leader::Place);
    let without = SavedBodies { severed: 1, ..saved.clone() };
    assert_eq!(torn.restore(&mut physics, &without, home, Owner::Somebody), Ok(vec![saved.bodies[2]]));
    let other = OtherBodies { saved: 3, now: 2 };
    assert_eq!(torn.restore(&mut physics, &saved, home, Owner::Thing), Err(other));
}

#[test]
fn limbs_that_came_off_are_the_last_in_a_save_and_fall() {
    let mut blueprint = doll();
    // The arm and its hand hang on the object for limbs.
    blueprint.nodes[ROOT].name = Name::new("Somebody");
    let limbs =
        Node { name: Name::new("Severed Limbs"), block: 0, parent: Some(0), place: Transform::IDENTITY, tie: None };
    blueprint.nodes.insert(1, limbs);
    blueprint.nodes[2].parent = Some(1);
    blueprint.nodes[3].parent = Some(2);
    let (mut physics, mut thing) = added(&blueprint, 1.0, Leader::Place);
    let saved = thing.saved(&physics, None);
    assert_eq!((saved.severed, saved.bodies.len()), (2, 3));
    close(saved.bodies[0].pose.unwrap().position, Vec3::new(1000.0, 0.0, 200.0));
    let home = Pose { position: Vec3::X * 1000.0, ..Pose::default() };
    assert_eq!(thing.restore(&mut physics, &saved, home, Owner::Somebody), Ok(Vec::new()));
    let motions = [2, 3, 4].map(|part| thing.motion(&physics, part).unwrap());
    assert_eq!(motions, [Motion::Dynamic, Motion::Dynamic, Motion::Keyframed]);
}

#[test]
fn nothing_collides_any_more_without_bodies() {
    let (mut physics, mut thing) = added(&doll(), 1.0, Leader::FirstBody);
    let bodies = thing.bodies_below(&physics, ROOT);
    assert_eq!(bodies.len(), 3);
    thing.forget_bodies(&mut physics);
    assert!(bodies.iter().all(|&body| physics.body(body).is_none()) && thing.first_tied(ROOT).is_none());
    assert!(thing.parts().iter().all(|part| part.flags().is_empty()));
}

#[test]
fn what_is_too_fast_is_there_at_once() {
    let (mut physics, mut thing) = added(&doll(), 1.0, Leader::Place);
    thing.set_motion_below(&mut physics, ROOT, Motion::Keyframed);
    let top = physics.top_speed(thing.body(&physics, ARM).unwrap()).unwrap();
    // Half a turn in the time for a third of it, and a way that takes three times as long.
    let turned = Transform { rotation: glam::Mat3::from_rotation_z(3.0), ..to(100.0, 0.0, 0.0) };
    let far = to(0.0, 0.0, 200.0 + top.linear);
    for (part, place, seconds) in [(ARM, turned, 1.0 / top.angular), (HAT, far, 1.0 / 3.0)] {
        let body = thing.body(&physics, part).unwrap();
        thing.set_place(part, place);
        thing.update(&mut physics, Times { step: seconds, ahead: 0.0 });
        let state = physics.body(body).unwrap();
        assert!(state.velocity.angular.length() < 1e-3 && state.velocity.linear.length() < 1e-3, "{state:?}");
        let world = thing.parts()[part].world();
        assert!(state.pose.position.abs_diff_eq(world.translation, 0.5), "{state:?}");
        assert!(state.pose.rotation.dot(Quat::from_mat3(&world.rotation)).abs() > 0.999, "{state:?}");
    }
}
