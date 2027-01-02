//! How strong effects are: the game's own function for all effects of the owner's magic.

use std::{
    ffi::c_void,
    sync::{Mutex, atomic::Ordering::Relaxed},
};

use f4_core::{
    formulas::difficulty::{Difficulty, DifficultyFactors},
    random::Random,
};
use f4_forms::{
    FormId,
    magic::{AppliedEffect, MagicEffect},
};
use f4_ui::pipboy::person::strength::{Asked, Changed, strength};

use super::{
    Address, call, locked,
    person::{DIFFICULTY, for_each_effect, jump_to, with_own_strength, with_person, with_start},
    read, write, zeros,
};

/// What perks multiply each number by, in the order of [`Asked`], and add to it afterwards.
static PERKS: Mutex<[[f32; 2]; 4]> = Mutex::new([[1.0, 0.0]; 4]);
/// What resistances let through.
static LET_THROUGH: Mutex<f32> = Mutex::new(1.0);

fn changed(asked: Asked, number: f32) -> f32 {
    let [factor, added] = locked(&PERKS)[asked as usize];
    number * factor + added
}

/// `BGSEntryPoint::HandleEntryPoint`, whose last argument is the number that perks change. Those for what comes to the
/// player are not told whom the magic reaches.
unsafe extern "win64" fn ask_perks(entry: u32, _: Address, _: Address, third: Address, fourth: Address) {
    let (asked, number) = match entry {
        0x1e => (Asked::Duration, fourth),
        0x2a => (Asked::IncomingDuration, third),
        0x1d => (Asked::Magnitude, fourth),
        0x29 => (Asked::IncomingMagnitude, third),
        _ => panic!("nobody asks perks about {entry:#x}"),
    };
    write(number, 0, changed(asked, read(number, 0)));
}

/// `MagicTarget::CheckResistance`.
extern "win64" fn let_through(_: Address, _: Address, _: Address, _: Address) -> f32 {
    *locked(&LET_THROUGH)
}

#[test]
#[ignore = "needs the game"]
fn effects_are_as_strong() {
    const TARGET: usize = 0x110;
    const DIFFICULTIES: [Difficulty; 7] = [
        Difficulty::VeryEasy,
        Difficulty::Easy,
        Difficulty::Normal,
        Difficulty::Hard,
        Difficulty::VeryHard,
        Difficulty::Survival,
        Difficulty::TrueSurvival,
    ];
    with_person(|loaded, game, player| {
        let target = vec![0_usize; 16].leak();
        target[8] = let_through as *const () as usize;
        write(player, TARGET, target.as_ptr());
        let random = &mut Random::new(8);
        let factors: DifficultyFactors = game.settings(2);
        let mut compared = 0;
        let mut compare = |magic: Address, theirs: Address, applied: &AppliedEffect, base: &MagicEffect, id: FormId| {
            /// Where an effect has its record, and where that has its flags.
            const BASE: usize = 0x10;
            const FLAGS: usize = 0x70;
            /// The flags that matter: lowers a value, lasts for ever, has no strength, and the two for the difficulty.
            const CHANGED: [u32; 5] = [1 << 2, 1 << 9, 1 << 10, 1 << 19, 1 << 20];

            let place: Address = read(theirs, BASE);
            let own_flags: u32 = read(place, FLAGS);
            for round in 0..6 {
                // At first the effect as it is, and then with other flags.
                let others = CHANGED.iter().filter(|_| round > 0 && random.below(3) == 0);
                let base = &MagicEffect { flags: others.fold(own_flags, |flags, flag| flags ^ flag), ..base.clone() };
                write(place, FLAGS, base.flags);
                let difficulty = random.below(7) as usize;
                DIFFICULTY.store(difficulty as i32, Relaxed);
                let mut pick = |from: &[f32]| from[random.below(from.len() as u32) as usize];
                *locked(&PERKS) = [(); 4].map(|()| [pick(&[1.0, 1.5, 0.0]), pick(&[0.0, 2.0])]);
                *locked(&LET_THROUGH) = pick(&[1.0, 0.25, 0.0]);

                let original = zeros(0x10);
                let [magnitude, duration] = [original, original + 4];
                call!(game, 0x1_40bc_4c60, fn(Address, Address, Address, Address), magic, theirs, magnitude, duration);
                let is_hostile = base.flags & MagicEffect::IS_HOSTILE != 0;
                let changed = Changed {
                    by_perks: &changed,
                    by_difficulty: factors.effects(DIFFICULTIES[difficulty], is_hostile),
                    by_resistances: *locked(&LET_THROUGH),
                };
                let ours = strength(applied, base, &changed);
                let original: [f32; 2] = read(original, 0);
                assert_eq!(ours.map(f32::to_bits), original.map(f32::to_bits), "{id}: {ours:?}, {original:?}");
                compared += 1;
            }
            write(place, FLAGS, own_flags);
        };
        let perks = jump_to(ask_perks as *const c_void);
        with_own_strength(|| with_start(0x1_4056_0d00, perks, || for_each_effect(loaded, &mut compare)));
        game.settings::<DifficultyFactors>(0);
        assert!(compared > 12_000, "only {compared}");
    });
}
