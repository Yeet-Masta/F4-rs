//! `f4_core::text::extra`, and what the standard library does instead of `NiString`, against the game.

use std::ffi::CString;

use f4_core::{
    random::Random,
    text::extra::{between, clear_color, color, contains_in_any_case, left, middle, of_bool, point, right},
};
use f4_oracle::game::{Game, game, text};
use glam::{Vec3, Vec4};

/// A `NiString`: the address of its text, or 0.
type Text = usize;

fn of_game(text: Text) -> String {
    // SAFETY: the callers have it from the game.
    if text == 0 { String::new() } else { unsafe { self::text(text as *const u8) } }
}

/// A new one. An empty text has none at all, or one of no length.
fn new(game: &Game, text: &str) -> Text {
    let c_text = CString::new(text).unwrap();
    let mut made = 0;
    // SAFETY: the signature of its assignment of a text.
    unsafe {
        game.function::<unsafe extern "win64" fn(&mut Text, *const i8) -> usize>(0x1_4297_4930)(
            &mut made,
            c_text.as_ptr(),
        );
    }
    made
}

fn random_text(random: &mut Random, letters: &str, most: u32) -> String {
    let letters = letters.as_bytes();
    (0..random.below(most)).map(|_| char::from(letters[random.below(letters.len() as u32) as usize])).collect()
}

#[test]
#[ignore = "needs the game's executable"]
fn parts_of_texts_are_those_of_the_game() {
    type One = unsafe extern "win64" fn(&Text, &mut Text, u32) -> usize;
    type Two = unsafe extern "win64" fn(&Text, &mut Text, u32, u32) -> usize;
    type With = unsafe extern "win64" fn(&mut Text, *const i8);
    type WithLetter = unsafe extern "win64" fn(&mut Text, u8);
    let game = game();
    let mut random = Random::new(1);
    for _ in 0..3000 {
        let whole = random_text(&mut random, "aAb ", 12);
        let part = random_text(&mut random, "aAb ", 4);
        let other = random_text(&mut random, "xy", 5);
        let [start, length] = [(); 2].map(|()| random.below(14));
        let (place, size) = (start as usize, length as usize);
        let [c_part, c_other] = [&part, &other].map(|text| CString::new(text.as_str()).unwrap());
        let theirs = new(&game, &whole);
        let about = format!("{whole:?}, {part:?}, {start}, {length}");
        // SAFETY: the signatures of `Left`, `Right`, `Mid`, `GetSubstring`, `ContainsNoCase`, `Replace`, `Concatenate`,
        // `TrimLeft` and `TrimRight`. The result of the first ones comes after the text itself.
        unsafe {
            let mut found = 0;
            game.function::<One>(0x1_4297_2d40)(&theirs, &mut found, length);
            assert_eq!(left(&whole, size), of_game(found), "{about}");
            game.function::<One>(0x1_4297_2e60)(&theirs, &mut found, length);
            assert_eq!(right(&whole, size), of_game(found), "{about}");
            game.function::<Two>(0x1_4297_2c20)(&theirs, &mut found, start, length);
            assert_eq!(middle(&whole, place, size), of_game(found), "{about}");
            game.function::<Two>(0x1_4297_2c20)(&theirs, &mut found, start, u32::MAX);
            assert_eq!(middle(&whole, place, usize::MAX), of_game(found), "{about}");
            game.function::<Two>(0x1_4297_27f0)(&theirs, &mut found, start, length);
            assert_eq!(between(&whole, place, size), of_game(found), "{about}");
            let length: unsafe extern "win64" fn(&Text) -> u32 = game.function(0x1_4297_2530);
            assert_eq!(whole.len() as u32, length(&theirs));
            if !whole.is_empty() {
                let contains: unsafe extern "win64" fn(&Text, *const i8) -> bool = game.function(0x1_4297_2aa0);
                assert_eq!(contains_in_any_case(&whole, &part), contains(&theirs, c_part.as_ptr()), "{about}");
                let mut changed = new(&game, &whole);
                game.function::<With>(0x1_4297_35b0)(&mut changed, c_other.as_ptr());
                assert_eq!(whole.clone() + &other, of_game(changed), "{about}");
                let mut changed = new(&game, &whole);
                game.function::<WithLetter>(0x1_4297_33d0)(&mut changed, b'a');
                assert_eq!(whole.trim_start_matches('a'), of_game(changed), "{about}");
                let mut changed = new(&game, &whole);
                game.function::<WithLetter>(0x1_4297_34d0)(&mut changed, b'a');
                assert_eq!(whole.trim_end_matches('a'), of_game(changed), "{about}");
            }
            // The game never ends if it looks for nothing, and stops too early when texts get shorter.
            if !whole.is_empty() && !part.is_empty() && part.len() <= other.len() {
                let mut changed = new(&game, &whole);
                type Replace = unsafe extern "win64" fn(&mut Text, *const i8, *const i8);
                game.function::<Replace>(0x1_4297_2f90)(&mut changed, c_part.as_ptr(), c_other.as_ptr());
                assert_eq!(whole.replace(&part, &other), of_game(changed), "{about}, {other:?}");
            }
        }
    }
    for value in [false, true] {
        let mut made = 0;
        // SAFETY: the signature of `NiString::FromBool`.
        unsafe { game.function::<unsafe extern "win64" fn(&mut Text, bool) -> usize>(0x1_4297_4410)(&mut made, value) };
        assert_eq!(of_bool(value), of_game(made));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn numbers_in_texts_are_those_of_the_game() {
    const WORDS: [&str; 14] =
        ["1", "0.5", "-2", "0", "-0", "1e-1", ".25x", "+1.0", "x", "x0", "--1", "1e", "#RGB", "#rgb"];
    let game = game();
    let mut random = Random::new(2);
    let mut found = [0; 3];
    for _ in 0..20_000 {
        let tag = ["", "#RGB", "#RGBA", "#rgb"][random.below(4) as usize];
        // Mostly those that are right.
        let words = (0..random.below(5)).map(|_| {
            let most = if random.below(4) == 0 { WORDS.len() as u32 } else { 2 };
            ["(", ", ", " ", "\t"][random.below(4) as usize].to_owned() + WORDS[random.below(most) as usize]
        });
        let text = format!("{tag}{}", words.collect::<String>()) + [")", ""][random.below(2) as usize];
        if text.trim_matches([' ', '\t', '(', ',', ')']).is_empty() {
            // The game reads past the end of these.
            continue;
        }
        let theirs = new(&game, &text);
        let mut places = [[0.0_f32; 4]; 3];
        // SAFETY: the signatures of `ToPoint3`, `ToRGB` and `ToRGBA`, with room for four numbers each.
        let results = unsafe {
            let addresses = [0x1_4297_3980, 0x1_4297_3c40, 0x1_4297_3fd0];
            [0, 1, 2].map(|kind| {
                type Read = unsafe extern "win64" fn(&Text, &mut [f32; 4]) -> bool;
                let is_read = game.function::<Read>(addresses[kind])(&theirs, &mut places[kind]);
                is_read.then_some(places[kind])
            })
        };
        let first_three = |[x, y, z, _]: [f32; 4]| Vec3::new(x, y, z);
        assert_eq!(point(&text), results[0].map(first_three), "{text:?}");
        assert_eq!(color(&text), results[1].map(first_three), "{text:?}");
        assert_eq!(clear_color(&text), results[2].map(Vec4::from_array), "{text:?}");
        results.iter().zip(&mut found).for_each(|(result, found)| *found += u32::from(result.is_some()));
    }
    assert!(found.iter().all(|&times| times > 100), "{found:?}");
}
