//! Single steps from a given state, which is how a port of the solver will be compared.

use f4_core::{maths::Transform, random::Random};
use f4_oracle::{
    game::game,
    havok::{Havok, Motion},
};
use glam::Vec3;

use super::{STEP, any_rotation, any_vector, at, still};

/// A block after a single step from this state, in a new world with a floor whose top is at 0.
fn step_from(havok: Havok<'_>, state: &Motion) -> Motion {
    let mut world = havok.world();
    world.add_fixed(havok.block(Vec3::new(50.0, 50.0, 1.0)), &at(0.0, 0.0, -1.0));
    let block = world.add_moving(havok.block(Vec3::new(0.3, 0.5, 0.2)), 10.0, state);
    world.step(STEP);
    world.motion(block)
}

fn any_state(random: &mut Random, height: f32) -> Motion {
    Motion {
        place: Transform { rotation: any_rotation(random), ..at(0.0, 0.0, height) },
        velocity: any_vector(random) * 5.0,
        spin: any_vector(random) * 5.0,
    }
}

fn assert_close(one: &Motion, other: &Motion, rotation: f32, rest: f32) {
    let is_close = one.place.rotation.abs_diff_eq(other.place.rotation, rotation)
        && one.place.translation.abs_diff_eq(other.place.translation, rest)
        && one.velocity.abs_diff_eq(other.velocity, rest)
        && one.spin.abs_diff_eq(other.spin, rest);
    assert!(is_close, "{one:?}\nis not\n{other:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn same_state_gives_the_same_step() {
    let game = game();
    let havok = game.havok();
    let mut random = Random::new(1);
    let mut hits = 0;
    for _ in 0..500 {
        // Some of them touch the floor, and some even reach into it.
        let height = random.between(0.1, 1.0);
        let state = any_state(&mut random, height);
        let [first, second] = [(); 2].map(|()| step_from(havok, &state));
        assert_eq!(first, second, "from {state:?}");
        let free_speed = state.velocity + havok.gravity() * STEP;
        hits += u32::from(!first.velocity.abs_diff_eq(free_speed, 1e-3));
    }
    assert!((50..450).contains(&hits), "{hits} of 500 hit the floor");
}

#[test]
#[ignore = "needs the game's executable"]
fn flight_goes_on_from_what_was_read() {
    let game = game();
    let havok = game.havok();
    let mut random = Random::new(2);
    for _ in 0..50 {
        let mut world = havok.world();
        let start = any_state(&mut random, 50.0);
        let block = world.add_moving(havok.block(Vec3::new(0.3, 0.5, 0.2)), 10.0, &start);
        // The game stores how a body is turned with fewer bits than 32-bit floats have.
        assert_close(&world.motion(block), &start, 1e-4, 1e-5);
        for _ in 0..20 {
            let state = world.motion(block);
            world.step(STEP);
            assert_close(&step_from(havok, &state), &world.motion(block), 2e-4, 5e-5);
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn what_rests_stays_there() {
    let game = game();
    let state = still(at(1.0, 2.0, 0.2));
    assert_close(&step_from(game.havok(), &state), &state, 1e-3, 2e-3);
}
