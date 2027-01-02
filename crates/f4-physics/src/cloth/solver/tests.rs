//! Made-up cloth of a few particles, with results worked out by hand.

use std::{f32::consts::FRAC_PI_2, sync::Arc};

use glam::{Affine3A, Vec3};

use super::{
    super::{
        Buffer, Cloth, Fabric, Rule,
        fabric::{
            Bend, BendLink, BonePlane, Carrier, Collider, ColliderShape, CompressibleLink, Link, Particle, Range,
            Share, Solve, Triangle, Volume, VolumePoint,
        },
    },
    Moment, Wind,
};
use crate::body::Pose;

const FREE: Particle = Particle { mass: 1.0, radius: 0.5, friction: 0.0, stopped_by: 1 };
const HEAVY: Particle = Particle { mass: 3.0, ..FREE };
const HELD: Particle = Particle { mass: 0.0, ..FREE };

fn cloth(particles: &[(Particle, Vec3)], rules: Vec<Rule>, rest: Fabric) -> Cloth {
    let (particles, rest_places) = particles.iter().copied().unzip();
    Cloth::new(Arc::new(Fabric { particles, rest: rest_places, rules, ..rest }), &Pose::default())
}

/// Where particles are after a rule was applied once to them, at rest before.
fn after(rule: Rule, particles: &[(Particle, Vec3)]) -> Vec<Vec3> {
    let mut cloth = cloth(particles, vec![rule], Fabric::default());
    cloth.apply_rule(0, 1.0, false, &[Affine3A::IDENTITY]);
    cloth.particles.positions
}

fn near(one: Vec3, other: Vec3) {
    assert!(one.distance(other) < 1e-5, "{one} and not {other}");
}

fn x(x: f32) -> Vec3 {
    Vec3::X * x
}

#[test]
fn particles_fall_and_lose_speed() {
    let gravity = Vec3::Z * -10.0;
    let fabric = Fabric { gravity, damping: 0.75, ..Fabric::default() };
    let mut cloth = cloth(&[(FREE, Vec3::ZERO), (HELD, Vec3::ZERO)], Vec::new(), fabric);
    cloth.previous[0] = x(-2.0);
    // A quarter of the speed is left after a second, so half of it after half a second.
    cloth.advance(0.5, &[]);
    near(cloth.particles.positions[0], Vec3::new(1.0, 0.0, -2.5));
    assert_eq!(cloth.previous[0], Vec3::ZERO);
    assert_eq!(cloth.particles.positions[1], Vec3::ZERO);
}

#[test]
fn wind_pushes_what_faces_it() {
    let mut cloth =
        cloth(&[(FREE, Vec3::ZERO), (FREE, Vec3::ZERO), (HEAVY, Vec3::ZERO)], Vec::new(), Fabric::default());
    cloth.particles.normals = vec![Vec3::X, Vec3::Y, -Vec3::X];
    let wind = Wind { direction: Vec3::X, speeds: [7.0, 7.0], drag: 10.0, ..Wind::default() };
    assert_eq!(wind.velocity(), x(7.0));
    // All of the cloth weighs 5, so that it gets 7 * 10 / 5 faster in a second.
    cloth.advance(1.0, &[wind]);
    assert_eq!(cloth.particles.positions, [x(14.0), Vec3::ZERO, x(14.0)]);
}

#[test]
fn wind_comes_in_gusts() {
    let wind = Wind { direction: Vec3::Y, speeds: [0.0, 2.0], frequency: 1.0, ..Wind::default() };
    // The sine and cosine are 0 and 1 here, and then the other way round: 0 + 2, and 0 - 2, after adding 1.
    near(wind.velocity(), Vec3::Y * 3.0);
    near(Wind { time: FRAC_PI_2, ..wind }.velocity(), Vec3::Y * -1.0);
}

#[test]
fn links_move_light_particles_more() {
    let link = Link { particles: [0, 1], length: 2.0, stiffness: 0.5 };
    let places = after(Rule::Links(vec![link]), &[(FREE, Vec3::ZERO), (HEAVY, x(8.0))]);
    // Half of the 6 units too much, for a mass of 1 and of 3.
    near(places[0], x(3.0));
    near(places[1], x(7.0));
    let places = after(Rule::Links(vec![link]), &[(HELD, Vec3::ZERO), (FREE, x(1.0))]);
    assert_eq!(places, [Vec3::ZERO, x(1.5)]);
    // Nobody knows in which direction to push.
    let places = after(Rule::Links(vec![link]), &[(FREE, Vec3::X), (FREE, Vec3::X)]);
    assert_eq!(places, [Vec3::X; 2]);
}

#[test]
fn stretched_links_move_only_the_second_particle() {
    let rule = || Rule::StretchLinks(vec![Link { particles: [0, 1], length: 2.0, stiffness: 0.5 }]);
    assert_eq!(after(rule(), &[(FREE, Vec3::ZERO), (HEAVY, x(8.0))]), [Vec3::ZERO, x(5.0)]);
    assert_eq!(after(rule(), &[(FREE, Vec3::ZERO), (HEAVY, x(1.0))]), [Vec3::ZERO, x(1.0)]);
}

#[test]
fn bend_links_leave_some_room() {
    let link = BendLink { particles: [0, 1], shortest: 2.0, longest: 4.0, push: 0.25, pull: 0.5 };
    let second = |place| after(Rule::BendLinks(vec![link]), &[(HELD, Vec3::ZERO), (FREE, x(place))])[1];
    assert_eq!([1.0, 3.0, 8.0].map(second), [x(1.25), x(3.0), x(6.0)]);
}

#[test]
fn compressible_links_leave_some_room() {
    let link = CompressibleLink { particles: [0, 1], length: 4.0, shortest: 2.0, stiffness: 0.5 };
    let second = |place| after(Rule::CompressibleLinks(vec![link]), &[(HELD, Vec3::ZERO), (FREE, x(place))])[1];
    assert_eq!([1.0, 3.0, 8.0].map(second), [x(1.5), x(3.0), x(6.0)]);
}

#[test]
fn bends_go_back_to_their_angle() {
    let corners = [(FREE, x(1.0)), (FREE, x(-1.0)), (HELD, Vec3::ZERO), (HELD, Vec3::Y * 2.0)];
    let bend = |rest| Bend { particles: [0, 1, 2, 3], weights: [0.5, 0.5, -1.0, 0.0], stiffness: -1.0, rest };
    // Flat cloth stays flat if nothing else is wanted.
    assert_eq!(after(Rule::Bends { bends: vec![bend(0.0)], has_rest: false }, &corners), corners.map(|(_, at)| at));
    // Both triangles have a normal of length 2, down along z, and the square of their side is 4.
    let places = after(Rule::Bends { bends: vec![bend(0.1)], has_rest: true }, &corners);
    near(places[0], Vec3::new(1.0, 0.0, 0.05));
    near(places[1], Vec3::new(-1.0, 0.0, 0.05));
    assert_eq!(places[2..], [Vec3::ZERO, Vec3::Y * 2.0]);
}

/// A cloth whose only particle has to stay near a vertex in the middle that faces up.
fn ranged(has_normals: bool, place: Vec3) -> Cloth {
    let range = Range { particle: 0, vertex: 0, distance: 5.0, along_normal: [-1.0, 2.0] };
    let rule = Rule::Ranges { skin: Buffer::Scratch(0), ranges: vec![range], stiffness: 0.5, has_normals };
    let mut cloth = cloth(&[(FREE, place)], vec![rule], Fabric { scratch: vec![1], ..Fabric::default() });
    cloth.vertices_mut(Buffer::Scratch(0)).normals[0] = Vec3::Z;
    cloth
}

#[test]
fn ranges_pull_particles_back() {
    let after = |has_normals, place| {
        let mut cloth = ranged(has_normals, place);
        cloth.apply_rule(0, 1.0, false, &[]);
        cloth.particles.positions[0]
    };
    near(after(false, x(9.0)), x(7.0));
    near(after(false, Vec3::Z * 4.0), Vec3::Z * 4.0);
    // The distance along the normal is exact, however stiff the rule is.
    near(after(true, Vec3::Z * 4.0), Vec3::Z * 2.0);
    near(after(true, Vec3::new(3.0, 0.0, -4.0)), Vec3::new(3.0, 0.0, -1.0));
}

#[test]
fn ranges_can_keep_the_speed() {
    for (keeps_speed, previous) in [(true, x(6.0)), (false, x(8.0))] {
        let mut cloth = ranged(false, x(9.0));
        cloth.previous[0] = x(8.0);
        cloth.apply_rule(0, 1.0, keeps_speed, &[]);
        near(cloth.particles.positions[0], x(7.0));
        near(cloth.previous[0], previous);
    }
}

#[test]
fn planes_push_particles_up() {
    let plane = BonePlane { particle: 0, bone: 0, normal: Vec3::Z, offset: -1.0, stiffness: 0.5 };
    let place = |height| after(Rule::Planes(vec![plane]), &[(FREE, Vec3::Z * height)])[0];
    assert_eq!([-1.0, 2.0].map(place), [Vec3::ZERO, Vec3::Z * 2.0]);
}

#[test]
fn volumes_keep_their_form() {
    let corners = [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z];
    let points = |weight| (0..).zip(corners).map(|(particle, place)| VolumePoint { particle, place, weight }).collect();
    let volume = Volume { frame: points(1.0 / 6.0), moved: points(1.0) };
    // It was moved, turned by a quarter around z, and made longer. Only the last is taken back.
    let particles = corners.map(|corner| {
        let turned = Vec3::new(-corner.y, corner.x * 1.5, corner.z);
        (FREE, turned + Vec3::ONE * 5.0)
    });
    let places = after(Rule::Volume(volume), &particles);
    for (place, corner) in places.into_iter().zip(corners) {
        near(place, Vec3::new(-corner.y, corner.x, corner.z) + Vec3::ONE * 5.0);
    }
}

/// Where a particle with a radius of 0.5 goes that is inside of a collider.
fn pushed_out(shape: ColliderShape, place: Vec3) -> Vec3 {
    let collider = Collider { shape, rest: Affine3A::IDENTITY, bone: None };
    let fabric = Fabric { colliders: vec![collider], ..Fabric::default() };
    let mut cloth = cloth(&[(FREE, place)], Vec::new(), fabric);
    cloth.collide(1.0);
    cloth.particles.positions[0]
}

#[test]
fn particles_stay_out_of_capsules() {
    let capsule = ColliderShape::Capsule { ends: [Vec3::ZERO, x(4.0)], radius: 1.0 };
    near(pushed_out(capsule, Vec3::new(2.0, 1.0, 0.0)), Vec3::new(2.0, 1.5, 0.0));
    near(pushed_out(capsule, x(-0.25)), x(-1.5));
    near(pushed_out(capsule, x(5.0)), x(5.5));
    near(pushed_out(capsule, Vec3::new(2.0, 2.0, 0.0)), Vec3::new(2.0, 2.0, 0.0));
    let ball = ColliderShape::Capsule { ends: [Vec3::ZERO; 2], radius: 1.0 };
    near(pushed_out(ball, Vec3::Y * 0.5), Vec3::Y * 1.5);
}

#[test]
fn particles_stay_out_of_cones() {
    // The side leans by a sine of 0.6, so its normal is (-0.6, 0.8).
    let tapered = ColliderShape::Tapered { ends: [Vec3::ZERO, x(5.0)], radii: [1.0, 4.0] };
    let normal = Vec3::new(-0.6, 0.8, 0.0);
    near(pushed_out(tapered, x(2.0) + normal * 1.5), x(2.0) + normal * 2.7);
    near(pushed_out(tapered, x(-1.0)), x(-1.5));
    near(pushed_out(tapered, x(9.0)), x(9.5));
    // The small ball is in the large one.
    let hidden = ColliderShape::Tapered { ends: [Vec3::ZERO, x(1.0)], radii: [1.0, 4.0] };
    near(pushed_out(hidden, x(-2.0)), x(-3.5));
}

#[test]
fn particles_stick_to_moving_colliders() {
    let ball = ColliderShape::Capsule { ends: [Vec3::ZERO; 2], radius: 1.0 };
    let collider = Collider { shape: ball, rest: Affine3A::IDENTITY, bone: None };
    let fabric = Fabric { colliders: vec![collider], ..Fabric::default() };
    let rough = Particle { friction: 0.5, ..FREE };
    let untouched = Particle { stopped_by: 0b10, ..FREE };
    let mut cloth = cloth(&[(rough, Vec3::Y), (untouched, Vec3::Y)], Vec::new(), fabric);
    cloth.colliders[0].velocity.linear = x(4.0);
    cloth.colliders[0].velocity.angular = Vec3::Z * 2.0;
    cloth.collide(1.0);
    near(cloth.particles.positions[0], Vec3::Y * 1.5);
    // The point below moves by 4 - 2, so the particle slid back by 2. Half of that is left.
    near(cloth.previous[0], Vec3::new(-1.0, 1.0, 0.0));
    assert_eq!(cloth.particles.positions[1], Vec3::Y);
}

#[test]
fn many_colliders_share_the_last_bit() {
    // Each is a ball at a place of its own, and each particle is in one of them.
    let middle = |number: usize| Vec3::Y * (number as f32 * 10.0);
    let ball = |number| ColliderShape::Capsule { ends: [middle(number); 2], radius: 1.0 };
    let colliders = (0..33).map(|number| Collider { shape: ball(number), rest: Affine3A::IDENTITY, bone: None });
    let fabric = Fabric { colliders: colliders.collect(), ..Fabric::default() };
    let only = |bit: u32, number| (Particle { stopped_by: 1 << bit, ..FREE }, middle(number) + Vec3::X);
    let particles = [only(5, 5), only(4, 5), only(30, 30), only(30, 32), only(31, 32)];
    let mut cloth = cloth(&particles, Vec::new(), fabric);
    cloth.collide(1.0);
    let moved = cloth.particles.positions.iter().map(|position| position.x > 1.0);
    assert!(moved.eq([true, false, true, true, false]));
}

#[test]
fn colliders_get_to_their_bones_in_a_step() {
    let collider = Collider {
        shape: ColliderShape::Capsule { ends: [Vec3::ZERO; 2], radius: 1.0 },
        rest: Affine3A::IDENTITY,
        bone: Some((0, Affine3A::from_translation(Vec3::X))),
    };
    let mut cloth = cloth(&[], Vec::new(), Fabric { colliders: vec![collider], ..Fabric::default() });
    let bone = Affine3A::from_rotation_z(FRAC_PI_2);
    cloth.fall(&Moment { bones: &[bone], seconds: 0.5, winds: &[] }, 3, &[]);
    let moving = cloth.colliders[0];
    near(moving.place.translation.into(), Vec3::Y);
    near(moving.place.transform_vector3(Vec3::X), Vec3::Y);
    near(moving.velocity.linear, Vec3::Y * 2.0);
    near(moving.velocity.angular, Vec3::Z * std::f32::consts::PI);
}

#[test]
fn a_bone_passes_a_part_of_its_way_on() {
    let moves = Some(Share { speeds: [1.0, 5.0], parts: [0.0, 1.0] });
    let carrier = Carrier { bone: 0, moves, turns: None };
    let after = |way| {
        let mut cloth = cloth(&[(FREE, Vec3::Y), (HELD, Vec3::Y)], Vec::new(), Fabric::default());
        cloth.previous[0] = Vec3::ZERO;
        cloth.carry(&carrier, Affine3A::from_translation(x(way)), 1.0);
        assert_eq!(cloth.particles.positions[1], Vec3::Y);
        near(cloth.particles.positions[0] - cloth.previous[0], Vec3::Y);
        cloth.particles.positions[0].x
    };
    // All of it at 5 units in a second and more, half of it at 3, and nothing below 1.
    assert_eq!([0.5, 3.0, 8.0].map(after), [0.0, 1.5, 8.0]);
}

#[test]
fn a_bone_passes_a_part_of_its_turn_on() {
    let turns = Some(Share { speeds: [0.0, 180.0], parts: [0.0, 1.0] });
    let carrier = Carrier { bone: 0, moves: None, turns };
    let mut cloth = cloth(&[(FREE, Vec3::X)], Vec::new(), Fabric::default());
    // Half of a quarter turn, as 90 degrees in a second are half of the higher speed.
    cloth.carry(&carrier, Affine3A::from_rotation_z(FRAC_PI_2), 1.0);
    near(cloth.particles.positions[0], Vec3::new(0.5, 0.5, 0.0) * 2.0_f32.sqrt());
}

#[test]
fn flipped_triangles_face_the_other_way_and_count_more() {
    let places = [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z];
    let triangles =
        vec![Triangle { corners: [0, 1, 2], is_flipped: false }, Triangle { corners: [0, 2, 3], is_flipped: true }];
    let mut cloth = cloth(&places.map(|place| (FREE, place)), Vec::new(), Fabric { triangles, ..Fabric::default() });
    cloth.face_triangles();
    // The first faces up, and the second along x with a length of -3.
    let both = Vec3::new(-3.0, 0.0, 1.0) / 10.0_f32.sqrt();
    for (normal, wanted) in cloth.particles.normals.into_iter().zip([both, Vec3::Z, both, -Vec3::X]) {
        near(normal, wanted);
    }
}

#[test]
fn held_particles_reach_their_places_over_all_parts() {
    let link = Link { particles: [0, 1], length: 1.0, stiffness: 1.0 };
    let order = [Solve::Rule(0)];
    let mut cloth = cloth(
        &[(HELD, Vec3::ZERO), (FREE, x(1.0))],
        vec![Rule::StretchLinks(vec![link])],
        Fabric { damping: 1.0, ..Fabric::default() },
    );
    cloth.particles.positions[0] = x(-4.0);
    cloth.fall(&Moment { bones: &[], seconds: 1.0, winds: &[] }, 2, &order);
    assert_eq!(cloth.particles.positions[0], x(-4.0));
    assert_eq!(cloth.previous[0], x(-4.0));
    // With two parts each takes 2 to the power of -1.725 of what is too long: 0.3025 of 2, then of 2 + 1.395.
    near(cloth.particles.positions[1], x(1.0 - 0.604_997 - 1.026_988));
}
