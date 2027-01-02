//! Sizes of bodies, and how they are saved.

use f4_ai::values::{Body, Sizes};
use f4_oracle::{
    assert_same,
    game::game,
    numbers::{many_cases, number, same},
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

    /// The game also saves sums of values that it remembers. Here they are passed over.
    #[test]
    #[ignore = "needs the game's executable"]
    fn remembered_values_are_passed_over(sums in proptest::collection::vec((number(), any::<bool>()), 1..30), radius in number()) {
        /// Where `CachedValues` has its flags and its two lists, and where a list has its length.
        const FLAGS: usize = 0x2c;
        const LISTS: [usize; 2] = [0x30, 0x48];
        const LENGTH: usize = 0x10;
        /// Where an `ActorValueInfo` has its flags. Two of them say in which of the lists it has a place.
        const TRAITS: usize = 0x16c;
        const FIRST_LIST: u32 = 4;

        let mut game = game();
        actor::prepare(&mut game);
        buffer::prepare(&game);
        let sums: Vec<[u32; 2]> = sums.into_iter().map(|(sum, is_outdated)| [sum.to_bits(), is_outdated.into()]).collect();
        let values = game.actor_values();
        let mut original = [0u64; SIZE / 8];
        let mut saving = Saving::new();
        // SAFETY: the places are within the object, and `CachedValues::SaveGame` has this signature.
        unsafe {
            let object = original.as_mut_ptr().cast::<u8>();
            object.cast::<f32>().write(radius);
            object.add(FLAGS).cast::<u32>().write(1);
            for (list, bit) in LISTS.into_iter().zip(FIRST_LIST..) {
                let places = values.iter().filter(|value| value.get::<u32>(TRAITS) >> bit & 1 != 0).count();
                object.add(list).cast::<*const [u32; 2]>().write(sums.as_ptr());
                object.add(list + LENGTH).cast::<u32>().write(sums.len().min(places) as u32);
            }
            let save: unsafe extern "win64" fn(*const u8, &mut Saving) = game.function(0x1_40e9_1ff0);
            game.with_actor_values(|| save(object, &mut saving));
        }

        let numbers = FormNumbers::default();
        let mut reader = Reader::new(saving.written(), &numbers, 0);
        let (sizes, is_damaged) = Sizes::load(&mut reader).unwrap();
        reader.finish().unwrap();
        prop_assert!(sizes.radius.is_some_and(|ours| same(ours, radius)));
        prop_assert_eq!((Sizes { radius: None, ..sizes }, is_damaged), (Sizes::default(), [false; 4]));
    }
}
