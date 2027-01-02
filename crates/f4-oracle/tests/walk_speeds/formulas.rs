//! Formulas about angles and speeds.

use std::f32::consts::PI;

use f4_core::random::Random;
use f4_forms::movement::Speeds;
use f4_navigation::walk::{
    angles,
    smoothing::{self, Following, Target},
    speed::{self, Change},
};
use f4_oracle::{assert_same, game::game};
use glam::{Mat3, Vec3};
use proptest::prelude::*;

use super::original::{Aligned, Choices, Movement, assert_vectors, call, many};

/// What the original gives if there is no limit or no result.
const NONE: f32 = f32::MAX;

proptest! {
    #![proptest_config(many(20_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn angles_are_the_same(seed: u32) {
        let game = game();
        let mut choices = Choices(Random::new(seed));
        let (first, second) = (choices.angles(), choices.angles());
        let mut wrapped = Aligned::from(first);
        call!(game, 0x1_40f4_d0b0, (*mut Aligned) -> f32, &mut wrapped);
        assert_vectors!(angles::all_wrapped(first), wrapped);

        let seconds = if choices.one_in(8) { 0.0 } else { choices.seconds() };
        let turn = call!(game, 0x1_424e_9a20, (f32, f32, f32) -> f32, first.z, second.z, seconds);
        assert_same!(angles::turn_speed(first.z, second.z, seconds), turn);

        let mut direction = Vec3::ZERO;
        call!(game, 0x1_424e_9b50, (&Vec3, *mut Vec3), &first, &mut direction);
        assert_vectors!(angles::direction(first), direction);
        prop_assert!(angles::direction(first).abs_diff_eq(angles::direction_from_body(Vec3::ZERO, first, false), 1e-5));

        let (from, to) = (choices.vector(300.0), choices.vector(300.0));
        type Between = unsafe extern "win64" fn(&Vec3, &Vec3) -> f32;
        assert_same!(angles::heading(from), call!(game, 0x1_424e_9fa0, (&Vec3) -> f32, &from));
        assert_same!(angles::elevation(from), call!(game, 0x1_424e_9fc0, (&Vec3) -> f32, &from));
        type Ours = fn(Vec3, Vec3) -> f32;
        let pairs: [(Ours, usize); 2] =
            [(angles::heading_between, 0x1_424e_9ff0), (angles::elevation_between, 0x1_424e_a060)];
        for (ours, address) in pairs {
            // SAFETY: both take two vectors.
            assert_same!(ours(from, to), unsafe { game.function::<Between>(address)(&from, &to) });
        }
        let (from, to) = (angles::direction(first), angles::direction(if choices.one_in(4) { first } else { second }));
        // Also vectors that are a little too long.
        let from = from * choices.between(0.999, 1.001);
        assert_same!(angles::between(from, to), call!(game, 0x1_424e_a110, (&Vec3, &Vec3) -> f32, &from, &to));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn directions_from_rotations_are_the_same(seed: u32) {
        /// The original works out sines in another way, which differs in the last digits.
        const TOLERANCE: f32 = 2e-6;
        let game = game();
        let mut choices = Choices(Random::new(seed));
        let (body, movement) = (choices.angles(), choices.angles());
        for is_level in [false, true] {
            let mut theirs = Vec3::ZERO;
            call!(game, 0x1_424e_a800, (&Vec3, &Vec3, *mut Vec3, bool), &body, &movement, &mut theirs, is_level);
            let ours = angles::direction_from_body(body, movement, is_level);
            prop_assert!(ours.abs_diff_eq(theirs, TOLERANCE), "{ours} here, {theirs} in the game");
        }

        let direction = choices.vector(300.0);
        let mut rotation = [[0.0f32; 4]; 3];
        call!(game, 0x1_424e_9be0, (&Vec3, *mut [[f32; 4]; 3]), &direction, &mut rotation);
        let theirs = Mat3::from_cols_array_2d(&rotation.map(|[x, y, z, _]| [x, y, z]));
        let ours = angles::facing(direction);
        prop_assert!(ours.abs_diff_eq(theirs, TOLERANCE), "{ours} here, {theirs} in the game");
        if direction.x != 0.0 || direction.y != 0.0 {
            let mut theirs = Vec3::ZERO;
            call!(game, 0x1_424e_9ba0, (&Vec3, *mut Vec3), &direction, &mut theirs);
            let ours = angles::angles_to(direction);
            // The game's own arc tangent is a rough one. Near the poles, the same direction can have the opposite heading.
            let [same, other] = [ours, theirs].map(angles::direction);
            prop_assert!(same.abs_diff_eq(other, 2e-3), "{ours} here, {theirs} in the game for {direction}");
            if direction.truncate().length() > 0.01 * direction.length() {
                let difference = angles::all_wrapped(ours - theirs);
                prop_assert!(difference.abs().max_element() < 2e-3, "{difference} for {direction}");
            }
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn speeds_are_the_same(seed: u32) {
        let game = game();
        let mut choices = Choices(Random::new(seed));
        let speeds = choices.speeds();
        let speed = if choices.one_in(4) { speeds[2][1 + seed as usize % 2] } else { choices.speed() };
        let pace = if choices.one_in(4) { choices.0.below(4) as f32 } else { choices.between(0.0, 3.0) };
        assert_same!(speed::pace(&speeds, speed), call!(game, 0x1_424e_b0e0, (f32, &Speeds) -> f32, speed, &speeds));
        for (ours, is_sprinting) in
            [(speed::at_pace(&speeds, pace), false), (speed::sprinting_at_pace(&speeds, pace), true)]
        {
            assert_same!(ours, call!(game, 0x1_424e_b130, (f32, &Speeds, bool) -> f32, pace, &speeds, is_sprinting));
        }
        assert_same!(
            speed::acceleration(&speeds, pace),
            call!(game, 0x1_424e_b320, (f32, &Speeds) -> f32, pace, &speeds)
        );
        type Part = fn(&Speeds, f32, f32) -> f32;
        let parts: [(Part, usize); 2] =
            [(speed::part_of_fastest_turn, 0x1_424e_b330), (speed::turn_acceleration, 0x1_424e_b3e0)];
        for (ours, address) in parts {
            // SAFETY: both take a speed and a part or an acceleration.
            let theirs = unsafe {
                game.function::<unsafe extern "win64" fn(f32, f32, &Speeds) -> f32>(address)(speed, pace, &speeds)
            };
            assert_same!(ours(&speeds, speed, pace), theirs);
        }
        let mut turn = Vec3::ZERO;
        call!(game, 0x1_424e_b280, (f32, &Speeds, *mut Vec3), pace, &speeds, &mut turn);
        assert_vectors!(speed::fastest_turn(&speeds, pace), turn);
        prop_assert_eq!(speed::can_strafe(&speeds), call!(game, 0x1_424e_a5a0, (&Speeds) -> bool, &speeds));

        let velocity = choices.vector(500.0);
        assert_same!(
            speed::in_direction(&speeds, velocity),
            call!(game, 0x1_424e_a320, (&Vec3, &Speeds) -> f32, &velocity, &speeds)
        );
        let direction = Vec3::new(velocity.x, velocity.y, 0.0) * (1.0 / 200.0);
        assert_same!(
            speed::at_pace_in_direction(&speeds, direction),
            call!(game, 0x1_424e_a160, (&Vec3, &Speeds) -> f32, &direction, &speeds)
        );

        let (position, goal, heading) = (choices.vector(100.0), choices.vector(100.0), choices.angle());
        let theirs = call!(
            game, 0x1_424e_a5d0, (&Vec3, &Vec3, f32, f32, &Speeds) -> bool,
            &position, &goal, heading, speed, &speeds
        );
        prop_assert_eq!(speed::can_reach_by_turning(position, heading, speed, goal, &speeds), theirs);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn changes_of_speed_are_the_same(seed: u32) {
        let game = game();
        let mut choices = Choices(Random::new(seed));
        let (from, to, limits) = (choices.speed(), choices.speed(), choices.limits());
        let acceleration = if choices.one_in(6) { 0.0 } else { choices.between(0.0, 1500.0) };
        let (mut distance, mut seconds) = (0.0, 0.0);
        let can = call!(
            game, 0x1_424e_aa70, (f32, f32, f32, f32, *mut f32, *mut f32) -> bool,
            from, to, acceleration, limits.deceleration, &mut distance, &mut seconds
        );
        let ours = Change::of_speed(from, to, acceleration, limits.deceleration);
        prop_assert_eq!(ours.is_some(), can);
        let ours = ours.unwrap_or(Change { distance: NONE, seconds: NONE });
        assert_same!(ours.distance, distance);
        assert_same!(ours.seconds, seconds);

        let can = call!(
            game, 0x1_424e_be50, (f32, f32, *mut f32, *mut f32) -> bool,
            from, acceleration, &mut seconds, &mut distance
        );
        let ours = Change::to_stop(from, acceleration);
        prop_assert_eq!(ours.is_some(), can);
        let ours = ours.unwrap_or(Change { distance: NONE, seconds: NONE });
        assert_same!(ours.distance, distance);
        assert_same!(ours.seconds, seconds);

        let acceleration = if choices.one_in(4) { choices.between(0.0, 10.0) } else { acceleration };
        let way = choices.between(-200.0, 1000.0);
        let (mut seconds, mut speed) = (0.0, NONE);
        let can = call!(
            game, 0x1_424e_aae0, (f32, f32, f32, *mut f32, *mut f32) -> bool,
            acceleration, way, from, &mut seconds, &mut speed
        );
        let ours = speed::after(from, way, acceleration);
        prop_assert_eq!(ours.is_some(), can);
        assert_same!(ours.unwrap_or(NONE), speed);

        let mut speed = NONE;
        let can = call!(
            game, 0x1_424e_ab50, (f32, f32, f32, f32, f32, *mut f32, *mut f32, bool) -> bool,
            acceleration, acceleration, from, to, way, &mut seconds, &mut speed, true
        );
        let ours = speed::before(from, to, way, acceleration);
        prop_assert_eq!(ours.is_some(), can);
        assert_same!(ours.unwrap_or(NONE), speed);

        let (turn, angle, seconds) = (choices.between(-8.0, 8.0), choices.angle(), choices.seconds());
        let turn = if choices.one_in(6) { 0.0 } else { turn };
        assert_same!(
            speed::braked_turn(turn, angle, limits.turn_acceleration, seconds),
            call!(
                game, 0x1_424e_abd0, (f32, f32, f32, f32) -> f32,
                turn, seconds, limits.turn_acceleration, angle
            )
        );
        let turn_acceleration = if choices.one_in(8) { 0.0 } else { limits.turn_acceleration };
        assert_same!(
            speed::through_curve(turn, angle, way, limits.turn.z, turn_acceleration).unwrap_or(NONE),
            call!(
                game, 0x1_424e_beb0, (f32, f32, f32, f32, f32) -> f32,
                turn, turn_acceleration, limits.turn.z, way, angle
            )
        );
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn values_are_smoothed_in_the_same_way(seed: u32) {
        let game = game();
        let mut choices = Choices(Random::new(seed));
        let (current, wanted, limits, seconds) =
            (choices.motion(), choices.motion(), choices.limits(), choices.seconds());
        let (from, to) = (Movement::from(current), Movement::from(wanted));
        let mut theirs = Movement::default();
        // Who goes exactly south can have both headings, as a 0 can have a sign.
        let direction = |direction: Vec3| Vec3 { z: if direction.z == -PI { PI } else { direction.z }, ..direction };
        call!(
            game, 0x1_424e_b490, (&Movement, &Movement, f32, f32, f32, *mut Movement),
            &from, &to, limits.acceleration, limits.deceleration, seconds, &mut theirs
        );
        let ours = smoothing::steer(current, wanted, limits.acceleration, limits.deceleration, seconds);
        assert_same!(ours.speed, theirs.speed);
        assert_vectors!(direction(ours.direction), direction(theirs.direction.into()));

        call!(
            game, 0x1_424e_b720, (&Movement, &Movement, f32, f32, &Vec3, f32, *mut Movement),
            &from, &to, limits.acceleration, limits.deceleration, &limits.turn, seconds, &mut theirs
        );
        let ours = smoothing::steer_and_turn(current, wanted, &limits, seconds);
        assert_same!(ours.speed, theirs.speed);
        assert_vectors!(direction(ours.direction), direction(theirs.direction.into()));

        let turn = choices.between(-8.0, 8.0);
        let angle = choices.angle();
        let seconds = if choices.one_in(16) { 0.0 } else { seconds };
        let mut theirs = 0.0;
        call!(
            game, 0x1_4255_3f60, (f32, f32, f32, f32, f32, f32, *mut f32),
            turn, angle, seconds, -limits.turn.z, limits.turn.z, limits.turn_acceleration, &mut theirs
        );
        assert_same!(smoothing::turn_by(turn, angle, &limits, seconds), theirs);

        let gain = choices.between(-0.5, 2.0);
        let part = smoothing::part_in_frame(gain, seconds);
        assert_same!(part, call!(game, 0x1_424e_c270, (f32, f32) -> f32, gain, seconds));
        let (from, to) = (choices.vector(10.0), choices.vector(10.0));
        let mut theirs = Vec3::ZERO;
        call!(game, 0x1_424e_c2c0, (&Vec3, &Vec3, f32, *mut Vec3), &from, &to, part, &mut theirs);
        assert_vectors!(smoothing::part_way(from, to, part), theirs);
        assert_same!(
            smoothing::part_way(from.x, to.x, part),
            call!(game, 0x1_424e_c2a0, (f32, f32, f32) -> f32, from.x, to.x, part)
        );
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn values_follow_others_in_the_same_way(seed: u32) {
        let game = game();
        let mut choices = Choices(Random::new(seed));
        let following = Following {
            acceleration: choices.between(0.1, 20.0),
            fastest: choices.between(0.5, 10.0),
            near: 0.001,
            similar: choices.between(0.001, 0.1),
        };
        let mut target = Target { position: choices.between(-3.0, 3.0), speed: 0.0 };
        let (mut position, mut speed) = (choices.between(-3.0, 3.0), 0.0);
        for _ in 0..60 {
            if choices.one_in(20) {
                target = Target { position: choices.between(-3.0, 3.0), speed: choices.between(-1.0, 1.0) };
            }
            let seconds = choices.seconds();
            let theirs = call!(
                game, 0x1_424e_bff0, (f32, f32, f32, f32, f32, f32, f32, f32, f32) -> f32,
                position, speed, target.position, target.speed, seconds,
                following.acceleration, following.fastest, following.near, following.similar
            );
            let ours = following.next(position, speed, target, seconds);
            assert_same!(ours, theirs);
            speed = (ours - position) / seconds;
            position = ours;
        }
    }
}
