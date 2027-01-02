//! The list of default objects.

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{Form, list::DefaultObjects};
use f4_oracle::{game::game, records::GameForm};

use crate::{Special, compare_one, compare_records, field, raw};

pub const SPECIAL: Special = Special::NONE;

#[test]
#[ignore = "needs the game's executable and files"]
fn default_objects_mean_the_same() {
    /// What each place of the game's list is for.
    const KEYS: usize = 0x1_436e_bc50;
    const COUNT: usize = 394;

    drop(game());
    // SAFETY: the game is there now. It has this many entries, each with four letters.
    let keys: Vec<[u8; 4]> =
        (0..COUNT).map(|place| unsafe { GameForm { address: KEYS + place * 0x20 }.get(0xc) }).collect();
    let same_objects = |ours: &Form<DefaultObjects>, theirs: &GameForm| {
        // SAFETY: the forms are there, in the same order.
        let theirs: [u64; COUNT] = unsafe { theirs.get(0x20) };
        for (key, form) in keys.iter().zip(theirs) {
            assert_eq!(raw(ours.data.forms.get(key).copied().flatten()), form, "{key:?}");
        }
    };
    compare_records::<DefaultObjects>(&[b"DNAM"], &[], false, same_objects);
    let mut random = Random::new(1);
    for _ in 0..300 {
        let entries = (0..random.below(300)).flat_map(|_| {
            // Some that the game does not know, and some that are there twice.
            let key = match random.below(10) {
                0 => *b"NONE",
                _ => keys[random.below(COUNT as u32) as usize],
            };
            [key, random.below(1000).to_le_bytes()].concat()
        });
        compare_one(131, &field(Tag(*b"DNAM"), &entries.collect::<Vec<_>>()), same_objects);
    }
}
