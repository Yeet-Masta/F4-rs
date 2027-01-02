//! Things that fall, lie on each other, roll and slide for 300 steps in both worlds.

use std::time::{Duration, Instant};

use f4_core::random::Random;
use f4_oracle::game::game;
use f4_physics::Shape;
use glam::{Quat, Vec3};

use crate::{
    both::{Both, Kind, any_turn, any_vector, samples},
    floors::{add, block, on_floor},
    theirs,
    worlds::{self, State},
};

const STEPS: usize = 300;

/// What became of some bodies in both worlds.
#[derive(Debug)]
struct Course {
    /// The first step after which something is a hundredth of a meter away from where it is in the other world.
    parts: Option<usize>,
    /// How far the two are apart in the end, in meters.
    apart: f32,
    /// How things are in the end in both.
    ends: Vec<[State; 2]>,
}

/// Lets time pass in both worlds, in which the first body never moves.
fn run(both: &mut Both, count: usize) -> Course {
    let mut course = Course { parts: None, apart: 0.0, ends: Vec::new() };
    for step in 1..=STEPS {
        worlds::step(both);
        course.ends = (1..=count).map(|index| worlds::states(both, both.body(index))).collect();
        course.apart = course.ends.iter().map(|[one, other]| one.center.distance(other.center)).fold(0.0, f32::max);
        if course.apart > 0.01 && course.parts.is_none() {
            course.parts = Some(step);
        }
    }
    println!("they part after {:?} steps, and are {} meters apart in the end", course.parts, course.apart);
    course
}

/// Whether something lies still in both worlds.
fn lies(ends: &[State; 2]) -> bool {
    ends.iter().all(|end| end.velocity.length() < 1e-2 && end.spin.length() < 1e-2)
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn a_block_falls_and_comes_to_lie() {
    let game = game();
    let [floors, movers] = [Kind::Mesh, Kind::Solid].map(|kind| samples(&game, 29, kind));
    let (block, size) = block(&movers);
    let mut both = on_floor(&game, &floors, 0.0);
    let tilted = Quat::from_rotation_x(0.3) * Quat::from_rotation_y(0.2);
    add(&mut both, block, Vec3::Z * 1.5, tilted);
    let course = run(&mut both, 1);
    assert_eq!(course.parts, None);
    let [ours, _] = course.ends[0];
    // It lies flat, and does not sink into the floor.
    assert!(lies(&course.ends[0]) && (ours.center.z - size.z * 0.5).abs() < 0.001, "{course:?}");
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn ten_blocks_lie_on_each_other() {
    let game = game();
    let [floors, movers] = [Kind::Mesh, Kind::Solid].map(|kind| samples(&game, 29, kind));
    let (block, size) = block(&movers);
    let mut both = on_floor(&game, &floors, 0.0);
    for index in 0..10 {
        let aside = Vec3::new((index % 3) as f32 * 0.02, (index % 2) as f32 * 0.03, 0.0);
        let height = 0.2 + size.z * 0.5 + index as f32 * (size.z + 0.05);
        add(&mut both, block, aside + Vec3::Z * height, Quat::IDENTITY);
    }
    let course = run(&mut both, 10);
    // All points of a level block are equally deep, so that rounding decides which of them push, and both worlds part soon.
    // But in both, the blocks lie where they fell.
    assert!(course.parts.is_none_or(|step| step > 15), "{course:?}");
    assert!(course.apart < 0.1 && course.ends.iter().all(lies), "{course:?}");
    for (index, ends) in course.ends.iter().enumerate() {
        let height = (index as f32 + 0.5) * size.z;
        assert!(ends.iter().all(|end| (end.center.z - height).abs() < 0.05), "{index} {ends:?}");
    }
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn a_ball_rolls_down_a_slope() {
    let game = game();
    let [floors, movers] = [Kind::Mesh, Kind::Solid].map(|kind| samples(&game, 29, kind));
    let ball = movers.iter().find(|sample| matches!(*sample.ours.bodies[0].shape, Shape::Sphere { .. })).unwrap();
    let mut both = on_floor(&game, &floors, 0.2);
    add(&mut both, ball, Vec3::Z * 0.4, Quat::IDENTITY);
    let course = run(&mut both, 1);
    // After 7.8 meters it rolls over the edge of the floor, and the last digits of its friction decide how it leaves it.
    assert!(course.parts.is_none_or(|step| step > 230) && course.apart < 0.1, "{course:?}");
    let [ours, _] = course.ends[0];
    assert!(ours.center.y < -5.0 && ours.spin.length() > 5.0, "{course:?}");
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn a_block_slides_until_it_stops() {
    let game = game();
    let [floors, movers] = [Kind::Mesh, Kind::Solid].map(|kind| samples(&game, 29, kind));
    let (block, size) = block(&movers);
    let mut both = on_floor(&game, &floors, 0.0);
    add(&mut both, block, Vec3::Z * (size.z * 0.5 + 0.02), Quat::IDENTITY);
    both.set_speed(1, Vec3::new(3.0, 1.0, 0.0), Vec3::ZERO);
    let course = run(&mut both, 1);
    assert_eq!(course.parts, None);
    // With a friction of 0.5, 10 / (2 * 0.5 * 9.81) meters are 1.02.
    let [ours, _] = course.ends[0];
    let way = ours.center.truncate().length();
    assert!(lies(&course.ends[0]) && (way - 1.02).abs() < 0.05, "{way} {course:?}");
}

/// How long the game and our engine take for a step, in microseconds. Only a release build says much.
#[test]
#[ignore = "needs the game's executable and its archives"]
fn steps_take_about_as_long() {
    /// Steps until most things have come down, and those that are measured.
    const BEFORE: usize = if cfg!(debug_assertions) { 2 } else { 60 };
    const MEASURED: usize = if cfg!(debug_assertions) { 3 } else { 60 };

    let game = game();
    let [floors, movers] = [Kind::Mesh, Kind::Solid].map(|kind| samples(&game, 61, kind));
    for count in [50, 500] {
        let mut random = Random::new(3);
        let mut both = on_floor(&game, &floors, 0.0);
        for _ in 0..count {
            let sample = &movers[random.below(movers.len() as u32) as usize];
            let spread = (count as f32 / 50.0).cbrt();
            let place = any_vector(&mut random) * spread + Vec3::Z * (spread + 0.5);
            add(&mut both, sample, place, any_turn(&mut random));
        }
        let mut times = [Duration::ZERO; 4];
        let (mut pushes, mut contacts) = (0, 0);
        for step in 0..BEFORE + MEASURED {
            let start = Instant::now();
            both.ours.begin_step(theirs::SECONDS, &mut Vec::new());
            let found = start.elapsed();
            contacts += if step < BEFORE { 0 } else { both.ours.contacts().found().len() };
            both.ours.solve(&mut ());
            both.ours.finish();
            let ours = [found, start.elapsed() - found];
            let start = Instant::now();
            let collided = theirs::collide(&mut both.theirs);
            let found = start.elapsed();
            theirs::solve(&mut both.theirs, collided);
            let theirs = [found, start.elapsed() - found];
            if step >= BEFORE {
                pushes += both.ours.pushes().len();
                for (time, more) in times.iter_mut().zip([ours[0], theirs[0], ours[1], theirs[1]]) {
                    *time += more;
                }
            }
        }
        let [ours, theirs, our_solver, their_solver] = times.map(|time| time.as_micros() / MEASURED as u128);
        let [contacts, pushes] = [contacts, pushes].map(|all| all / MEASURED);
        println!(
            "{count} bodies, {contacts} contacts of which {pushes} push: finding {ours} beside {theirs} microseconds, \
             solving {our_solver} beside {their_solver}"
        );
    }
}
