//! How velocities change on ground that slopes and moves.

use f4_core::random::Random;
use f4_oracle::game::game;
use f4_physics::engine::walker::steering::{Steering, Wanted};
use glam::{Vec3, Vec4};

use crate::both::any_vector;

/// A `hknpCharacterMovementUtil::hknpMovementUtilInput`.
#[repr(C, align(16))]
struct Input {
    forward: Vec4,
    up: Vec4,
    ground: Vec4,
    velocity: Vec4,
    wish: Vec4,
    ground_velocity: Vec4,
    gain: f32,
    most_change: f32,
    is_in_world: u8,
}

#[test]
#[ignore = "needs the game's executable"]
fn velocities_change_in_the_same_way() {
    const NOTHING: Vec4 = Vec4::splat(7.0);
    let game = game();
    let mut random = Random::new(19);
    let mut largest = 0.0_f32;
    for case in 0..100_000 {
        let wish = any_vector(&mut random) * 5.0;
        let steering = Steering {
            forward: if random.below(50) == 0 { Vec3::Z } else { any_vector(&mut random).normalize_or(Vec3::Y) },
            up: Vec3::Z,
            ground: (any_vector(&mut random) + Vec3::Z * 1.5).normalize(),
            ground_velocity: if random.below(2) == 0 { any_vector(&mut random) } else { Vec3::ZERO },
            velocity: any_vector(&mut random) * 5.0,
            wish: if case % 2 == 0 { Wanted::Along(wish) } else { Wanted::World(wish) },
            gain: random.unit(),
            most_change: random.unit() * 4.0,
        };
        let input = Input {
            forward: steering.forward.extend(0.0),
            up: steering.up.extend(0.0),
            ground: steering.ground.extend(0.0),
            velocity: steering.velocity.extend(0.0),
            wish: wish.extend(0.0),
            ground_velocity: steering.ground_velocity.extend(0.0),
            gain: steering.gain,
            most_change: steering.most_change,
            is_in_world: (case % 2) as u8,
        };
        let mut output = NOTHING;
        // SAFETY: the signature of `hknpCharacterMovementUtil::calculateMovement`.
        unsafe {
            let steer: unsafe extern "win64" fn(*const Input, *mut Vec4) = game.function(0x1_41a8_a090);
            steer(&raw const input, &raw mut output);
        }
        let Some(velocity) = steering.velocity() else {
            assert_eq!(output, NOTHING);
            continue;
        };
        largest = largest.max(velocity.distance(output.truncate()));
    }
    println!("up to {largest} meters a second apart");
    // The original takes roots with 12 to 23 bits.
    assert!(largest < 2e-3);
}
