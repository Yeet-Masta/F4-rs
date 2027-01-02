//! Steps of a rest.

use std::{cell::RefCell, ffi::c_void};

use f4_gameplay::player::resting::{
    Kind, Resting, SavesAfterRest,
    passing::{Loneliness, Passing, RestDeed, pass_hours},
};
use f4_oracle::game::game;
use f4_world::calendar::{Calendar, RestPace};

use crate::{
    original::{Address, Choices, MANY_USERS, begin, get, memory, put},
    stand_ins::{Restored, flag, global, nothing, place, set_flag},
};

#[derive(Clone, Debug, PartialEq)]
enum Did {
    Deed(RestDeed),
    /// The clocks of the game and of the people go on.
    Clock(f32),
    /// A part of what stands for the deed before.
    Part(&'static str),
    IsOver,
}

thread_local! {
    static DID: RefCell<Vec<Did>> = const { RefCell::new(Vec::new()) };
    static TIME_SCALE: RefCell<f32> = const { RefCell::new(20.0) };
}

fn note(did: Did) {
    DID.with_borrow_mut(|all| all.push(did));
}

mod answers {
    use super::*;

    pub unsafe extern "win64" fn end_cast() {
        note(Did::Deed(RestDeed::EndCast));
    }

    pub unsafe extern "win64" fn time_scale() -> f32 {
        TIME_SCALE.with_borrow(|scale| *scale)
    }

    pub unsafe extern "win64" fn clock() -> f32 {
        100.0
    }

    pub unsafe extern "win64" fn set_clock(_: Address, seconds: f32) {
        note(Did::Clock(seconds - 100.0));
    }

    pub unsafe extern "win64" fn calendar(_: Address, seconds: f32) {
        note(Did::Clock(seconds));
    }

    pub unsafe extern "win64" fn packages(_: Address, seconds: f32, only_packages: bool) {
        assert!(only_packages);
        note(Did::Deed(RestDeed::LiveNear(seconds)));
    }

    /// The one person who is near.
    pub unsafe extern "win64" fn person(_: *const u32, found: *mut Address) -> bool {
        let person = memory(0x200);
        put(person, 0x28, MANY_USERS);
        // SAFETY: the game passes a place for a person.
        unsafe { found.write(person) };
        true
    }

    pub unsafe extern "win64" fn movement(_: Address, seconds: f32) {
        assert_eq!(DID.with_borrow(|did| did.last().cloned()), Some(Did::Deed(RestDeed::LiveNear(seconds))));
        note(Did::Part("movement"));
    }

    pub unsafe extern "win64" fn farther(_: Address, seconds: f32, is_asleep: bool, levels: u32) {
        assert!(is_asleep);
        note(Did::Deed(match levels {
            6 => RestDeed::LiveFarther(seconds),
            1 => RestDeed::LiveFar(seconds),
            _ => panic!("people of other levels: {levels}"),
        }));
    }

    pub unsafe extern "win64" fn affect(_: Address, seconds: f32) {
        note(Did::Deed(RestDeed::Affect(seconds)));
    }

    pub unsafe extern "win64" fn heal(_: Address, seconds: f32) {
        note(Did::Deed(RestDeed::Heal(seconds)));
    }

    pub unsafe extern "win64" fn limbs(_: Address, _: f32) {
        note(Did::Part("limbs"));
    }

    pub unsafe extern "win64" fn sky(_: Address, _: f32) {
        note(Did::Deed(RestDeed::UpdateSky));
    }

    pub unsafe extern "win64" fn crimes(_: Address) {
        note(Did::Deed(RestDeed::ReportCrimes));
    }

    pub unsafe extern "win64" fn effects(_: Address, seconds: f32) {
        note(Did::Deed(RestDeed::EndEffects(seconds)));
    }

    pub unsafe extern "win64" fn attacks(_: Address, seconds: f32) {
        note(Did::Deed(RestDeed::FinishAttacks(seconds)));
    }

    pub unsafe extern "win64" fn wake_up(me: Address) {
        put(me, place::REST, 0_u32);
        note(Did::IsOver);
    }
}

/// What the original does for our deeds.
fn expected(deed: RestDeed) -> Vec<Did> {
    let part = match deed {
        RestDeed::LiveNear(_) => Some("movement"),
        RestDeed::Heal(_) => Some("limbs"),
        _ => None,
    };
    std::iter::once(Did::Deed(deed)).chain(part.map(Did::Part)).collect()
}

/// 300 rests to the end, with steps and time scales that mods may have.
#[test]
#[ignore = "needs the game in private/"]
fn time_goes_by_in_the_same_way() {
    const STEP: usize = 0x1_40ea_1240;
    const PACE: usize = 0x1_4371_c398;
    const FAR: usize = 0x1_45ac_8ae4;
    const FORBIDS_WAITING: (usize, u8) = (0xcf2, 1 << 1);
    let mut game = game();
    let _replaced = Restored::replace(
        &mut game,
        &[
            (0x1_40e1_3670, answers::end_cast as *const c_void),
            (0x1_40d1_dc90, answers::time_scale as *const c_void),
            (0x1_40f0_93c0, answers::clock as *const c_void),
            (0x1_40f0_93d0, answers::set_clock as *const c_void),
            (0x1_40f0_5520, nothing as *const c_void),
            (0x1_40d1_d850, answers::calendar as *const c_void),
            (0x1_40f0_c0d0, answers::packages as *const c_void),
            (0x1_4002_3740, answers::person as *const c_void),
            (0x1_40d7_c920, answers::movement as *const c_void),
            (0x1_40f0_49a0, answers::farther as *const c_void),
            (0x1_40c6_c7d0, answers::affect as *const c_void),
            (0x1_40df_6270, answers::heal as *const c_void),
            (0x1_40df_6370, answers::limbs as *const c_void),
            (0x1_4064_da60, answers::sky as *const c_void),
            (0x1_40f0_b2a0, answers::crimes as *const c_void),
            (0x1_40e1_47e0, answers::effects as *const c_void),
            (0x1_40d3_bef0, answers::attacks as *const c_void),
            (0x1_40e9_96f0, answers::wake_up as *const c_void),
        ],
    );
    let mut choices = Choices::new(11);
    let mut passing = Passing::default();
    // SAFETY: a number of the game.
    unsafe { game.global::<u32>(FAR).write(0) };
    for round in 0..300 {
        begin();
        let (me, people, cells) = (memory(0x1000), memory(0x400), memory(0x200));
        let pace = RestPace { seconds_per_step: choices.one_of(&[900, 900, 60, 7000, 1234]) };
        let time_scale = choices.one_of(&[20.0, 20.0, 1.0, 7.7]);
        TIME_SCALE.replace(time_scale);
        let hours = 1 + choices.0.below(24);
        // SAFETY: variables of the game with these types.
        unsafe {
            game.global::<i32>(PACE).write(pace.seconds_per_step);
            game.global::<Address>(global::PEOPLE).write(people);
            game.global::<Address>(global::CELLS).write(cells);
        }
        put(people, 0x40, memory(0x10));
        put(people, 0x50, 1_u32);
        put(me, place::REST, hours * 3600);
        let mut resting = Resting::default();
        resting.begin(Kind::Sleep, hours.cast_signed(), 0.0);
        let mut calendar = Calendar::default();
        calendar.time_scale = time_scale;
        for step in 0.. {
            let around = Loneliness {
                is_moving: choices.one_in(6),
                is_waiting_forbidden: choices.one_in(6),
                nobody_acts: choices.one_in(6),
            };
            set_flag(me, place::MOVES, around.is_moving);
            set_flag(me, FORBIDS_WAITING, around.is_waiting_forbidden);
            put(people, 0x214, [!around.nobody_acts, true]);
            DID.take();
            // SAFETY: the signature is that of the original, and everything that it asks is there.
            unsafe { game.function::<unsafe extern "win64" fn(Address)>(STEP)(me) };
            assert_eq!(flag(me, place::MOVES), around.is_moving);

            let done = passing.go_on(&mut resting, &mut calendar, &pace, around);
            let seconds = pace.seconds_per_step as f32 / time_scale;
            let mut ours: Vec<_> = done.deeds.into_iter().flat_map(expected).collect();
            // The clock of the people is not as precise.
            ours.splice(1..1, [Did::Clock(100.0 + seconds - 100.0), Did::Clock(seconds)]);
            ours.extend(done.is_over.then_some(Did::IsOver));
            assert_eq!(ours, DID.take(), "rest {round}, step {step}");
            if done.is_over {
                break;
            }
            assert!(get::<u32>(me, place::REST) > 0);
        }
        assert!(resting.rest.is_none());
    }
}

/// Hours that scripts let go by at once, up to the last step.
#[test]
#[ignore = "needs the game in private/"]
fn hours_go_by_at_once() {
    const PASS: usize = 0x1_40e9_9870;
    thread_local! {
        static LEFT: RefCell<(u32, Vec<String>)> = RefCell::default();
    }
    unsafe extern "win64" fn wait(me: Address, hours: u32) {
        put(me, place::REST, hours * 3600);
        LEFT.with_borrow_mut(|(_, said)| said.push(format!("waits with saving {}", saves())));
    }
    unsafe extern "win64" fn step(me: Address) {
        let left = get::<u32>(me, place::REST);
        put(me, place::REST, left.saturating_sub(900));
        LEFT.with_borrow_mut(|(steps, said)| {
            *steps += 1;
            if left <= 900 {
                said.push(format!("gets up with saving {}", saves()));
            }
        });
    }
    unsafe extern "win64" fn sky() -> Address {
        memory(0x400)
    }
    /// Whether the game saves after waiting.
    fn saves() -> bool {
        // SAFETY: a byte of the game.
        unsafe { *(0x1_4378_25e0 as *const bool) }
    }
    let mut game = game();
    let _replaced = Restored::replace(
        &mut game,
        &[
            (0x1_41c9_1e10, nothing as *const c_void),
            (0x1_40e9_9650, wait as *const c_void),
            (0x1_40ea_1240, step as *const c_void),
            (0x1_4012_8cb0, sky as *const c_void),
        ],
    );
    for hours in [1_i32, 3, 24] {
        begin();
        let me = memory(0x1000);
        // SAFETY: a variable of the game with this type, and the signature is that of the original.
        unsafe {
            game.global::<Address>(global::PLAYER).write(me);
            game.function::<unsafe extern "win64" fn(Address, i32, bool)>(PASS)(me, hours, false);
        }
        let (mut resting, mut passing, mut calendar) = (Resting::default(), Passing::default(), Calendar::default());
        let pace = RestPace { seconds_per_step: 900 };
        let steps = pass_hours(hours, &mut resting, &mut passing, &mut calendar, &pace, Loneliness::default());
        let (theirs, said) = LEFT.take();
        assert_eq!(steps.len(), theirs as usize);
        assert_eq!(steps.iter().position(|step| step.is_over), Some(steps.len() - 1));
        // What should keep the game from saving is over before anybody gets up.
        assert_eq!(said, ["waits with saving false", "gets up with saving true"]);
        let after_waiting = SavesAfterRest { after_sleep: true, after_waiting: true };
        assert!(resting.get_up(&after_waiting, false).saves);
    }
}
