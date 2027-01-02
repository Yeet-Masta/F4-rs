//! What scripts add to leveled lists, and the spells in such lists.

use std::collections::BTreeSet;

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, FormType, Link,
    added::{AddedEntries, can_be_in},
    draw::{Draw, DrawSettings, Levels},
    leveled::LeveledSpell,
    leveled_spells::leveled_spells,
    magic::Spell,
    person::Person,
};
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};

use crate::{
    draws::{first_value, link_lists, next_of_game, same_draw, seed_game, with_player},
    labels::make_labels,
    levels::cut_off_saves,
    list,
    numbered::{GameForms, LISTS, Numbered, forms, records},
};

/// Where leveled lists have what all of them share.
const LIST: usize = 0x68;

/// Lets the game read all leveled lists.
fn read_lists(game: &mut Game) -> GameForms {
    let game_forms = GameForms::load(game, |tag| LISTS.contains(&tag) || [Tag(*b"GLOB"), Tag(*b"WEAP")].contains(&tag));
    link_lists(game, &game_forms);
    for tag in LISTS {
        let list = game.load_form(tag, 131, &[]);
        cut_off_saves(game, &list);
    }
    game_forms
}

/// Adds something to a list, in the game and in the port.
fn add(game: &Game, game_forms: &GameForms, added: &mut AddedEntries, list: u32, form: u32, random: &mut Random) {
    const ADD: usize = 0x1_4015_d3d0;
    let (level, count) = (random.below(30) as u16, random.below(4) as u16);
    added.add(forms(), FormId(list), FormId(form), level, count).unwrap();
    let [list, form] = [list, form].map(|id| game_forms.get(id).unwrap().address);
    // SAFETY: the signature is that of the original.
    let add = unsafe { game.function::<unsafe extern "win64" fn(usize, usize, u16, u16, usize)>(ADD) };
    // SAFETY: the same.
    unsafe { add(list + LIST, list, level, count, form) };
}

#[test]
#[ignore = "needs the game's executable and files"]
fn lists_that_scripts_changed_give_the_same() {
    const CLEAR: usize = 0x1_4015_d1e0;
    const SEEDS: u32 = 4;

    make_labels();
    let mut game = game();
    let game_forms = read_lists(&mut game);
    let of_type =
        |tag: &[u8; 4]| -> Vec<&Numbered> { records().iter().filter(|record| record.tag.0 == *tag).collect() };
    let [items, people, spells] = [b"MISC", &Person::TAG.0, &Spell::TAG.0].map(of_type);
    let mut random = Random::new(1);
    let mut count = 0;
    with_player(&mut game, |game, set_level| {
        set_level(20);
        for record in records().iter().filter(|record| LISTS.contains(&record.tag)) {
            let choices = [&items, &people, &spells][LISTS.iter().position(|tag| *tag == record.tag).unwrap()];
            let mut added = AddedEntries::new();
            for round in 0..3 {
                // First with some, then with more, and then with none again.
                if round < 2 {
                    for _ in 0..random.below(4) {
                        let form = choices[random.below(choices.len() as u32) as usize].id;
                        add(game, &game_forms, &mut added, record.id, form, &mut random);
                    }
                } else {
                    added.clear(FormId(record.id));
                    let address = game_forms.get(record.id).unwrap().address + LIST;
                    // SAFETY: the signature is that of the original.
                    unsafe { game.function::<unsafe extern "win64" fn(usize)>(CLEAR)(address) };
                }
                let draw = Draw {
                    forms: forms(),
                    added: &added,
                    globals: &first_value,
                    settings: DrawSettings::default(),
                    special_keyword: None,
                    player_level: 20,
                    is_limited_to_player: false,
                    levels: Levels::OfList,
                };
                for level in [1, 5, 15, 29] {
                    for seed in 1..=SEEDS {
                        seed_game(game, seed);
                        let mut dice = Random::new(seed);
                        same_draw(game, &game_forms, &draw, FormId(record.id), level, &mut dice);
                        assert_eq!(dice.number(), next_of_game(game), "{:x} {level} {seed}", record.id);
                        count += 1;
                    }
                }
            }
        }
    });
    println!("{count} draws");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_spells_are_in_lists() {
    const SPELLS: usize = 0x1_4031_eb20;

    make_labels();
    let mut game = game();
    let game_forms = read_lists(&mut game);
    let spells: Vec<_> = records().iter().filter(|record| record.tag == Spell::TAG).collect();
    let mut random = Random::new(1);
    let mut count = 0;
    for record in records().iter().filter(|record| record.tag == LeveledSpell::TAG) {
        let mut added = AddedEntries::new();
        for _ in 0..random.below(5) {
            // So few that some are there twice.
            let spell = spells[random.below(6) as usize].id;
            add(&game, &game_forms, &mut added, record.id, spell, &mut random);
        }
        let theirs = game_forms.get(record.id).unwrap();
        // SAFETY: the signature is that of the original.
        let theirs = unsafe { game.function::<unsafe extern "win64" fn(usize) -> usize>(SPELLS)(theirs.address) };
        let theirs = if theirs == 0 { Vec::new() } else { list(&GameForm { address: theirs }, 0) };
        let theirs: Vec<_> = theirs.iter().map(|spell| game_forms.id(spell.address)).collect();
        let ours = leveled_spells(forms(), &added, Link::new(FormId(record.id)));
        assert_eq!(ours.iter().map(|spell| spell.id).collect::<Vec<_>>(), theirs, "{:x}", record.id);
        count += theirs.len();
    }
    println!("{count} spells");
    assert_ne!(count, 0);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn lists_can_have_the_same_types() {
    const TYPE_OF_TAG: usize = 0x1_4015_37f0;
    /// The functions that say it, for each of [`LISTS`].
    const CAN_HAVE: [usize; 3] = [0x1_4031_c8b0, 0x1_4031_bee0, 0x1_4031_ed20];

    let mut tags: BTreeSet<_> = records().iter().map(|record| record.tag.0).collect();
    tags.extend([*b"SCRL", *b"SLGM", *b"COBJ", *b"CMPO", *b"REFR", *b"ACHR"]);
    let game = game();
    for tag in tags.into_iter().map(Tag) {
        for (list, function) in LISTS.into_iter().zip(CAN_HAVE) {
            // SAFETY: the signatures are those of the originals, which do not use the list.
            let theirs = unsafe {
                let kind = game.function::<unsafe extern "win64" fn(Tag) -> u32>(TYPE_OF_TAG)(tag);
                game.function::<unsafe extern "win64" fn(usize, u32) -> bool>(function)(0, kind)
            };
            assert_eq!(can_be_in(tag, list), theirs, "{tag} in {list}");
        }
    }
}
