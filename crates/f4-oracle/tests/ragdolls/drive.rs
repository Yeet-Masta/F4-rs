//! What the bodies of a ragdoll do for an animation, and what the animation takes over from them.

use f4_animation::{
    Placement, Pose,
    graph::{Follow, PlaceMode, Power, RagdollControls, Shares},
};
use f4_core::random::Random;
use f4_oracle::game::game;
use f4_physics::{Change, METER, Velocity};
use glam::{Quat, Vec3};

use crate::{
    files,
    people::Person,
    twins::{self, Twins},
};

fn any_vector(random: &mut Random) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|_| random.signed_unit()))
}

fn any_turn(random: &mut Random, most: f32) -> Quat {
    Quat::from_scaled_axis(any_vector(random) * most)
}

/// The pose at rest, with each bone turned a little.
fn any_pose(person: &Person, random: &mut Random, most: f32) -> Pose {
    let mut pose = person.project.skeleton().rest_pose();
    for bone in &mut pose.bones {
        bone.rotation = (bone.rotation * any_turn(random, most)).normalize();
    }
    pose
}

fn any_place(random: &mut Random) -> Placement {
    Placement { translation: any_vector(random) * 100.0, rotation: any_turn(random, 3.0), scale: Vec3::ONE }
}

/// One of two things for some of the bones, or for all.
fn any_shares<T: Copy>(random: &mut Random, count: usize, items: [T; 2]) -> Shares<T> {
    let takes_all = random.below(2) == 0;
    let bones = (0..count).map(|_| {
        let choice = random.below(if takes_all { 2 } else { 3 }) as usize;
        items.get(choice).copied()
    });
    Shares { part: 1.0, bones: bones.collect() }
}

fn any_power(random: &mut Random) -> Power {
    Power {
        torque: if random.below(4) == 0 { 0.0 } else { random.between(5.0, 800.0) },
        stiffness: random.between(0.2, 0.9),
        damping: random.between(0.5, 1.0),
        speed_by_distance: random.between(1.0, 5.0),
        least_speed: random.between(0.1, 1.0),
    }
}

fn any_follow(random: &mut Random) -> Follow {
    let mut pair = |one, two| [random.between(0.1, one), random.between(0.1, two)];
    let (position_speed, snap_speed, snap_distance) = (pair(3.0, 4.0), pair(1.0, 1.0), pair(0.2, 0.3));
    Follow {
        by_parent: random.unit(),
        damping: random.unit() * 0.5,
        acceleration: random.unit(),
        velocity: random.unit(),
        position: random.unit(),
        position_speed,
        snap: if random.below(3) == 0 { 0.0 } else { random.unit() },
        snap_speed,
        snap_distance,
    }
}

/// How far apart both worlds are, in the speeds of bodies in meters and radians a second.
fn apart(twins: &Twins) -> f32 {
    let bodies = twins.bodies();
    let apart = bodies.iter().map(|&body| {
        let [ours, theirs] = twins.states(body);
        ours.velocity.distance(theirs.velocity).max(ours.spin.distance(theirs.spin))
    });
    apart.fold(0.0, f32::max)
}

#[test]
#[ignore = "needs the game's files"]
fn scratch() {
    let mut game = game();
    let mut random = Random::new(7);
    for found in files::all() {
        let Some(mut person) = Person::load(&mut game, found) else { continue };
        let count = person.ragdoll.skeleton().bones().len();
        let mut line = format!("{} {count}:", person.path);
        for kind in 0..4 {
            let (mut worst_drive, mut worst_step, mut worst_pose, mut worst_place) = (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
            for _ in 0..6 {
                let (pose, place) = (any_pose(&person, &mut random, 0.3), any_place(&mut random));
                let near = any_pose(&person, &mut random, 0.1);
                person.put(&near, place);
                for body in person.twins.bodies() {
                    person.twins.set_speed(body, any_vector(&mut random) * 0.5, any_vector(&mut random) * 0.5);
                }
                person.twins.follow();
                let mut controls = RagdollControls {
                    place: [None, Some(PlaceMode::Root), Some(PlaceMode::Matched(Some([0, 1, 2]))), Some(PlaceMode::Kept)][random.below(4) as usize],
                    animation: (random.below(2) == 0).then(|| random.unit()),
                    ..RagdollControls::default()
                };
                match kind {
                    0 => {
                        controls.powered = Some(Shares { part: 1.0, bones: vec![Some(Power::default()); count] });
                        controls.held = Some((1.0, vec![1.0; count]));
                    }
                    1 => controls.powered = Some(Shares { part: 1.0, bones: vec![Some(any_power(&mut random)); count] }),
                    2 => controls.followed = Some(Shares { part: 1.0, bones: vec![Some(any_follow(&mut random)); count] }),
                    _ => {
                        controls.powered = (random.below(3) > 0).then(|| { let power = any_power(&mut random); any_shares(&mut random, count, [power, Power { torque: 0.0, ..power }]) });
                        controls.followed = (random.below(3) > 0).then(|| { let items = [any_follow(&mut random), any_follow(&mut random)]; any_shares(&mut random, count, items) });
                    }
                }
                person.drive(&controls, &pose, place);
                worst_drive = worst_drive.max(apart(&person.twins));
                person.twins.step();
                let step = apart(&person.twins);
                if kind == 1 && std::env::var("SHOW").is_ok() { println!("   {} {step:.5} {:?}", person.path, controls.powered.as_ref().unwrap().bones[0]); 
                    for (i, &body) in person.twins.bodies().iter().enumerate() { let [a, b] = person.twins.states(body); if a.spin.distance(b.spin) > 0.01 { println!("      {i} {:?} {:?}", a.spin - b.spin, a.velocity - b.velocity); } } }
                worst_step = worst_step.max(step);
                person.twins.follow();
                let [ours, theirs] = person.take_over(&controls, &pose, place);
                for (one, other) in ours.0.iter().zip(&theirs.0) {
                    worst_pose = worst_pose.max(one.translation.distance(other.translation)).max(one.rotation.dot(other.rotation).abs().mul_add(-1.0, 1.0));
                }
                worst_place = worst_place.max(ours.1.translation.distance(theirs.1.translation)).max(1.0 - ours.1.rotation.dot(theirs.1.rotation).abs());
            }
            line += &format!("  [{worst_drive:.5} {worst_step:.5} {worst_pose:.5} {worst_place:.5}]");
        }
        println!("{line}");
    }
    let _ = (METER, Velocity::default(), Change::Wake);
    let _ = twins::SECONDS;
}

#[test]
#[ignore = "needs the game's files"]
fn scratch_mixed() {
    let mut game = game();
    let found = files::all().iter().find(|f| f.path.contains(r"actors\character\")).unwrap();
    let count = 18;
    for seed in 0..5 {
        let mut random = Random::new(seed);
        let mut person = Person::load(&mut game, found).unwrap();
        for kind in 0..6 {
            let pose = any_pose(&person, &mut random, 0.1);
            person.put(&pose, Placement::IDENTITY);
            for body in person.twins.bodies() { person.twins.set_speed(body, Vec3::ZERO, Vec3::ZERO); }
            person.twins.follow();
            let power = any_power(&mut random);
            let powered = (random.below(3) > 0).then(|| any_shares(&mut random, count, [power, Power { torque: 0.0, ..power }]));
            let items = [any_follow(&mut random), any_follow(&mut random)];
            let followed = (random.below(3) > 0).then(|| any_shares(&mut random, count, items));
            let controls = RagdollControls { powered, followed, ..RagdollControls::default() };
            let orders = person.drive(&controls, &pose, Placement::IDENTITY);
            let drive = apart(&person.twins);
            person.twins.step();
            println!("-- {seed} {kind} {} {} held {:?} drive {drive:.4} step {:.4}", controls.powered.is_some(), controls.followed.is_some(), orders.map(|o| o.held.iter().enumerate().filter(|h| *h.1).map(|h| h.0).collect::<Vec<_>>()), apart(&person.twins));
            for (i, &body) in person.twins.bodies().iter().enumerate() { let [a, b] = person.twins.states(body); let d = a.spin.distance(b.spin).max(a.velocity.distance(b.velocity)); if d > 0.1 { println!("      {i} v {:?} {:?} s {:?} {:?}", a.velocity, b.velocity, a.spin, b.spin); } }
        }
    }
}
