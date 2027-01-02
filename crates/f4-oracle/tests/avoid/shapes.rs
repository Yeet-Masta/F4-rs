//! Outlines and balls are plain geometry, so there are many cases at once.

use f4_navigation::avoid::outline::{Impact, MovingBall, Outline, Side};
use f4_oracle::game::game;
use glam::Vec3;

use super::{
    memory::{ball_numbers, outline},
    original::{Address, Choices, begin, call, get, memory},
};

/// Edges around a place, often with right angles, and sometimes with two points in the same place.
pub fn any_outline(choices: &mut Choices) -> Outline {
    let count = choices.0.below(14) + 2;
    let side = if choices.one_in(3) { Side::Inside } else { Side::Right };
    let step = |choices: &mut Choices| {
        if choices.one_in(3) { choices.one_of(&[-64.0, 0.0, 64.0]) } else { choices.between(-90.0, 90.0) }
    };
    let mut position = choices.vector(90.0);
    let mut points = vec![position];
    for _ in 1..count {
        position += Vec3::new(step(choices), step(choices), choices.between(-4.0, 4.0));
        points.push(position);
    }
    if side == Side::Inside {
        points.push(points[0]);
    }
    Outline { points, side }
}

/// What the game answers, where this says nothing if somebody never gets there.
fn impact(is_free: bool, [start, end]: [f32; 2]) -> Option<[u32; 2]> {
    // The game says "never" for balls whom nobody hits who stands beside them.
    (!is_free && start < f32::MAX).then_some([start, end].map(|seconds| (seconds + 0.0).to_bits()))
}

fn ours(impact: Option<Impact>) -> Option<[u32; 2]> {
    impact.map(|Impact { start, end }| [start, end].map(|seconds| (seconds + 0.0).to_bits()))
}

/// A velocity that leads somewhere, or is as small as one that does not.
fn any_velocity(choices: &mut Choices) -> Vec3 {
    match choices.0.below(8) {
        0 => Vec3::ZERO,
        1 => Vec3::new(0.1, 0.0, 0.0),
        2 => choices.vector(0.15),
        3 => Vec3::new(0.0, choices.one_of(&[-64.0, 64.0]), 0.0),
        _ => choices.vector(400.0),
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn somebody_gets_to_edges_at_the_same_time() {
    let game = game();
    let mut kinds = [0; 4];
    for seed in 0..20_000 {
        begin();
        let choices = &mut Choices::new(seed);
        let ours_there = any_outline(choices);
        let theirs_there = outline(&ours_there);
        let position = if choices.one_in(8) { ours_there.points[0] } else { choices.vector(150.0) };
        let velocity = any_velocity(choices);
        let place = memory(0x10);
        let is_free = call!(game, 0x1_4256_3ed0, (Address, *const Vec3, *const Vec3, Address, Address) -> bool,
            theirs_there, &position, &velocity, place, place.wrapping_byte_add(4));
        let found = ours_there.impact(position, velocity);
        assert_eq!(ours(found), impact(is_free, get(place, 0)), "{seed}: {ours_there:?} {position} {velocity}");
        kinds[usize::from(ours_there.side == Side::Right) * 2 + usize::from(found.is_some())] += 1;

        let result = memory(0x18);
        let end = position + velocity;
        let count = call!(game, 0x1_4256_3670, (Address, *const Vec3, *const Vec3, bool, Address) -> u32,
            theirs_there, &position, &end, true, result);
        let crossings = ours_there.crossings([position, end]);
        assert_eq!(crossings.map_or(0, |crossings| crossings.count), count as usize, "{seed}");
        if let Some(crossings) = crossings {
            let parts = [crossings.first.part, crossings.last.part].map(|part| (part + 0.0).to_bits());
            assert_eq!(parts, get::<[f32; 2]>(result, 0).map(|part| (part + 0.0).to_bits()), "{seed}");
            assert_eq!([crossings.first.edge, crossings.last.edge].map(|edge| edge as u32), get::<[u32; 2]>(result, 8));
            assert_eq!([crossings.first.is_from_left, crossings.last.is_from_left], get::<[bool; 2]>(result, 0x10));
        }
        let is_inside = match ours_there.side {
            Side::Inside => call!(game, 0x1_4256_40c0, (Address, *const Vec3) -> bool, theirs_there, &position),
            Side::Right => !call!(game, 0x1_4256_3520, (Address, *const Vec3) -> bool, theirs_there, &position),
        };
        assert_eq!(ours_there.contains(position), is_inside, "{seed}");
    }
    assert!(kinds.iter().all(|&count| count > 1000), "{kinds:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn somebody_hits_others_at_the_same_time() {
    let game = game();
    let mut hits = 0;
    for seed in 0..40_000 {
        begin();
        let choices = &mut Choices::new(seed);
        let (own, other) = (choices.between(5.0, 60.0), choices.between(5.0, 60.0));
        let (center, velocity) = (choices.vector(300.0), any_velocity(choices));
        let theirs = memory(0x20);
        call!(game, 0x1_4256_4310, (f32, *const Vec3, f32, *const Vec3, Address) -> bool,
            own, &center, other, &velocity, theirs);
        let ball = MovingBall { center, radius: own + other, velocity };
        assert_eq!(ball_numbers(&ball), get::<[f32; 7]>(theirs, 0));
        let (position, velocity) = (choices.vector(300.0), any_velocity(choices));
        let place = memory(0x10);
        let is_free = call!(game, 0x1_4256_3bc0, (Address, *const Vec3, *const Vec3, Address, Address) -> bool,
            theirs, &position, &velocity, place, place.wrapping_byte_add(4));
        let found = ball.impact(position, velocity);
        assert_eq!(ours(found), impact(is_free, get(place, 0)), "{seed}: {ball:?} {position} {velocity}");
        hits += u32::from(found.is_some());
    }
    assert!((4000..36_000).contains(&hits), "{hits}");
}
