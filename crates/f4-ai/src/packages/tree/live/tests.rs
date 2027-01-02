//! What one can check by hand. That people do the same as in the game is tested in `f4-oracle`.

use std::f32::consts::TAU;

use f4_core::{
    formulas::activities::{DailyRoutine, Routine},
    random::Random,
};
use f4_forms::{FormId, Link, package::Procedure};
use f4_navigation::{Footing, PathPoint};
use f4_save::{FormNumbers, Reader, Writer};
use glam::Vec3;

use super::{
    FoundPath,
    meal::Meal,
    sandbox::{Options, Preferences, appointment::Appointments, is_smooth, lets_chat},
};
use crate::packages::inputs::{Inputs, Value};

/// A day without chance: to bed at 22 for 8 hours, and meals of a quarter of an hour at 7, 12 and 18.
fn routine() -> DailyRoutine {
    DailyRoutine {
        sleep_start_min: 22.0,
        sleep_start_max: 22.0,
        sleep_duration_min: 8.0,
        sleep_duration_max: 8.0,
        breakfast_min: 7.0,
        breakfast_max: 7.0,
        lunch_min: 12.0,
        lunch_max: 12.0,
        dinner_min: 18.0,
        dinner_max: 18.0,
        meal_duration_min: 0.25,
        meal_duration_max: 0.25,
    }
}

fn planned(mut appointments: Appointments, day: u32, hour: f32) -> (Option<Routine>, u32, f32) {
    appointments.plan(day, hour, &routine(), &mut Random::new(1));
    (appointments.routine, appointments.day, appointments.start)
}

#[test]
fn the_next_appointment_is_the_first_of_the_day() {
    let none = Appointments::default();
    assert_eq!(planned(none, 5, 1.0), (Some(Routine::Breakfast), 5, 7.0));
    assert_eq!(planned(none, 5, 8.0), (Some(Routine::Lunch), 5, 12.0));
    assert_eq!(planned(none, 5, 20.0), (Some(Routine::Sleep), 5, 22.0));
    assert_eq!(planned(none, 5, 12.125), (Some(Routine::Lunch), 5, 12.0), "it is time for it already");
}

#[test]
fn nights_go_on_after_midnight() {
    let night = Appointments { routine: Some(Routine::Sleep), day: 5, start: 22.0, duration: 8.0 };
    assert_eq!(night.current(5, 21.75), None);
    assert_eq!(night.current(5, 22.0), Some(Routine::Sleep));
    assert_eq!(night.current(6, 5.75), Some(Routine::Sleep));
    assert_eq!(night.current(6, 6.0), None);
    assert!(night.is_over(6, 6.0) && !night.is_over(6, 5.75));
    assert_eq!(planned(night, 6, 5.0), (Some(Routine::Sleep), 5, 22.0), "nobody plans while they sleep");
    assert_eq!(planned(night, 6, 6.5), (Some(Routine::Breakfast), 6, 7.0));
}

#[test]
fn appointments_without_an_end_do_not_take_forever() {
    let endless = Appointments { routine: Some(Routine::Sleep), day: 0, start: 0.0, duration: f32::INFINITY };
    assert!(!endless.is_over(0, 1.0));
}

fn options(given: &[(usize, Value)]) -> (Options, bool) {
    let (mut procedure, mut inputs) = (Procedure::default(), Inputs::default());
    procedure.inputs = vec![None; 16];
    for (number, (place, value)) in (0_u8..).zip(given) {
        procedure.inputs[*place] = Some(number);
        inputs.set(number, value.clone());
    }
    (Options::new(&procedure, &inputs, 50, &Preferences::default()), lets_chat(&procedure, &inputs))
}

#[test]
fn inputs_say_what_people_can_do() {
    let (nothing, chats) = options(&[]);
    assert_eq!(nothing.pastimes, Default::default());
    assert!(!chats);
    assert_eq!((nothing.energy, nothing.stroll, nothing.above, nothing.below), (50.0, 200.0, 150.0, -50.0));

    let (sits, chats) = options(&[(5, Value::Bool(true)), (3, Value::Bool(true)), (8, Value::Float(20.0))]);
    assert!(sits.pastimes.sitting && sits.pastimes.special_furniture && !sits.pastimes.eating);
    assert!(chats);
    assert_eq!(sits.energy, 20.0);

    let (only_sits, _) = options(&[(5, Value::Bool(true)), (9, Value::Bool(false))]);
    assert!(only_sits.pastimes.sitting && !only_sits.pastimes.special_furniture);

    let (levels, _) = options(&[(14, Value::Float(-80.0)), (15, Value::Float(30.0))]);
    assert_eq!((levels.above, levels.below), (80.0, -30.0), "the sign does not matter");
}

/// A way along the y axis, with as many points as positions.
fn way(positions: &[f32]) -> FoundPath {
    let point = |&y: &f32| PathPoint {
        footing: Footing::Unknown,
        position: Vec3::new(0.0, y, 0.0),
        tangent: Vec3::ZERO,
        is_in_water: false,
        action: None,
        is_not_loaded: false,
    };
    FoundPath { points: positions.iter().map(point).collect(), starts: Vec::new() }
}

#[test]
fn smooth_ways_are_long_and_end_in_the_right_direction() {
    let preferences = Preferences::default();
    // Who stands at first needs 60 and 25 more.
    assert!(is_smooth(&way(&[0.0, 50.0, 85.0]), 0.0, false, &preferences));
    assert!(!is_smooth(&way(&[0.0, 50.0, 84.0]), 0.0, false, &preferences));
    // The direction can be 0.18 off, either way.
    assert!(is_smooth(&way(&[0.0, 100.0]), 0.17, false, &preferences));
    assert!(is_smooth(&way(&[0.0, 100.0]), -0.17, false, &preferences));
    assert!(!is_smooth(&way(&[0.0, 100.0]), 0.19, false, &preferences));
    // A full turn does not matter, but two do, as in the original.
    assert!(is_smooth(&way(&[0.0, 100.0]), TAU, false, &preferences));
    assert!(!is_smooth(&way(&[0.0, 100.0]), 2.0 * TAU, false, &preferences));
}

#[test]
fn who_leaves_furniture_is_led_by_its_animation() {
    let preferences = Preferences::default();
    let leaves = |position: f32, heading| {
        let starts = vec![(Vec3::new(0.0, position, 0.0), Some(heading))];
        FoundPath { starts, ..way(&[0.0, 70.0]) }
    };
    // They walk already, so 60 is enough.
    assert!(is_smooth(&leaves(0.0, 0.6), 0.0, true, &preferences));
    assert!(!is_smooth(&leaves(0.0, 0.8), 0.0, true, &preferences), "they would have to turn");
    assert!(!is_smooth(&leaves(5.0, 0.0), 0.0, true, &preferences), "the way begins elsewhere");
    assert!(!is_smooth(&leaves(0.0, 0.0), 0.0, false, &preferences), "they stand");
}

#[test]
fn meals_take_nine_bytes() {
    let meal = Meal { food: Some(Link::new(FormId(0x1234))), kind: 14, has_eaten: true, pretends: false };
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    meal.save(&mut writer);
    let bytes = writer.finish();
    // A form of the first plugin, with the highest byte first, and a number of four bytes.
    assert_eq!(bytes, [0x40, 0x12, 0x34, 14, 0, 0, 0, 1, 0]);
    let mut reader = Reader::new(&bytes, &numbers, 68);
    assert_eq!(Meal::load(&mut reader).unwrap(), meal);
    assert!(Meal::load(&mut Reader::new(&bytes[..8], &numbers, 68)).is_err());
}
