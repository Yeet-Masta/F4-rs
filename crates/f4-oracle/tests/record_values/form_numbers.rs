//! What the game knows about types of forms: their numbers, and which ones are objects.

use std::{collections::BTreeSet, ffi::c_void};

use f4_formats::plugin::Tag;
use f4_forms::{finish::OBJECTS, form::number};
use f4_oracle::{game::game, records::GameForm};

/// How many types the game has.
const COUNT: u8 = 159;

#[test]
#[ignore = "needs the game's executable"]
fn types_have_the_same_numbers() {
    /// Where the game has the four letters of each type, and the size of an entry there.
    const TYPES: usize = 0x1_436d_67e0;
    const SIZE: usize = 0x18;
    /// `IFormFactory::GetFormFactory`, which has nothing for types that are made in other ways.
    const FACTORY: usize = 0x1_4015_1b70;
    /// The places in the table of a factory for the number of its type, and the one that it has as an object.
    const NUMBER: usize = 3;
    const OBJECT_NUMBER: usize = 5;
    /// The second number of types that are no objects.
    const NO_OBJECT: u32 = 126;

    let game = game();
    let mut factories = 0;
    for place in 0..COUNT {
        // SAFETY: the table has an entry for each type, and the signature is that of the original.
        let (letters, factory) = unsafe {
            let letters = GameForm { address: TYPES + usize::from(place) * SIZE }.get::<[u8; 4]>(0);
            (letters, game.function::<unsafe extern "win64" fn(u8) -> usize>(FACTORY)(place))
        };
        let tag = Tag(letters);
        assert_eq!((number::number(tag), number::tag(place)), (Some(place), Some(tag)));
        if factory == 0 {
            assert_eq!(number::object_number(tag), None, "{tag}");
            continue;
        }
        factories += 1;
        // SAFETY: each factory begins with its table, whose functions take the factory only.
        let ask = |function: usize| unsafe {
            let address = GameForm { address: GameForm { address: factory }.get(0) }.get(function * 8);
            game.function::<unsafe extern "win64" fn(usize) -> u32>(address)(factory)
        };
        assert_eq!(ask(NUMBER), u32::from(place));
        assert_eq!(number::object_number(tag).map_or(NO_OBJECT, u32::from), ask(OBJECT_NUMBER), "{tag}");
    }
    println!("{factories} factories");
    assert_eq!(number::tag(COUNT), None);
    assert_eq!(number::number(Tag(*b"XXXX")), None);
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_types_are_objects() {
    /// `__RTDynamicCast`, and the descriptions of `TESForm` and `TESBoundObject`.
    const CAST: usize = 0x1_4293_6c62;
    const FORM: usize = 0x1_436c_b140;
    const OBJECT: usize = 0x1_436c_ecb8;

    let game = game();
    let mut objects = BTreeSet::new();
    for tag in (0..COUNT).filter_map(number::tag) {
        let Some(form) = game.create_form(tag) else { continue };
        // SAFETY: the signature is that of the function of the C runtime, and both addresses are of such descriptions.
        let object = unsafe {
            let cast = game.function::<unsafe extern "win64" fn(usize, i32, usize, usize, i32) -> *const c_void>(CAST);
            cast(form.address, 0, FORM, OBJECT, 0)
        };
        if !object.is_null() {
            objects.insert(tag.0);
        }
    }
    println!("{}", objects.len());
    assert_eq!(OBJECTS.map(|tag| tag.0).into_iter().collect::<BTreeSet<_>>(), objects);
}
