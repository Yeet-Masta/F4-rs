//! What follows from a state alone, and from a few numbers.

use std::cell::{Cell, RefCell};

use f4_ai::life::{Life, LifeState, Protection, ResetGuard, full_recovery};
use f4_core::random::Random;
use f4_forms::{FormId, Link, actor_value::ActorValue};
use f4_oracle::game::game;

use super::{
    original::{Patch, at, place, prepare, write, zeros},
    stage::{Stage, chance, random_life, set_stage},
};

#[test]
#[ignore = "needs the game's executable"]
fn the_same_count_as_dead() {
    let mut game = game();
    let cast = prepare(&mut game);
    let stage = Stage::random(&mut Random::new(5));
    set_stage(stage.clone());
    let (actor, sounds) = (cast.actor(), zeros(0x40));
    for state in LifeState::ALL {
        assert_eq!(LifeState::from_number(state.number()), Some(state));
        let life = Life { state, ..random_life(&mut Random::new(5), &stage) };
        cast.set(&game, &stage, &life);
        for flag in [false, true] {
            // SAFETY: the functions have these signatures, and sounds have a flag there.
            unsafe {
                let ask =
                    |address| game.function::<unsafe extern "win64" fn(usize, bool) -> bool>(address)(actor, flag);
                let theirs = if flag { state.is_dead_for_good() } else { state.is_dead() };
                assert_eq!(ask(0x1_40d8_9d40), theirs, "{state:?}");
                write(sounds + 0x18, flag);
                let silences = game.function::<unsafe extern "win64" fn(usize, usize) -> bool>(0x1_40dc_d490);
                assert_eq!(silences(actor, sounds), state.silences(flag), "{state:?}");
                for is_essential in [false, true] {
                    for is_protected in [false, true] {
                        let flags = u32::from(is_essential) << 18 | u32::from(is_protected) << 19;
                        write(actor + place::OTHER_FLAGS, flags);
                        let protection = Protection { is_essential, is_protected };
                        assert_eq!(ask(0x1_40d7_1fa0), protection.holds(flag), "{protection:?}");
                    }
                }
            }
        }
    }
    assert_eq!(LifeState::from_number(9), None);
}

thread_local! {
    static HOURS: Cell<(f32, f32)> = const { Cell::new((0.0, 0.0)) };
    static GUARD: Cell<(ResetGuard, usize)> = const { Cell::new((ResetGuard {
        is_near: false, is_kept_by_save: false, is_in_quest: false, is_kept_by_script: false, is_zone_kept: false,
    }, 0)) };
}

extern "win64" fn hours(_: usize) -> f32 {
    HOURS.get().0
}

extern "win64" fn scale(_: usize) -> f32 {
    HOURS.get().1
}

#[test]
#[ignore = "needs the game's executable"]
fn deaths_are_as_long_ago() {
    const CLOCK: usize = 0x1_45ac_7a08;
    let mut game = game();
    let cast = prepare(&mut game);
    let _patch = Patch::stand_ins(&mut game, &[(0x1_40d1_dba0, hours as _), (0x1_40d1_dc90, scale as _)]);
    let mut random = Random::new(9);
    for case in 0..10_000 {
        let death_hour = if chance(&mut random, 5) { 0.0 } else { random.between(-10.0, 2_000.0) };
        let (now, scale) = (death_hour.max(0.0) + random.between(0.0, 500.0), random.between(1.0, 40.0));
        HOURS.set((now, scale));
        let clock = random.between(0.0, 10_000.0);
        // SAFETY: the process has the hour there, the game its clock, and the function has this signature.
        let theirs = unsafe {
            write(cast.process() + 0x9c, death_hour);
            *game.global::<f32>(CLOCK) = clock;
            let mut stamp = 0.0;
            let stamp_of = game.function::<unsafe extern "win64" fn(usize, &mut f32) -> *const f32>(0x1_40e2_bae0);
            *stamp_of(cast.process(), &mut stamp)
        };
        let life = Life { death_hour, ..Life::default() };
        // The game gives a moment on the clock of the AI.
        let ours = life.seconds_since_death(now, scale).map_or(f32::MIN, |seconds| clock - seconds);
        assert_eq!(theirs, ours, "case {case}: {death_hour}, {now}, {scale}");
    }
}

extern "win64" fn is_in_quest(_: usize) -> bool {
    GUARD.get().0.is_in_quest
}

extern "win64" fn zone(_: usize) -> usize {
    GUARD.get().1
}

/// Whether enough hours have passed is for `f4_world::cells::reset`.
extern "win64" fn hours_are_over(_: u32, _: u32, _: bool) -> bool {
    true
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_may_be_reset() {
    let mut game = game();
    let cast = prepare(&mut game);
    let _patch = Patch::stand_ins(
        &mut game,
        &[(0x1_403f_5e90, is_in_quest as _), (0x1_4047_f420, zone as _), (0x1_403b_c4e0, hours_are_over as _)],
    );
    let stage = Stage::random(&mut Random::new(5));
    set_stage(stage.clone());
    cast.set(&game, &stage, &random_life(&mut Random::new(5), &stage));
    let (actor, process, zone) = (cast.actor(), cast.process(), zeros(0x80));
    // Who does not think has the level -1, which is below all others, so they count as near.
    for level in [None, Some(0u8), Some(1), Some(2), Some(3)] {
        for bits in 0..1u32 << 5 {
            let bit = |place: u32| bits >> place & 1 == 1;
            let guard = ResetGuard {
                is_near: level.is_none_or(|level| level < 2),
                is_kept_by_save: bit(0),
                is_in_quest: bit(1),
                is_kept_by_script: bit(2),
                is_zone_kept: bit(3),
            };
            GUARD.set((guard, if bit(3) || bits & 1 == 1 { zone } else { 0 }));
            // SAFETY: the places of the original's fields, and the function has this signature.
            unsafe {
                write(actor + place::PROCESS, if level.is_some() { process } else { 0 });
                write(process + 0xdf, level.unwrap_or_default());
                write(actor + 0x18, u16::from(bit(0)) << 7);
                write(actor + place::MORE_FLAGS, u32::from(bit(2)) << 12);
                write(zone + ZONE_FLAGS, u8::from(bit(3)));
                let should = game.function::<unsafe extern "win64" fn(usize, u32, bool) -> bool>(0x1_40da_8700);
                assert_eq!(should(actor, 5, bit(4)), guard.allows(bit(4)), "{level:?}, {guard:?}");
            }
        }
    }
}

const ZONE_FLAGS: usize = 0x32;

thread_local! {
    /// The values of the game that matter, and what damage did to each.
    static DAMAGE: RefCell<Vec<(usize, f32)>> = const { RefCell::new(Vec::new()) };
    static RESTORED: RefCell<Vec<(usize, f32)>> = const { RefCell::new(Vec::new()) };
}

extern "win64" fn modifier(_: usize, layer: u32, info: usize) -> f32 {
    assert_eq!(layer, 2);
    DAMAGE.with_borrow(|damage| damage.iter().find(|(value, _)| *value == info).expect("a value that matters").1)
}

extern "win64" fn restore(_: usize, info: usize, amount: f32) {
    RESTORED.with_borrow_mut(|restored| restored.push((info, amount)));
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_is_restored() {
    const RECOVER: usize = 0x1_40d7_a370;
    const VALUES: usize = 0x1_4006_b1f0;
    /// Where those have health, radiation, and the conditions of limbs with their number.
    const HEALTH: usize = 0xd8;
    const RADIATION: usize = 0x1d0;
    const CONDITIONS: usize = 0x438;
    const CONDITION_COUNT: usize = 0x448;

    let mut game = game();
    let cast = prepare(&mut game);
    let _patch = Patch::originals(&[RECOVER]);
    let mut random = Random::new(31);
    // The game fills the list of conditions when it reads plugins. Any other values do as well.
    let limbs: Vec<usize> = game.actor_values()[40..52].iter().map(|value| value.address).collect();
    let values: Vec<usize> = {
        // SAFETY: the places of the original's fields, and the function has this signature.
        unsafe {
            let all = game.function::<unsafe extern "win64" fn(usize) -> usize>(VALUES)(0);
            write(all + CONDITIONS, limbs.as_ptr());
            write(all + CONDITION_COUNT, limbs.len() as u32);
            [at(all + HEALTH), at(all + RADIATION)].into_iter().chain(limbs.iter().copied()).collect()
        }
    };
    assert!(!limbs.contains(&values[0]) && !limbs.contains(&values[1]));
    // SAFETY: the table of the actor is a copy.
    unsafe {
        let table: usize = at(cast.actor() + place::VALUES);
        write(table + 0x38, modifier as *const ());
        write(table + 0x40, restore as *const ());
    }
    // Ours has numbers for them.
    let link = |place: usize| Link::<ActorValue>::new(FormId(place as u32));
    for case in 0..5_000 {
        let stage = Stage::random(&mut random);
        set_stage(stage.clone());
        cast.set(&game, &stage, &random_life(&mut random, &stage));
        let damage: Vec<f32> =
            values.iter().map(|_| if chance(&mut random, 3) { 0.0 } else { random.between(-80.0, 40.0) }).collect();
        DAMAGE.set(values.iter().copied().zip(damage.iter().copied()).collect());
        RESTORED.take();
        // SAFETY: the function has this signature.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(RECOVER)(cast.actor()) };
        let theirs: Vec<_> = RESTORED
            .take()
            .into_iter()
            .map(|(info, amount)| (link(values.iter().position(|value| *value == info).expect("a value")), amount))
            .collect();
        let ours = full_recovery(
            |value| damage[value.id.0 as usize],
            link(0),
            link(1),
            (2..values.len()).map(link),
            stage.subject.is_player(),
        );
        assert_eq!(theirs, ours, "case {case}");
    }
    // SAFETY: as above.
    unsafe {
        let all = game.function::<unsafe extern "win64" fn(usize) -> usize>(VALUES)(0);
        write(all + CONDITION_COUNT, 0u32);
        write(all + CONDITIONS, 0usize);
    }
}
