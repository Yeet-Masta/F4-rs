//! What is taken from leveled lists.

use std::ffi::{CStr, c_char};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, FormType, Link,
    added::AddedEntries,
    draw::{Conditions, Draw, DrawSettings, Levels, Taken},
    global::Global,
    keyword::Keyword,
    person::Person,
};
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};

use crate::{
    labels::make_labels,
    numbered::{GameForms, LISTS, forms, records},
    takes_all,
};

/// Where the game has the player, and where that has the person with the level.
const PLAYER: usize = 0x1_45aa_4388;
const PERSON_OF_ACTOR: usize = 0xe0;
const LEVEL: usize = 0x76;

/// Does something while the game has a player of some level, which `set_level` changes.
pub fn with_player<R>(game: &mut Game, action: impl FnOnce(&mut Game, &dyn Fn(u16)) -> R) -> R {
    /// Takes the player out of the game again, also after a panic.
    struct Player<'a>(&'a mut Game);
    impl Drop for Player<'_> {
        fn drop(&mut self) {
            // SAFETY: the game has a pointer there.
            unsafe { *self.0.global::<usize>(PLAYER) = 0 };
        }
    }

    let person = game.load_form(Person::TAG, 131, &[]);
    let mut actor = vec![0_usize; 0x1000 / 8].into_boxed_slice();
    actor[PERSON_OF_ACTOR / 8] = person.address;
    // SAFETY: as above. All that is asked of the player is the level of this person.
    unsafe { *game.global::<usize>(PLAYER) = actor.as_ptr().expose_provenance() };
    let player = Player(game);
    // SAFETY: people have their level there, and the form is never freed.
    action(player.0, &|level| unsafe { ((person.address + LEVEL) as *mut u16).write(level) })
}

/// Links the leveled lists, as the game does when it has read all plugins.
pub fn link_lists(game: &mut Game, game_forms: &GameForms) {
    /// Where lists have what all of them share, and the place of its function that links it.
    const LIST: usize = 0x68;
    const LINK: usize = 4;
    /// Where weapons have the list with ammunition for others than the player.
    const AMMO_LIST: usize = 0x1f8;

    game_forms.with_numbers(game, |game| {
        for record in records() {
            let Some(form) = game_forms.get(record.id) else { continue };
            if LISTS.contains(&record.tag) {
                // SAFETY: the signature is that of `BaseFormComponent::InitComponent`.
                unsafe {
                    let functions = GameForm { address: form.get(LIST) };
                    let link = game.function::<unsafe extern "win64" fn(usize, usize)>(functions.get(LINK * 8));
                    link(form.address + LIST, form.address);
                }
            } else if record.tag == Tag(*b"WEAP") {
                // SAFETY: a number is there instead of a pointer until this.
                unsafe {
                    let list = forms().type_of(FormId(form.get(AMMO_LIST))).filter(|tag| *tag == LISTS[0]);
                    let list = list.and_then(|_| game_forms.get(form.get(AMMO_LIST)));
                    *((form.address + AMMO_LIST) as *mut usize) = list.map_or(0, |list| list.address);
                }
            }
        }
    });
}

/// The value of a global when a game starts.
pub fn first_value(global: Link<Global>) -> Option<f32> {
    forms().get(global).map(|global| global.data.value)
}

/// `BSScrapArray<CALCED_OBJECT>`.
#[repr(C)]
struct Objects {
    heap: usize,
    items: usize,
    capacity: u64,
    size: u32,
}

/// The size of its items, and where those have their conditions.
const OBJECT_SIZE: usize = 0x58;
const CONDITIONS: usize = 0x30;

/// Seeds the dice of the game.
pub fn seed_game(game: &Game, seed: u32) {
    // SAFETY: the signature is that of `BSRandom::Init`.
    unsafe { game.function::<unsafe extern "win64" fn(u32)>(0x1_41b1_2b10)(seed) };
}

/// The next number of the game's dice, which shows whether it threw as many as the port.
pub fn next_of_game(game: &Game) -> u32 {
    // SAFETY: the signature is that of `BSRandom::UnsignedInt`.
    unsafe { game.function::<unsafe extern "win64" fn() -> u32>(0x1_41b1_2cf0)() }
}

/// The conditions that the game has at an address.
///
/// # Safety
///
/// There must be an `INSTANCE_FILTER`.
pub unsafe fn conditions_at(address: usize, game_forms: &GameForms) -> Conditions {
    let filter = GameForm { address };
    // SAFETY: the caller vouches for it. Nobody sets the two bytes behind the level.
    unsafe {
        assert_eq!(filter.get::<[u8; 2]>(4), [0; 2]);
        let keywords = GameForm { address: filter.get(0x10) };
        let keywords = (0..filter.get::<u32>(0x20) as usize).map(|place| keywords.get::<(usize, u32)>(place * 0x10));
        let keywords = keywords.map(|(keyword, chance)| (Link::new(game_forms.id(keyword)), chance)).collect();
        Conditions { level: filter.get(0), is_special: filter.get::<u8>(6) != 0, keywords }
    }
}

/// Compares what was taken.
fn same_taken(ours: &[Taken<'_>], theirs: &Objects, game_forms: &GameForms, context: &dyn Fn() -> String) {
    assert_eq!(ours.len(), theirs.size as usize, "{}", context());
    for (place, ours) in ours.iter().enumerate() {
        let theirs = GameForm { address: theirs.items + place * OBJECT_SIZE };
        // SAFETY: the places and types are those of `CALCED_OBJECT`.
        unsafe {
            let title: *const c_char = theirs.get(8);
            let title = (!title.is_null()).then(|| f4_formats::reader::text(CStr::from_ptr(title).to_bytes()));
            let title = title.as_deref().filter(|title| !title.is_empty());
            let theirs_is = (game_forms.id(theirs.get(0)), title, theirs.get::<i32>(0x10));
            assert_eq!((ours.form, ours.title, ours.count), theirs_is, "{}", context());
            let owner = game_forms.id(theirs.get(0x18));
            assert_eq!(ours.ownership.owner.map_or(FormId(0), |owner| owner.id), owner, "{}", context());
            // A person has a global there, a faction a number.
            let condition = if forms().type_of(owner) == Some(Person::TAG) {
                game_forms.id(theirs.get(0x20)).0
            } else {
                theirs.get(0x20)
            };
            assert_eq!(ours.ownership.condition, condition, "{}", context());
            assert_eq!(ours.ownership.health.to_bits(), theirs.get::<u32>(0x28), "{}", context());
            assert_eq!(ours.conditions, conditions_at(theirs.address + CONDITIONS, game_forms), "{}", context());
        }
    }
}

/// Compares what the game and the port take once from a list, for dice with the same seed.
pub fn same_draw(game: &Game, game_forms: &GameForms, draw: &Draw<'_>, list: FormId, level: u16, random: &mut Random) {
    let address = game_forms.get(list.0).unwrap().address + 0x68;
    let mut theirs = Objects { heap: 0, items: 0, capacity: 0, size: 0 };
    // SAFETY: the signatures are those of the original. The list is linked, and the array is made as the callers in the
    // game do it.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut u32)>(BEGIN_ARRAY)(&raw mut theirs.size);
        let calculate = game.function::<Calculate>(CALCULATE);
        let none = std::ptr::null();
        calculate(address, level, 1, &raw mut theirs, 0, draw.is_limited_to_player, 0, none);
    }
    let ours = draw.take(list, level, 1, random);
    same_taken(&ours, &theirs, game_forms, &|| format!("{list} level {level}: {ours:?}"));
    // SAFETY: the array is not used any more.
    unsafe { game.function::<unsafe extern "win64" fn(*mut Objects)>(END_OBJECTS)(&raw mut theirs) };
}

const CALCULATE: usize = 0x1_4015_bdb0;
const BEGIN_ARRAY: usize = 0x1_41b1_0d00;
const END_OBJECTS: usize = 0x1_4014_b430;
type Calculate = unsafe extern "win64" fn(usize, u16, u16, *mut Objects, i32, bool, usize, *const c_char);

/// Levels at which lists are compared.
pub const LEVELS: [u16; 20] = [0, 1, 2, 3, 5, 7, 9, 12, 15, 18, 20, 24, 28, 33, 40, 48, 55, 70, 100, 65535];

#[test]
#[ignore = "needs the game's executable and files"]
fn leveled_lists_give_the_same() {
    /// The default object `EpicLootEpicKeyword`.
    const SPECIAL_KEYWORD: usize = 0x1_458d_41d0;
    const KEYWORD_CHANCE: usize = 0x1_4015_b3d0;
    /// How many seeds have the same settings.
    const SEEDS: u32 = 10;
    /// Of this many lists, one is asked with the same seeds.
    const SHARE: usize = 5;

    make_labels();
    let (records, forms) = (records(), forms());
    let keywords = records.iter().filter(|record| record.tag == Keyword::TAG).map(|record| record.id);
    let keywords: Vec<_> = keywords.collect();
    let keyword = keywords[0];
    let mut game = game();
    let game_forms =
        GameForms::load(&game, |tag| LISTS.contains(&tag) || [Global::TAG, Keyword::TAG, Tag(*b"WEAP")].contains(&tag));
    link_lists(&mut game, &game_forms);
    let lists: Vec<_> = records.iter().filter(|record| LISTS.contains(&record.tag)).collect();
    let nothing_added = AddedEntries::new();
    let mut counts = [0_usize; 3];
    with_player(&mut game, |game, set_level| {
        // SAFETY: the signatures are those of the original, and the game has a pointer to the keyword.
        let (calculate, begin, end, chance_of) = unsafe {
            *game.global::<usize>(SPECIAL_KEYWORD) = game_forms.get(keyword).unwrap().address;
            (
                game.function::<Calculate>(CALCULATE),
                game.function::<unsafe extern "win64" fn(*mut u32)>(BEGIN_ARRAY),
                game.function::<unsafe extern "win64" fn(*mut Objects)>(END_OBJECTS),
                game.function::<unsafe extern "win64" fn(usize, usize) -> u32>(KEYWORD_CHANCE),
            )
        };
        for group in 0..10 {
            let settings: DrawSettings = game.settings(group);
            // With each group of seeds, other lists, so that each has its turn.
            let share = if takes_all() { 1 } else { SHARE };
            for list in lists.iter().skip(group as usize % share).step_by(share) {
                let address = game_forms.get(list.id).unwrap().address + 0x68;
                for (at, level) in LEVELS.into_iter().enumerate() {
                    for seed in group * SEEDS + 1..=(group + 1) * SEEDS {
                        let player_level = LEVELS[(at + seed as usize) % LEVELS.len()].min(200);
                        let (code, levels) =
                            [(0, Levels::OfList), (1, Levels::AllBelow), (-1, Levels::Highest), (2, Levels::NextAbove)]
                                [if seed % 2 == 0 { 0 } else { seed as usize / 2 % 4 }];
                        let is_limited_to_player = seed % 3 != 0;
                        let count = [1, 1, 1, 0, 3][seed as usize % 5];
                        set_level(player_level);
                        seed_game(game, seed);
                        let mut theirs = Objects { heap: 0, items: 0, capacity: 0, size: 0 };
                        // SAFETY: the list is linked, and the array is made as the callers in the game do it.
                        unsafe {
                            begin(&raw mut theirs.size);
                            let none = std::ptr::null();
                            calculate(address, level, count, &raw mut theirs, code, is_limited_to_player, 0, none);
                        }
                        let draw = Draw {
                            forms,
                            added: &nothing_added,
                            globals: &first_value,
                            settings,
                            special_keyword: Some(Link::new(FormId(keyword))),
                            player_level,
                            is_limited_to_player,
                            levels,
                        };
                        let mut random = Random::new(seed);
                        let ours = draw.take(FormId(list.id), level, count, &mut random);
                        let context = || format!("{} {:x} level {level} seed {seed}: {ours:?}", list.tag, list.id);
                        same_taken(&ours, &theirs, &game_forms, &context);
                        assert_eq!(random.number(), next_of_game(game), "{}", context());
                        if let Some(taken) = ours.last() {
                            let keyword = keywords[counts[0] % keywords.len()];
                            let chance = taken.conditions.chance_of(Link::new(FormId(keyword)), forms, &settings);
                            let filter = theirs.items + (ours.len() - 1) * OBJECT_SIZE + CONDITIONS;
                            // SAFETY: the filter is part of the last object.
                            let chance_in_game = unsafe { chance_of(filter, game_forms.get(keyword).unwrap().address) };
                            assert_eq!(chance, chance_in_game, "{keyword:x} {}", context());
                        }
                        counts[0] += 1;
                        counts[1] += ours.len();
                        counts[2] += ours.iter().filter(|taken| taken.conditions.is_special).count();
                        // SAFETY: the array is not used any more.
                        unsafe { end(&raw mut theirs) };
                    }
                }
            }
        }
        game.settings::<DrawSettings>(0);
        // SAFETY: as above.
        unsafe { *game.global::<usize>(SPECIAL_KEYWORD) = 0 };
    });
    println!("{} lists, {} draws gave {} things, {} of them special", lists.len(), counts[0], counts[1], counts[2]);
    assert!(counts.iter().all(|count| *count > 0));
}
