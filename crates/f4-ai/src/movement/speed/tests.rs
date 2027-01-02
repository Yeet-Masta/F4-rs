//! Speeds worked out by hand.

use f4_core::formulas::movement::{Movement as Weights, SprintCost};
use f4_forms::movement::MovementType;
use glam::Vec3;

use super::{
    Freedom, Hindrances, Hold, Known, Legs, Runner, Seat, SpeedSettings, factor,
    feedback::{Feedback, FeedbackSettings, Passage, Seen},
    pace::{Paces, Trip},
    sprint::{Breath, Fuel, SprintSettings, Sprinter},
};
use crate::life::{Flight, KnockedDown, LifeState, Movement};
use f4_save::actor::Attention;

/// Walks at 100 and runs at 400 in each direction, and turns at 2.
fn movement() -> MovementType {
    let (go, turn) = ([0.0, 100.0, 400.0, 700.0], [2.0; 4]);
    MovementType {
        name: "Made up".to_owned(),
        speeds: [go, go, go, go, turn, turn, turn],
        float_height: 0.0,
        flight_angle_gain: 1.0,
    }
}

const HEALTHY: Hindrances = Hindrances {
    weapon_weight: 0.0,
    weapon_effect: 100.0,
    scale: 1.0,
    speed_percent: 100.0,
    turning_percent: 100.0,
    legs: Legs::Run,
};

fn changed(hindrances: Hindrances) -> MovementType {
    let mut movement = movement();
    hindrances.change(&mut movement, &SpeedSettings::default(), &Weights::default());
    movement
}

#[test]
fn hindrances_slow() {
    assert_eq!(changed(HEALTHY), movement());
    // The heaviest weapon takes half of the speed of running, and perks can take that away.
    let armed = Hindrances { weapon_weight: 150.0, ..HEALTHY };
    assert_eq!(changed(armed).speeds[2], [0.0, 100.0, 200.0, 700.0]);
    assert_eq!(changed(Hindrances { weapon_effect: 0.0, ..armed }).speeds[2], [0.0, 100.0, 400.0, 700.0]);
    assert_eq!(changed(Hindrances { scale: 0.5, speed_percent: 200.0, ..HEALTHY }), movement());
    assert_eq!(changed(Hindrances { legs: Legs::Walk, ..HEALTHY }).speeds[0], [0.0, 100.0, 100.0, 700.0]);
    let lame = changed(Hindrances { legs: Legs::Useless, turning_percent: 10.0, ..HEALTHY });
    assert_eq!((lame.speeds[3], lame.speeds[6], lame.flight_angle_gain), ([0.0; 4], [1.0; 4], 0.5));
    assert_eq!([factor(0.0), factor(-50.0)], [1.0, 0.5]);
}

#[test]
fn legs_decide_about_running() {
    let settings = SpeedSettings::default();
    let runner = Runner {
        is_player: false,
        crippled_legs: 0,
        moves_regardless: false,
        swims_in_power_armor: false,
        is_overloaded: false,
        runs_overloaded: false,
        held_weight: None,
        has_controls: true,
    };
    let legs = |crippled_legs| Runner { crippled_legs, ..runner }.legs(&settings);
    assert_eq!([0, 1, 2].map(legs), [Legs::Run, Legs::Walk, Legs::Useless]);
    let player = Runner { is_player: true, crippled_legs: 2, ..runner };
    assert_eq!(player.legs(&settings), Legs::Walk);
    let holds = |weight| Runner { is_player: true, held_weight: Some(weight), ..runner }.can_run(&settings);
    assert_eq!([75.0, 75.1].map(holds), [true, false]);
}

#[test]
fn who_is_held_has_no_speed() {
    let hold = Hold {
        is_player: false,
        is_held: false,
        life: LifeState::Alive,
        knocked: KnockedDown::No,
        is_fixed: false,
        moves_regardless: false,
        seat: Seat::None,
        is_on_moving_thing: false,
    };
    assert_eq!(hold.freedom(), Freedom::Free);
    assert_eq!(Hold { is_on_moving_thing: true, ..hold }.freedom(), Freedom::Turn);
    assert_eq!(Hold { is_on_moving_thing: true, is_player: true, ..hold }.freedom(), Freedom::Free);
    assert_eq!(Hold { seat: Seat::Furniture, ..hold }.freedom(), Freedom::None);
    assert_eq!(Hold { seat: Seat::Mount, ..hold }.freedom(), Freedom::Free);
    let lies = Hold { knocked: KnockedDown::Down, ..hold };
    assert_eq!([lies, Hold { moves_regardless: true, ..lies }].map(|it| it.freedom()), [Freedom::None, Freedom::Free]);

    let mut speeds = movement().speeds;
    Freedom::Turn.limit(&mut speeds);
    assert_eq!([speeds[0], speeds[6]], [[0.0; 4], [2.0; 4]]);
}

#[test]
fn only_those_close_by_are_remembered() {
    let mut known = Known::default();
    known.set(Some(movement()), Attention::MiddleHigh);
    assert_eq!(known.get(), None);
    known.set(Some(MovementType::default()), Attention::High);
    assert_eq!(known.get(), None);
    known.set(Some(movement()), Attention::High);
    assert_eq!(known.get(), Some(&movement()));
    assert_eq!(Known::default().float_height(Some(Attention::Low), || None), 96.0);
}

#[test]
fn paces_lie_between_walking_and_running() {
    let (paces, top) = (Paces::default(), movement().speeds);
    let pace = |movement| paces.usual(movement);
    let all = [Movement::WALKS, Movement::WALKS_FAST, Movement::JOGS, Movement::RUNS];
    assert_eq!(all.map(pace), [1.0, 1.25, 1.5, 2.0]);
    // Three quarters of the way from 100 to 400.
    assert_eq!([324.9, 325.0].map(|speed| paces.is_running(speed, &top)), [false, true]);
    assert_eq!(paces.animated(Movement::JOGS, Some([0.0, 0.0, 175.0, 0.0]), Some(&top)), 1.25);
}

#[test]
fn trips_go_on_by_distance() {
    let trip = Trip {
        movement: Movement::WALKS,
        life: LifeState::Alive,
        flight: Flight::None,
        fights: false,
        wanted: None,
        is_forced_to_run: false,
        is_alarmed: false,
        only_travels: false,
        distance: 50.0,
        near: 10.0,
        far: 100.0,
    };
    let runs = |trip: Trip| trip.movement().contains(Movement::RUNS);
    // Between both distances, everybody goes on as before.
    assert!(!runs(trip) && runs(Trip { movement: Movement::RUNS, ..trip }));
    assert!(runs(Trip { distance: 101.0, ..trip }) && !runs(Trip { movement: Movement::RUNS, distance: 9.0, ..trip }));
    assert_eq!(Trip { life: LifeState::Unconscious, fights: true, ..trip }.movement(), Movement::empty());
}

#[test]
fn sprints_cost_points() {
    let player = Sprinter {
        is_player: true,
        sprints: true,
        is_overloaded: false,
        runs_overloaded: false,
        pace: 2.0,
        rides: false,
        is_invulnerable: false,
        carries_player: false,
        fuel: Fuel::Battery,
        weight: 10.0,
        endurance: 5.0,
    };
    let cost = |sprinter: Sprinter| sprinter.cost(0.5, &SprintSettings::default(), &SprintCost::default());
    assert_eq!(cost(player), Some(7.5));
    assert_eq!(cost(Sprinter { fuel: Fuel::ActionPoints, ..player }), Some(7.5));
    assert_eq!(cost(Sprinter { is_player: false, ..player }), None);
    assert_eq!(cost(Sprinter { sprints: false, is_overloaded: true, runs_overloaded: true, ..player }), Some(7.5));
    assert_eq!(Breath::after(Fuel::ActionPoints, 1.0, 0.0), Some(Breath::Out { gasps: true }));
    assert_eq!(Breath::after(Fuel::Battery, 0.0, 0.0), None);
}

#[test]
fn animations_hear_of_walls() {
    let settings = FeedbackSettings::default();
    let passage =
        Passage { wanted: Vec3::new(0.0, 10.0, 0.0), got: Vec3::new(0.0, 10.0, 0.0), direction: 0.0, heading: 0.0 };
    let mut feedback = Feedback::default();
    assert_eq!(feedback.next(&passage, 0.1, &settings), Some(Seen { speed: 100.0, direction: 0.0 }));
    assert_eq!(feedback, Feedback(0.1));
    // 2 units less in a tenth of a second are 20 less per second, which is too little. 5 are not.
    feedback.next(&Passage { got: Vec3::new(0.0, 8.0, 0.0), ..passage }, 0.1, &settings);
    assert_eq!(feedback, Feedback(0.2));
    feedback.next(&Passage { got: Vec3::new(0.0, 5.0, 0.0), ..passage }, 0.1, &settings);
    assert_eq!(feedback, Feedback(0.0));
    assert_eq!([0.0, f32::NAN].map(|seconds| feedback.next(&passage, seconds, &settings)), [None; 2]);
}
