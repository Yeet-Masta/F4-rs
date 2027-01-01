//! Sizes of bodies, and how they are saved.

use f4_ai::values::{Body, Sizes};
use f4_oracle::{
    assert_same,
    game::game,
    numbers::{many_cases, number},
};
use f4_save::{FormNumbers, Reader, Writer};
use proptest::prelude::*;

use crate::{
    actor::{self, Made},
    buffer::{self, Loading, Saving},
};

/// `CachedValues`.
const SIZE: usize = 0x60;

/// The functions that work out radius, width, length and the length to the front.
const MEASURE: [usize; 4] = [0x1_40db_0a90, 0x1_40db_0b80, 0x1_40db_0c40, 0x1_40db_0d00];

fn measured(body: &Body) -> [f32; 4] {
    [body.radius(), body.width(), body.length(), body.length_ahead()]
}

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn bodies(min in [number(); 3], max in [number(); 3], scale in 0.0f32..10.0) {
        let mut game = game();
        actor::prepare(&mut game);
        let made = Made::new(&game);
        let body = Body { min, max, scale };
        actor::world().body = Some(body);
        for (ours, address) in measured(&body).into_iter().zip(MEASURE) {
            // SAFETY: the signature of `CalculateCachedRadius` and the others.
            assert_same!(ours, unsafe { game.function::<unsafe extern "win64" fn(usize) -> f32>(address)(made.actor) });
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn saved_sizes(flags: u32, answers in 0u32..8, sizes in [number(); 6]) {
        let game = game();
        buffer::prepare(&game);
        let mut original = [0u32; SIZE / 4];
        original[0x2c / 4] = flags;
        original[0x28 / 4] = answers;
        // Whatever the game does not know is -1.
        for (place, (size, bit)) in sizes.into_iter().zip([0, 1, 2, 15, 3, 9]).enumerate() {
            original[place] = if flags >> bit & 1 != 0 { size } else { -1.0f32 }.to_bits();
        }
        for (answer, bit) in [27, 25, 26].into_iter().enumerate() {
            if flags >> bit & 1 == 0 {
                original[0x28 / 4] &= !(1 << answer);
            }
        }
        let mut saving = Saving::new();
        // SAFETY: the signature of `CachedValues::SaveGame`. The object has no values in its lists.
        unsafe {
            game.function::<unsafe extern "win64" fn(&[u32; SIZE / 4], &mut Saving)>(0x140e91ff0)(&original, &mut saving);
        }

        let numbers = FormNumbers::default();
        let mut reader = Reader::new(saving.written(), &numbers, 0);
        let (sizes, is_damaged) = Sizes::load(&mut reader).unwrap();
        reader.finish().unwrap();
        prop_assert_eq!(is_damaged, [21, 22, 23, 24].map(|bit| flags >> bit & 1 != 0));
        prop_assert_eq!(sizes.radius.map(f32::to_bits), (flags & 1 != 0).then_some(original[0]));
        let mut numbers = FormNumbers::default();
        let mut writer = Writer::new(&mut numbers);
        sizes.save(is_damaged, &mut writer);
        let saved = writer.finish();
        prop_assert_eq!(&*saved, saving.written());

        let mut loaded = [0u32; SIZE / 4];
        // SAFETY: the signature of `CachedValues::LoadGame`.
        unsafe {
            game.function::<unsafe extern "win64" fn(&mut [u32; SIZE / 4], &mut Loading<'_>)>(0x140e92220)(
                &mut loaded,
                &mut Loading::new(&saved),
            );
        }
        prop_assert_eq!(loaded, original);
    }
}
