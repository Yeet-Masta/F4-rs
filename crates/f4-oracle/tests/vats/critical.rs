//! The meter for critical hits.

use std::{cell::Cell, ffi::c_void, ops::Range};

use f4_core::random::Random;
use f4_gameplay::vats::critical::{Meter, MeterSettings, places};
use f4_oracle::{assert_same, game::Game, numbers::many_cases, shading::Memory};
use proptest::prelude::*;

use super::{
    perks::{self, ASK_PERKS, Perks},
    prepared, set_player, with_all,
};

/// Where the player has them.
const CHARGE: usize = 0xd48;
const SAVED: usize = 0xd4c;
const ROOM: usize = 0xd50;

/// Both sides of a meter, before and after something happens to it.
fn compare(
    seed: u32,
    before: Meter,
    perks: Perks,
    theirs: impl FnOnce(&Game),
    ours: impl FnOnce(&mut Meter, &MeterSettings, &mut Random),
) -> Result<(), TestCaseError> {
    compare_with(&[], seed, before, perks, theirs, ours)
}

/// The same while the game calls these functions instead of its own.
fn compare_with(
    replaced: &[(usize, *const c_void)],
    seed: u32,
    before: Meter,
    perks: Perks,
    theirs: impl FnOnce(&Game),
    ours: impl FnOnce(&mut Meter, &MeterSettings, &mut Random),
) -> Result<(), TestCaseError> {
    let mut game = prepared();
    let mut player = Memory::new();
    player.set(CHARGE, before.charge);
    player.set(SAVED, before.saved);
    player.set(ROOM, before.room);
    perks::set(perks);
    // SAFETY: the stand-in has the signature of the original.
    unsafe {
        let all: Vec<_> = replaced.iter().copied().chain([ASK_PERKS]).collect();
        with_all(&mut game, &all, |game| {
            set_player(game, &player);
            let mut settings: MeterSettings = game.settings(seed);
            // Otherwise it is no meter.
            if settings.full <= 0.0 {
                settings = game.settings(0);
            }
            let mut random = game.random(seed);
            let mut meter = before;
            ours(&mut meter, &settings, &mut random);
            theirs(game);
            assert_same!(meter.charge, player.get(CHARGE));
            prop_assert_eq!([meter.saved, meter.room], [SAVED, ROOM].map(|place| player.get::<u32>(place)));
            Ok(())
        })
    }
}

thread_local! {
    static AMOUNT: Cell<f32> = const { Cell::new(0.0) };
    static IS_SHOWN: Cell<bool> = const { Cell::new(false) };
}

mod stand_ins {
    use super::*;

    pub extern "win64" fn weapon(_: usize, out: &mut [usize; 2], _: u32) -> *const [usize; 2] {
        *out = [0; 2];
        out
    }
    pub extern "win64" fn amount(_: usize, _: usize) -> f32 {
        AMOUNT.get()
    }
    pub extern "win64" fn show() {
        IS_SHOWN.set(true);
    }
}

/// Half of the seeds have the real settings, for which a full meter is at 100.
fn seed() -> impl Strategy<Value = u32> {
    prop_oneof![Just(0), any::<u32>()]
}

/// Charges. Half of them fill the meter exactly, or half of it.
fn charge(range: Range<f32>) -> impl Strategy<Value = f32> {
    prop_oneof![range, (0u32..5).prop_map(|halves| halves as f32 * 50.0)]
}

fn meter() -> impl Strategy<Value = Meter> {
    (charge(-20.0..300.0), 0u32..5, 0u32..5).prop_map(|(charge, saved, room)| Meter { charge, saved, room })
}

fn perks() -> impl Strategy<Value = Perks> {
    (0f32..2.0, prop_oneof![Just(0.0), 0f32..1.0]).prop_map(|(factor, bonus)| Perks { factor, bonus })
}

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn charging(seed in seed(), before in meter(), perks in perks(), amount in charge(-50.0..500.0), fills: bool) {
        compare(seed, before, perks, |game| {
            // SAFETY: the signature of `IncreaseCriticalCharge`.
            unsafe { game.function::<unsafe extern "win64" fn(f32, bool)>(0x1_40fe_7690)(amount, fills) };
        }, |meter, settings, random| {
            meter.add(settings, amount, fills, || perks.change(places::FILL_ON_SAVING, 0.0), random);
        })?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn hits_charge_the_meter(seed in seed(), before in meter(), perks in perks(), amount in charge(0.0..250.0)) {
        const WHAT: [(usize, *const c_void); 4] = [
            (0x1_40df_fd00, stand_ins::weapon as *const c_void),
            (0x1_40df_fd80, stand_ins::weapon as *const c_void),
            (0x1_4066_52b0, stand_ins::amount as *const c_void),
            (0x1_40ae_2c80, stand_ins::show as *const c_void),
        ];
        AMOUNT.set(amount);
        IS_SHOWN.set(false);
        let is_filled = Cell::new(false);
        compare_with(&WHAT, seed, before, perks, |game| {
            // SAFETY: the signature of the other `IncreaseCriticalCharge`.
            unsafe { game.function::<unsafe extern "win64" fn()>(0x1_40fe_77b0)() };
        }, |meter, settings, random| {
            is_filled.set(meter.add_hit(settings, amount, |place| perks.change(place, 0.0), random));
        })?;
        prop_assert_eq!(is_filled.get(), IS_SHOWN.get());
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn using(seed in seed(), before in meter(), perks in perks()) {
        compare(seed, before, perks, |game| {
            // SAFETY: the signature of `SpendCriticalCharge`.
            unsafe { game.function::<unsafe extern "win64" fn()>(0x1_40fe_7990)() };
        }, |meter, settings, random| meter.spend(settings, |place| perks.change(place, 0.0), random))?;
    }
}
