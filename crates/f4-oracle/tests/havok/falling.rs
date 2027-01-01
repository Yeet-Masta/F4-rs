//! Worlds in which something falls.

use f4_core::maths::Transform;
use f4_oracle::{
    game::game,
    havok::{Havok, Motion, World},
};
use glam::{EulerRot, Mat3, Vec3};

use super::{STEP, at, collision_data, mesh, still};

/// Half a second more than anything here needs to come to rest.
const LONG: usize = 300;

/// A world with a large floor whose top is at 0.
fn world_with_floor(havok: Havok<'_>) -> World<'_> {
    let mut world = havok.world();
    world.add_fixed(havok.block(Vec3::new(50.0, 50.0, 1.0)), &at(0.0, 0.0, -1.0));
    world
}

#[test]
#[ignore = "needs the game's executable"]
fn ball_falls_at_the_gravity_of_the_world() {
    const GRAVITY: f32 = 9.81;
    /// Havok solves each step in so many parts, and moves things by the speed that they have after each.
    const PARTS: usize = 4;

    let game = game();
    let havok = game.havok();
    assert_eq!(havok.gravity(), Vec3::new(0.0, 0.0, -GRAVITY));
    let mut world = havok.world();
    let ball = world.add_moving(havok.ball(0.5), 10.0, &still(at(3.0, -2.0, 100.0)));
    for step in 1..=120 {
        world.step(STEP);
        let parts = (step * PARTS) as f32;
        let part = STEP / PARTS as f32;
        let speed = GRAVITY * part * parts;
        let fallen = GRAVITY * part * part * parts * (parts + 1.0) / 2.0;
        let Motion { place, velocity, spin } = world.motion(ball);
        assert!(velocity.abs_diff_eq(Vec3::new(0.0, 0.0, -speed), 2e-3), "{step}: {velocity}, not {speed}");
        let expected = Vec3::new(3.0, -2.0, 100.0 - fallen);
        assert!(place.translation.abs_diff_eq(expected, 2e-3), "{step}: {}, not {expected}", place.translation);
        assert_eq!(spin, Vec3::ZERO);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn ball_lands_and_rests() {
    const RADIUS: f32 = 0.5;

    let game = game();
    let havok = game.havok();
    let mut world = world_with_floor(havok);
    let ball = world.add_moving(havok.ball(RADIUS), 10.0, &still(at(0.0, 0.0, 4.0)));
    for step in 0..LONG {
        world.step(STEP);
        let height = world.motion(ball).place.translation.z;
        assert!(height > RADIUS - 0.01, "{step}: the ball sinks in, to {height}");
    }
    let Motion { place, velocity, .. } = world.motion(ball);
    assert!(place.translation.abs_diff_eq(Vec3::new(0.0, 0.0, RADIUS), 1e-3), "it rests at {}", place.translation);
    assert!(velocity.length() < 1e-3, "it still moves with {velocity}");
}

#[test]
#[ignore = "needs the game's executable"]
fn two_runs_give_the_same_numbers() {
    let game = game();
    let havok = game.havok();
    let start = Motion {
        place: Transform { rotation: Mat3::from_euler(EulerRot::XYZ, 0.3, 0.5, 0.1), ..at(0.0, 0.0, 2.0) },
        velocity: Vec3::new(1.0, 0.5, 0.0),
        spin: Vec3::new(1.0, 2.0, 3.0),
    };
    let [first, second] = [(); 2].map(|()| {
        let mut world = world_with_floor(havok);
        let block = world.add_moving(havok.block(Vec3::new(0.3, 0.5, 0.2)), 10.0, &start);
        let motions = (0..LONG).map(|_| {
            world.step(STEP);
            world.motion(block)
        });
        motions.collect::<Vec<_>>()
    });
    assert_eq!(first, second);
    // It has tumbled, and lies flat on one of its sides in the end.
    let Motion { place, velocity, .. } = first[LONG - 1];
    assert!([0.3, 0.5, 0.2].iter().any(|side| (place.translation.z - side).abs() < 1e-3), "{}", place.translation);
    assert!(velocity.length() < 1e-3, "it still moves with {velocity}");
}

#[test]
#[ignore = "needs the game's executable"]
fn friction_stops_what_slides() {
    /// Of the material that Havok gives everything by itself.
    const FRICTION: f32 = 0.5;
    const SPEED: f32 = 2.0;

    let game = game();
    let havok = game.havok();
    let mut world = world_with_floor(havok);
    let start = Motion { velocity: Vec3::new(SPEED, 0.0, 0.0), ..still(at(0.0, 0.0, 0.1)) };
    let block = world.add_moving(havok.block(Vec3::new(0.5, 0.5, 0.1)), 10.0, &start);
    for _ in 0..LONG {
        world.step(STEP);
    }
    let Motion { place, velocity, .. } = world.motion(block);
    let way = SPEED * SPEED / (2.0 * FRICTION * 9.81);
    assert!((place.translation.x - way).abs() < 0.1 * way, "it slid {} and not {way}", place.translation.x);
    assert!(velocity.length() < 1e-3, "it still moves with {velocity}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn ball_rests_on_a_roof_of_the_owners() {
    const RADIUS: f32 = 0.5;
    /// The highest corner of the visible roof, in the units of the game.
    const TOP: f32 = 32.0;

    let roof = mesh(r"Meshes\Architecture\Buildings\Hightech\Roof\HitExtRoofFloorAMid01.nif");
    let game = game();
    let havok = game.havok();
    let mut world = havok.world();
    for data in collision_data(&roof) {
        world.add_collision(havok.load_collision(data), &at(0.0, 0.0, 10.0));
    }
    let ball = world.add_moving(havok.ball(RADIUS), 10.0, &still(at(0.3, 0.2, 13.0)));
    for _ in 0..LONG {
        world.step(STEP);
    }
    let Motion { place, velocity, .. } = world.motion(ball);
    let expected = Vec3::new(0.3, 0.2, 10.0 + TOP * havok.scale() + RADIUS);
    assert!(place.translation.abs_diff_eq(expected, 2e-3), "it rests at {}, not {expected}", place.translation);
    assert!(velocity.length() < 1e-3, "it still moves with {velocity}");
}
