//! What the game's `IMovementState` tells about a body, and what we do.

use f4_core::maths::{AngleOrder, rotation::from_angles};
use f4_navigation::walk::{Body, angles, speed};
use f4_oracle::game::game;
use glam::{Mat3, Vec3};

use super::original::{self, Address, Choices, call, get, is_complete, memory, set_body};

/// The rows of a matrix of the game are the columns of ours.
fn matrix(place: Address) -> Mat3 {
    const ROW: usize = 0x10;
    let [x, y, z] = [0, 1, 2].map(|row| Vec3::from(get::<[f32; 3]>(place, ROW * row)));
    Mat3::from_cols(x, y, z)
}

fn any_body(choices: &mut Choices) -> Body {
    let mut body = choices.body();
    if choices.one_in(3) {
        // Who moves towards one of the edges between two ways, or hardly moves.
        let quarter = std::f32::consts::FRAC_PI_4;
        body.motion.direction = Vec3::Z * (choices.0.below(8) as f32 - 4.0) * quarter;
        body.motion.speed = choices.one_of(&[0.0, 4.9, 5.0, 300.0]);
    }
    if choices.one_in(6) {
        let way = choices.0.below(4) as usize;
        let same = choices.one_of(&[0.0, 4.0, 60.0]);
        body.speeds[way] = [0.0, same, same, same];
    }
    body
}

#[test]
#[ignore = "needs the game's executable"]
fn bodies_have_the_same_angles_and_speeds() {
    let game = game();
    let mut ways = [0; 3];
    for seed in 0..20_000 {
        original::begin();
        let choices = &mut Choices::new(seed);
        let body = any_body(choices);
        set_body(&body);
        let state = original::state();
        let when = format!("{seed}: {body:?}");
        macro_rules! same {
            ($address:literal, $value:expr) => {{
                let (ours, theirs): (f32, f32) = ($value, call!(game, $address, (Address) -> f32, state));
                assert!((ours - theirs).abs() <= 1e-5 * theirs.abs().max(1.0), "{ours} {theirs} {when}");
            }};
            ($address:literal, $part:expr, $value:expr) => {{
                let (ours, theirs): (f32, f32) = ($value, call!(game, $address, (Address, f32) -> f32, state, $part));
                let is_same = ours == theirs || ours.is_nan() && theirs.is_nan();
                assert!(is_same || (ours - theirs).abs() <= 1e-5 * theirs.abs(), "{ours} {theirs} {when}");
            }};
        }
        macro_rules! is_same {
            ($address:literal, $value:expr) => {
                assert_eq!($value, call!(game, $address, (Address) -> bool, state), "{when}")
            };
        }
        let Body { speeds, motion, .. } = &body;
        let part = choices.between(0.0, 3.0);

        same!(0x1_424c_b710, speed::walking(speeds));
        same!(0x1_424c_b760, speed::running(speeds));
        same!(0x1_424c_bbc0, part * 200.0, speed::pace(speeds, part * 200.0));
        same!(0x1_424c_bc30, part, body.at_pace(part));
        same!(0x1_424c_bd50, part, speed::acceleration(speeds, part));
        same!(0x1_424c_bdc0, part, speed::part_of_fastest_turn(speeds, motion.speed, part));
        same!(0x1_424c_be40, part, speed::turn_acceleration(speeds, motion.speed, part));
        is_same!(0x1_424c_ba60, speed::can_strafe(speeds));
        is_same!(0x1_424c_bac0, motion.speed >= speed::SLOWEST);
        is_same!(0x1_424c_bb00, speed::can_go_back(speeds));

        let parts = memory(0x10);
        let [walked, ran] = [parts, parts.wrapping_byte_add(4)];
        assert!(call!(game, 0x1_424c_b880, (Address, Address, Address) -> bool, state, walked, ran));
        let (ours, theirs) = (speed::walking_and_running(speeds, *motion), [get::<f32>(walked, 0), get(ran, 0)]);
        assert!(
            ours.iter().zip(&theirs).all(|(a, b)| (a - b).abs() <= 1e-4 * b.abs().max(1.0)),
            "{ours:?} {theirs:?} {when}"
        );
        ways[if ours[1] == 0.0 { 0 } else { 1 + usize::from(ours[0] == 0.0) }] += 1;

        // Which way they go, in the world. Who hardly moves goes where they look.
        let direction = memory(0x10);
        for is_level in [false, true] {
            call!(game, 0x1_424c_b200, (Address, Address, bool), state, direction, is_level);
            let ours = angles::direction_from_body(body.angles, motion.direction, is_level);
            assert!(ours.abs_diff_eq(get::<[f32; 3]>(direction, 0).into(), 1e-5), "{ours} {when}");
        }
        let heading = body.angles.z + if motion.speed >= speed::SLOWEST { motion.direction.z } else { 0.0 };
        same!(0x1_424c_b530, heading);
        call!(game, 0x1_424c_b2c0, (Address, Address, bool), state, direction, true);
        assert!(Vec3::new(0.0, 0.0, heading).abs_diff_eq(get::<[f32; 3]>(direction, 0).into(), 1e-5), "{when}");

        let rotation = memory(0x40);
        call!(game, 0x1_424c_b5b0, (Address, Address), state, rotation);
        let ours = from_angles(AngleOrder::Zxy, body.angles);
        assert!(ours.abs_diff_eq(matrix(rotation), 1e-5), "{ours} {} {when}", matrix(rotation));
        call!(game, 0x1_424c_b650, (Address, Address), state, rotation);
        let ours = from_angles(AngleOrder::Zxy, Vec3::Z * body.angles.z);
        assert!(ours.abs_diff_eq(matrix(rotation), 1e-5), "{ours} {} {when}", matrix(rotation));
        assert!(is_complete(), "{when}");
    }
    println!("{ways:?}");
    assert!(ways.iter().all(|&count| count > 1_000), "{ways:?}");
}
