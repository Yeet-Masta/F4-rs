//! The meter for critical hits.

use f4_gameplay::vats::critical::{Meter, MeterSettings, places};
use f4_oracle::{assert_same, numbers::many_cases, shading::Memory};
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
    theirs: impl FnOnce(&f4_oracle::game::Game),
    ours: impl FnOnce(&mut Meter, &MeterSettings, &mut f4_core::random::Random),
) -> Result<(), TestCaseError> {
    let mut game = prepared();
    let mut player = Memory::new();
    player.set(CHARGE, before.charge);
    player.set(SAVED, before.saved);
    player.set(ROOM, before.room);
    perks::set(perks);
    // SAFETY: the stand-in has the signature of the original.
    unsafe {
        with_all(&mut game, &[ASK_PERKS], |game| {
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

fn meter() -> impl Strategy<Value = Meter> {
    (-20f32..300.0, 0u32..5, 0u32..5).prop_map(|(charge, saved, room)| Meter { charge, saved, room })
}

fn perks() -> impl Strategy<Value = Perks> {
    (0f32..2.0, 0f32..1.0).prop_map(|(factor, bonus)| Perks { factor, bonus })
}

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn charging(seed: u32, before in meter(), perks in perks(), amount in -50f32..500.0, fills: bool) {
        compare(seed, before, perks, |game| {
            // SAFETY: the signature of `IncreaseCriticalCharge`.
            unsafe { game.function::<unsafe extern "win64" fn(f32, bool)>(0x1_40fe_7690)(amount, fills) };
        }, |meter, settings, random| {
            meter.add(settings, amount, fills, || perks.change(places::FILL_ON_SAVING, 0.0), random);
        })?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn using(seed: u32, before in meter(), perks in perks()) {
        compare(seed, before, perks, |game| {
            // SAFETY: the signature of `SpendCriticalCharge`.
            unsafe { game.function::<unsafe extern "win64" fn()>(0x1_40fe_7990)() };
        }, |meter, settings, random| meter.spend(settings, |place| perks.change(place, 0.0), random))?;
    }
}
