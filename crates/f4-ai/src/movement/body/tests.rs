//! Sizes, angles and falls worked out by hand.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use f4_core::random::Random;
use f4_navigation::walk::Motion;
use glam::Vec3;

use super::{
    Nature,
    angles::{LookLimits, Looker, Poise, Steering, Tilt, full_turn, quarter},
    course::{Body, Course, Drive, Frame, Passed, Steered, Takeover, Traveler, Wishes, advance},
    eyes::Look,
    fall::{Falls, Jumper, Jumps, Support, begins_to_fall, distance},
    height::{Heights, KnownHeight, Pose, PoseHeights, eye_level},
    place::{Visitor, in_water},
};
use crate::life::{Depths, Flight, KnockedDown, LifeState, Stance, Weapon};

#[test]
fn heights_follow_the_pose() {
    let mut poses = PoseHeights::default();
    poses.0[Stance::Sneaking as usize] = [70.0, 75.0];
    let heights = Heights { body: 130.0, eyes: 120.0, poses };
    assert!(heights.can_sneak());
    assert_eq!(heights.eyes_in_pose(Pose::SNEAKING), 60.0);
    assert_eq!(heights.in_pose(Pose { aims: true, ..Pose::SNEAKING }), 75.0);
    // Nothing is known about cover.
    assert_eq!(heights.in_pose(Pose { stance: Stance::LowCover, aims: false }), 130.0);
    assert_eq!(heights.in_all_stances(), [130.0, 70.0, 130.0, 130.0, 130.0, 130.0]);
    assert_eq!(heights.now(Pose::SNEAKING, Some(90.0)), 90.0);
    assert_eq!([eye_level(Some(150.0), 30.0, 100.0, 2.0), eye_level(None, 30.0, 100.0, 2.0)], [120.0, 200.0]);

    let mut known = KnownHeight::default();
    assert_eq!(known.get(|| 130.0, Some(20.0)), 130.0);
    assert_eq!(known.get(|| unreachable!("it is known"), Some(20.0)), 20.0);
}

#[test]
fn looks_have_limits() {
    let limits = LookLimits::default();
    let looker = Looker { highest_pitch: Some(60.0), ..Looker::default() };
    let limit = |pitch: f32, looker| limits.limit(pitch.to_radians(), &looker).to_degrees().round();
    assert_eq!([90.0, -90.0].map(|pitch| limit(pitch, looker)), [60.0, -60.0]);
    assert_eq!(limit(90.0, Looker { sits: true, ..looker }), 40.0);
    let mount = Looker { rider: Some(Weapon::Away), ..looker };
    assert_eq!([90.0, -90.0].map(|pitch| limit(pitch, mount)), [60.0, -25.0]);
    assert_eq!(limit(90.0, Looker { is_player: true, ..Looker::default() }), 80.0);
    assert!((full_turn(-FRAC_PI_2) - 1.5 * PI).abs() < 1e-6 && full_turn(TAU) == 0.0);
    assert_eq!([0.0, 0.8, PI, -FRAC_PI_2].map(quarter), [0, 1, 2, 3]);
}

#[test]
fn turrets_hang_from_ceilings() {
    let turret = Poise {
        is_player: false,
        angles: Vec3::new(PI, 0.0, 1.0),
        tilt: Some(Tilt { pitch: 0.5, roll: 0.25 }),
        flight: Flight::None,
        nature: Nature { is_fixed: true, ..Nature::default() },
    };
    assert!(turret.is_on_ceiling());
    assert_eq!(turret.of_model(1.0, false), turret.angles);
    let dog = Poise { nature: Nature::default(), angles: Vec3::new(0.25, 0.0, 1.0), ..turret };
    assert!(!dog.is_on_ceiling());
    assert_eq!(dog.of_model(1.0, false), Vec3::new(0.75, 0.25, 1.0));
    assert_eq!(Poise { is_player: true, ..dog }.of_model(1.0, false), Vec3::new(0.5, 0.25, 1.0));
}

#[test]
fn who_falls_keeps_the_heading() {
    let steering = Steering { is_held: false, knocked: KnockedDown::No, game_moves: Some(true) };
    assert!(steering.can_face(LifeState::Alive, false) && !steering.can_face(LifeState::Dead, false));
    let falls = Steering { knocked: KnockedDown::Thrown, ..steering };
    assert!(falls.is_fixed() && !Steering { game_moves: Some(false), ..falls }.is_fixed());
}

#[test]
fn falls_hurt_beyond_a_height() {
    let (falls, depths) = (Falls { player_exponent: 2.0, ..Falls::default() }, Depths::default());
    let harm = |distance, depth| falls.harm(distance, depth, true, 1.0, &depths);
    // 100 units too far, a tenth of that, squared.
    assert!((harm(700.0, 0.0).unwrap() - 100.0).abs() < 1e-3);
    assert_eq!([harm(600.0, 0.0), harm(700.0, 0.7)], [None, None]);
    assert!(falls.harm(160.0, 0.0, true, Falls::LIMP, &depths).is_some());
    assert_eq!([distance(500.0, 100.0), distance(0.0, -100.0), distance(5.0, 10.0)], [400.0, 0.0, 0.0]);

    let always = Falls { leg_chance: 100, ..falls };
    let landing = always.landing(10.0, &mut Random::new(1)).unwrap();
    assert_eq!((landing.legs, landing.is_heavy), ([Some(5.0); 2], false));
    assert!(always.landing(0.0, &mut Random::new(1)).is_none());
    let jumper = Jumper { crippled_legs: 1, is_restricted: false, support: Some(Support::Ground), fights: false };
    assert!(jumper.jumps(true) && !jumper.jumps(false) && Jumper { fights: true, ..jumper }.jumps(false));
    assert!(!Jumper { crippled_legs: 2, ..jumper }.jumps(true) && !Jumper { support: None, ..jumper }.jumps(true));
    assert!(begins_to_fall(true, Support::Jump, -1.0) && !begins_to_fall(true, Support::Jump, 0.0));
    let jumps = Jumps::default();
    assert_eq!(jumps.height(0.0, 2.0, Support::Water, 0.0), 256.0);
    assert_eq!(jumps.height(10.0, 2.0, Support::Water, 3.0), 10.0);
    assert_eq!([-700.0, -701.0].map(|rise| Support::Air.is_falling(rise)), [false, true]);
}

#[test]
fn places_have_a_radius() {
    let visitor =
        Visitor { feet: Vec3::ZERO, height: 128.0, support: Some(Support::Ground), radius: 20.0, is_quadruped: true };
    let is_at = |x, z| visitor.is_at(Vec3::new(x, 0.0, z), 10.0, true, false);
    // Twice the radius of 20, as it has four legs, and 10 more.
    assert_eq!([is_at(50.0, 0.0), is_at(50.1, 0.0), is_at(0.0, 157.0), is_at(0.0, 158.0)], [true, false, true, false]);
    let deep = in_water(Vec3::ZERO, 100.0, Some(1000.0));
    assert_eq!([deep.z, in_water(Vec3::ZERO, 100.0, Some(50.0)).z], [75.0, 45.0]);
    let look = Look::of_person(Vec3::ONE, 9.0, FRAC_PI_2);
    assert_eq!(look.origin, Vec3::new(1.0, 1.0, 10.0));
    assert!(look.direction.abs_diff_eq(Vec3::X, 1e-6));
}

struct Steady;

impl Body for Steady {
    fn steer(&mut self, _: &Course, _: f32) -> Steered {
        let motion = Motion { direction: Vec3::ZERO, speed: 100.0 };
        Steered { motion, correction: Vec3::X, ..Steered::default() }
    }

    fn fit_speed_to_furniture(&mut self, speed: f32) -> f32 {
        speed
    }

    fn animate_at(&mut self, _: f32) {}

    fn influence(&mut self, moved: &mut Vec3, _: &mut Vec3, _: f32) {
        *moved *= 2.0;
    }
}

#[test]
fn frames_move_bodies() {
    let frame = Frame { seconds: 0.5, has_animations: true, scale: 1.0, ..Frame::default() };
    let mut course = Course::default();
    let passed = advance(&mut course, &frame, &mut Steady);
    // North, twice as far as its speed says, and the correction.
    assert_eq!(passed, Passed::Goes { moved: Vec3::new(0.5, 100.0, 0.0), turned: Vec3::ZERO });
    assert_eq!(course.speed, 100.0);
    let thrown = Frame { thrown: Some(Vec3::Y), follows_animation: true, ..frame };
    assert_eq!(advance(&mut course, &thrown, &mut Steady), Passed::Animated(Some(Steered::default())));
    assert_eq!(course.speed, 2.0);
    course.follow_way(Vec3::X, Vec3::Z, 0.5, &Traveler::default());
    assert_eq!((course.direction.z, course.turn.z), (FRAC_PI_2, 2.0));
}

#[test]
fn animations_take_over() {
    let mut drive = Drive::default();
    assert_eq!(drive.update(&Wishes::default(), false, true, false), None);
    let wishes = Wishes { moves: Some(true), ..Wishes::default() };
    assert_eq!(drive.update(&wishes, false, true, false), Some(Takeover::Animation));
    // Nobody is told twice.
    assert_eq!(drive.update(&wishes, false, false, false), None);
    let wishes = Wishes { may_turn: Some(true), ..wishes };
    assert_eq!(drive.update(&wishes, false, false, false), Some(Takeover::AnimationWithTurns));
}
