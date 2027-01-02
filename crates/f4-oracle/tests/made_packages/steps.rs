//! Which steps packages of older kinds have, and what people do for each.

use std::ffi::c_void;

use f4_ai::packages::{
    old::steps::{Chore, Detail, Step, chore},
    rules::kind::{Action, Kind},
};
use f4_core::random::Random;
use f4_oracle::game::Game;
use f4_save::actor::Attention;

use super::{
    stage::{Object, World, apply, call, read, room, stage, things, write},
    stubs::{Call, answer, calls, fake, reset, stub, stubs, with_stubs},
};

/// The table of the game, which has a list for each action.
const STEPS: usize = 0x1_4379_7790;

#[test]
#[ignore = "needs the game's executable"]
fn actions_have_the_same_steps() {
    let _game = stage();
    for &action in Action::ALL {
        let list: Object = read(STEPS, action.number() as usize * 8);
        for place in 0..=action.step_list().len() {
            let step = Step::ALL[read::<u32>(list, place * 4) as usize];
            assert_eq!(action.step_at(place as u32), step, "{action:?}, step {place}");
        }
        assert_eq!(action.steps() as usize, action.step_list().len());
    }
}

/// Which function of the game does a step, and its third argument if that matters. Nothing if none does it like this.
fn doer(step: Step, detail: Detail) -> Option<(usize, Option<u8>)> {
    use Detail as D;
    use Step as S;
    Some(match (step, detail) {
        (S::Travel, D::Full | D::Middle) => (0x1_40e2_ad80, None),
        (S::Wander, D::Full) => (0x1_40e5_ef50, None),
        (S::Activate, D::Full) => (0x1_40e5_5980, Some(1)),
        (S::Activate, D::Middle) => (0x1_40e8_0ba0, Some(1)),
        (S::Activate, D::Low) => (0x1_40e2_fb40, Some(1)),
        (S::TravelToTarget, D::Full) => (0x1_40e5_5980, Some(0)),
        (S::TravelToTarget, D::Middle) => (0x1_40e8_0ba0, Some(0)),
        (S::TravelToTarget, D::Low) => (0x1_40e2_fb40, Some(0)),
        (S::Acquire, D::Full) => (0x1_40e5_d6f0, None),
        (S::Acquire, D::Middle) => (0x1_40e8_1200, None),
        (S::Acquire, D::Low) => (0x1_40e3_0080, None),
        (S::Sleep, D::Full) => (0x1_40e5_fc50, None),
        (S::Eat, D::Full) => (0x1_40e5_90c0, None),
        (S::Eat, D::Middle) => (0x1_40e8_2780, None),
        (S::Follow, D::Full | D::Middle) => (0x1_40e2_a9e0, Some(1)),
        (S::Follow | S::Accompany, D::Low) => (0x1_40e2_ee10, None),
        (S::Accompany, D::Full) => (0x1_40e5_dcd0, None),
        (S::Accompany, D::Middle) => (0x1_40e7_e530, Some(1)),
        (S::Escort, D::Middle) => (0x1_40e8_1880, None),
        (S::Escort, D::Low) => (0x1_40e3_0a70, None),
        (S::Alarm, D::Full) => (0x1_40e5_7da0, None),
        (S::Alarm, D::Middle) => (0x1_40e8_15b0, None),
        (S::Alarm, D::Low) => (0x1_40e3_02e0, None),
        (S::Flee, _) => (0x1_40e2_aa30, None),
        (S::Dialogue, D::Middle) => (0x1_40e8_3100, None),
        (S::Pursue, D::Full | D::Middle) => (0x1_40e2_aa10, Some(0)),
        (S::Pursue, D::Low) => (0x1_40e2_f020, Some(0)),
        (S::Greet, D::Full) => (0x1_40e2_aaa0, None),
        (S::CreateFollow, D::Full) => (0x1_40e5_ebc0, None),
        (S::CreateFollow, D::Middle | D::Low) => (0x1_40e2_9f90, None),
        (S::ObserveCombat, D::Full) => (0x1_40e3_abd0, None),
        (S::GreetDead, D::Full) => (0x1_40e5_c830, None),
        (S::Warn, D::Full) => (0x1_40e5_e6f0, None),
        (S::GetUp, D::Full | D::Middle) => (0x1_40e7_3480, None),
        (S::Mount, D::Full) => (0x1_40e5_d4b0, None),
        (S::Dismount, D::Full) => (0x1_40e5_d640, None),
        (S::Notify, D::Full) => (0x1_40e7_c950, None),
        (S::UseItemAt, D::Full) => (0x1_40e5_7110, None),
        (S::UseItemAt | S::UseWeapon, D::Low) => (0x1_40e3_0010, None),
        (S::VampireFeed, D::Full) => (0x1_40e3_6910, None),
        (S::WaitInAmbush, D::Full) => (0x1_40e5_8310, None),
        (S::WaitInAmbush, D::Low) => (0x1_40e3_0650, None),
        (S::Surface, D::Full) => (0x1_40e5_aa80, None),
        (S::FleeWithoutCombat, D::Full) => (0x1_40e5_4a30, None),
        (S::FleeWithoutCombat, D::Middle) => (0x1_40e8_0940, None),
        (S::FleeWithoutCombat, D::Low) => (0x1_40e2_fa20, None),
        (S::RemoveWornItems, D::Full | D::Middle) => (0x1_40e7_00a0, Some(1)),
        (S::ClearMountPosition, D::Full) => (0x1_40e5_b050, None),
        (S::AvoidReference, D::Full) => (0x1_40e5_b800, None),
        (S::AvoidReference, D::Low) => (0x1_40e3_10b0, None),
        (S::TakeBackItem, D::Full) => (0x1_40e5_e190, None),
        (S::UseIdleMarker, D::Full) => (0x1_40e5_d180, None),
        (S::BumpReaction, D::Full) => (0x1_40e5_bbe0, None),
        (S::Guard, D::Full) => (0x1_40e4_7d80, None),
        (S::DialogueActivate, D::Full) => (0x1_40e5_a200, None),
        (S::DialogueActivate, D::Middle) => (0x1_40e8_33e0, None),
        (S::DialogueActivate, D::Low) => (0x1_40e2_fb40, Some(1)),
        (S::MovementBlocked, D::Full) => (0x1_40e8_17d0, None),
        (S::CannibalFeed, D::Full) => (0x1_40e3_7560, None),
        (S::Custom, D::Full) | (S::Done, D::Low) => (0x1_40e3_07b0, Some(0)),
        (S::Land, D::Full) => (0x1_40e5_5020, None),
        (S::Land, D::Low) => (0x1_40e2_fb20, None),
        (S::ClearPowerArmorExit, D::Full) => (0x1_40e5_b540, None),
        _ => return None,
    })
}

/// Whether the function for a frame does a step itself.
fn is_part_of_frame(step: Step, detail: Detail) -> bool {
    matches!((step, detail), (Step::Travel, Detail::Low) | (Step::Wait | Step::DoNothing | Step::Done, _))
}

/// The game goes on with another step.
const GO_ON: usize = 0x1_40e2_a800;
const END_INTERRUPTION: usize = 0x1_40d8_92e0;

/// What the game asks in each frame, or does for every step.
const QUESTIONS: [usize; 4] = [0x1_40e7_6f60, 0x1_40e4_b750, 0x1_40e4_a620, 0x1_40e4_65d0];

/// A frame of the game for somebody whose package has only this step. Gives what the game called.
fn frame(game: &Game, attention: Attention, step: Step) -> Vec<Call> {
    /// Where the class of somebody has whether they have a model.
    const MODEL: usize = 0x460;

    reset();
    for (question, value) in [
        // They can do the package, and are not on a way.
        (0x1_40e2_cc80, 1),
        (0x1_40da_f7e0, 1),
        // What the game does when a package ends is not for here.
        (0x1_40d7_3dd0, 99),
        (0x1_40e7_5370, room(1)),
        (0x1_4006_b2a0, room(0x400)),
        (MODEL, 1),
    ] {
        answer(question, value);
    }
    let person = fake(0x100, &[(MODEL, stub::<MODEL> as *const c_void)]);
    let (process, package, cell) = (room(0x40), fake(0x20, &[]), room(0x20));
    answer(0x1_40e2_a710, package);
    answer(0x1_40da_8e60, package);
    write(person, 0xb8, cell);
    // The part of somebody that knows how they are has a class of its own.
    write(person, 0x128, read::<Object>(fake(1, &[]), 0));
    write(person, 0x300, process);
    write(cell, 0x44, if attention == Attention::High { 8_u8 } else { 4 });
    let parts = [1, 0x98, 0xb4].map(room);
    for (place, part) in parts.into_iter().enumerate().take(3 - attention as usize) {
        write(process, place * 8, part);
    }
    write(process, 0x20, package);
    write(process, 0xbc, things().handles[2]);
    write(package, 0x24, Kind::Escort.number());
    write(package, 0x40, room(4));
    let update = match attention {
        Attention::High => 0x1_40e4_bab0,
        Attention::MiddleHigh => 0x1_40e7_d130,
        Attention::MiddleLow => 0x1_40e2_d800,
        Attention::Low => 0x1_40e2_e200,
    };
    // The first action has this step alone.
    let list = room(1);
    write(list, 0, [step as u32, Step::Done as u32]);
    let first: Object = read(STEPS, 0);
    write(STEPS, 0, list);
    call!(game, update, fn(Object, Object), process, person);
    write(STEPS, 0, first);
    calls().into_iter().filter(|call| !QUESTIONS.contains(&call.function)).collect()
}

#[test]
#[ignore = "needs the game's executable"]
fn people_do_the_same_for_each_step() {
    let mut game = stage();
    let mut world = World::new(&mut Random::new(1));
    for thing in &mut world.things {
        (thing.is_gone, thing.is_deleted, thing.is_disabled) = (false, false, false);
    }
    apply(&world);
    // Everybody who does a step for the game.
    let details = [Detail::Full, Detail::Middle, Detail::Low];
    with_stubs(&mut game, AROUND_FRAMES, |game| {
        for attention in [Attention::High, Attention::MiddleHigh, Attention::MiddleLow, Attention::Low] {
            for &step in Step::ALL {
                let calls = frame(game, attention, step);
                let all = Step::ALL.iter().flat_map(|&step| details.map(|detail| (step, detail)));
                let called = |function: usize| calls.iter().find(|call| call.function == function);
                let goes_on = called(GO_ON).map(|call| call.arguments[2] as u32);
                let ends = called(END_INTERRUPTION).is_some();
                let chore = chore(step, attention);
                let message = format!("{step:?} for {attention:?}: {chore:?}, {calls:x?}");
                let expected = match chore {
                    Chore::Do(step, detail) => doer(step, detail),
                    Chore::GoOn(_) | Chore::EndInterruption | Chore::Nothing => None,
                };
                if let Some((function, argument)) = expected {
                    let call = called(function).unwrap_or_else(|| panic!("{message}"));
                    assert!(argument.is_none_or(|argument| call.arguments[2] as u8 == argument), "{message}");
                } else if let Chore::Do(step, detail) = chore {
                    assert!(is_part_of_frame(step, detail), "{message}");
                }
                for (step, detail) in all {
                    let Some((function, _)) = doer(step, detail) else { continue };
                    assert!(
                        called(function).is_none() || expected.is_some_and(|(doer, _)| doer == function),
                        "{message}"
                    );
                }
                match chore {
                    Chore::Do(..) => {}
                    Chore::GoOn(places) => assert_eq!((goes_on, ends), (Some(places), false), "{message}"),
                    Chore::EndInterruption => assert_eq!((goes_on, ends), (None, true), "{message}"),
                    Chore::Nothing => assert_eq!((goes_on, ends), (None, false), "{message}"),
                }
            }
        }
    });
}

/// What the game calls in a frame, without small functions that only read something.
const AROUND_FRAMES: &[(usize, *const c_void)] = stubs! {
    0x1_4002_4370 0x1_4006_b2a0 0x1_400b_4b70 0x1_400e_3d80 0x1_400f_73a0 0x1_400f_8b00 0x1_4015_2c90 0x1_4019_bef0
    0x1_402f_7b50 0x1_4031_5370 0x1_403f_b100 0x1_403f_f8a0 0x1_4040_d170 0x1_4040_f290 0x1_4042_d1b0 0x1_4047_c9a0
    0x1_404d_e3d0 0x1_4062_2bf0 0x1_406a_2e80 0x1_4071_7950 0x1_4071_7de0 0x1_4071_7ee0 0x1_4071_a150 0x1_4071_a3c0
    0x1_4071_a5e0 0x1_4071_b670 0x1_4071_b690 0x1_4071_c510 0x1_4071_c730 0x1_4071_e690 0x1_4072_6f10 0x1_409c_0af0
    0x1_409c_0b80 0x1_40ca_0c20 0x1_40ca_3110 0x1_40d1_dac0 0x1_40d1_dae0 0x1_40d7_1d40 0x1_40d7_20c0 0x1_40d7_3dd0
    0x1_40d7_3df0 0x1_40d7_e0e0 0x1_40d7_f140 0x1_40d7_f650 0x1_40d7_f6f0 0x1_40d8_12f0 0x1_40d8_92e0 0x1_40d8_9690
    0x1_40d9_04b0 0x1_40d9_6030 0x1_40d9_9110 0x1_40da_6e10 0x1_40da_74b0 0x1_40da_8870 0x1_40da_8e60 0x1_40da_a580
    0x1_40da_e3f0 0x1_40da_ea10 0x1_40da_eda0 0x1_40da_eec0 0x1_40da_f7c0 0x1_40da_f7e0 0x1_40da_f800 0x1_40da_f860
    0x1_40da_fad0 0x1_40db_8920 0x1_40df_f2b0 0x1_40e0_4080 0x1_40e1_bcd0 0x1_40e1_c650 0x1_40e2_17d0 0x1_40e2_3070
    0x1_40e2_8f80 0x1_40e2_9120 0x1_40e2_9280 0x1_40e2_9f90 0x1_40e2_a1b0 0x1_40e2_a1d0 0x1_40e2_a1f0 0x1_40e2_a210
    0x1_40e2_a310 0x1_40e2_a4f0 0x1_40e2_a670 0x1_40e2_a6a0 0x1_40e2_a710 0x1_40e2_a740 0x1_40e2_a770 0x1_40e2_a800
    0x1_40e2_a9e0 0x1_40e2_aa10 0x1_40e2_aa30 0x1_40e2_aaa0 0x1_40e2_ad80 0x1_40e2_adb0 0x1_40e2_add0 0x1_40e2_ba80
    0x1_40e2_baa0 0x1_40e2_bcb0 0x1_40e2_cc80 0x1_40e2_cd70 0x1_40e2_ce60 0x1_40e2_ee10 0x1_40e2_f020 0x1_40e2_fa20
    0x1_40e2_fb20 0x1_40e2_fb40 0x1_40e3_0010 0x1_40e3_0080 0x1_40e3_02e0 0x1_40e3_0650 0x1_40e3_07b0 0x1_40e3_0a70
    0x1_40e3_10b0 0x1_40e3_3e70 0x1_40e3_4610 0x1_40e3_58c0 0x1_40e3_5ef0 0x1_40e3_6910 0x1_40e3_7560 0x1_40e3_7930
    0x1_40e3_9c40 0x1_40e3_9e10 0x1_40e3_9fd0 0x1_40e3_a4d0 0x1_40e3_ab30 0x1_40e3_abd0 0x1_40e3_b170 0x1_40e3_bf50
    0x1_40e3_bfe0 0x1_40e3_cd00 0x1_40e4_3b10 0x1_40e4_54a0 0x1_40e4_65d0 0x1_40e4_7d80 0x1_40e4_95d0 0x1_40e4_a620
    0x1_40e4_ac30 0x1_40e4_b420 0x1_40e4_b750 0x1_40e5_4a30 0x1_40e5_5020 0x1_40e5_5980 0x1_40e5_7110 0x1_40e5_7da0
    0x1_40e5_8310 0x1_40e5_90c0 0x1_40e5_a200 0x1_40e5_aa80 0x1_40e5_b050 0x1_40e5_b540 0x1_40e5_b800 0x1_40e5_bbe0
    0x1_40e5_c830 0x1_40e5_d180 0x1_40e5_d4b0 0x1_40e5_d640 0x1_40e5_d6f0 0x1_40e5_dcd0 0x1_40e5_e190 0x1_40e5_e6f0
    0x1_40e5_ebc0 0x1_40e5_ef50 0x1_40e5_fc50 0x1_40e6_3060 0x1_40e6_7610 0x1_40e6_fe70 0x1_40e7_00a0 0x1_40e7_03c0
    0x1_40e7_2bb0 0x1_40e7_2c50 0x1_40e7_3480 0x1_40e7_38e0 0x1_40e7_4960 0x1_40e7_5370 0x1_40e7_6f60 0x1_40e7_7520
    0x1_40e7_96e0 0x1_40e7_a670 0x1_40e7_b970 0x1_40e7_c950 0x1_40e7_c9a0 0x1_40e7_e530 0x1_40e7_ec20 0x1_40e8_0940
    0x1_40e8_0ba0 0x1_40e8_1200 0x1_40e8_15b0 0x1_40e8_17d0 0x1_40e8_1880 0x1_40e8_2780 0x1_40e8_3100 0x1_40e8_33e0
    0x1_40e8_3950 0x1_40e9_9520 0x1_40eb_1840 0x1_40eb_18d0 0x1_40eb_2e80 0x1_412b_9d30 0x1_41b1_2e50
};
