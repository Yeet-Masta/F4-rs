//! Numbers of forms: what they say, which ones new forms get, and forms that are found by text.

use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    ffi::{CString, c_char, c_void},
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
};

use f4_core::{name::Name, random::Random};
use f4_formats::plugin::{Header, Tag};
use f4_forms::{
    FormId, FormType, Forms,
    form::made::MadeNumbers,
    list::DefaultObject,
    load_order::{Plugin, Slot},
};

use super::{ID, Object, alone, call, locked, memory, read, shared, write};

pub const STAND_INS: [(usize, *const c_void); 7] = [
    (0x1_40cd_e380, is_in_save as *const c_void),
    (0x1_40cd_e0b0, forget as *const c_void),
    (0x1_40d0_9c70, save_count as *const c_void),
    (0x1_40d0_9a20, save_form as *const c_void),
    (0x1_40d0_6dc0, load_count as *const c_void),
    (0x1_40d0_6bc0, load_form as *const c_void),
    (0x1_4011_5390, find_plugin as *const c_void),
];

/// The forms that a save says something about.
static IN_SAVE: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());
/// What a save has or gets: how many forms there are, and then these.
static SAVED: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// How much of it was read.
static PLACE: AtomicUsize = AtomicUsize::new(0);

extern "win64" fn is_in_save(_: Object, id: u32) -> bool {
    locked(&IN_SAVE).contains(&id)
}

extern "win64" fn forget(_: Object, id: u32) {
    locked(&IN_SAVE).remove(&id);
}

extern "win64" fn save_count(_: Object, count: u32) {
    locked(&SAVED).push(count);
}

extern "win64" fn save_form(_: Object, id: u32, _: u32) {
    locked(&SAVED).push(id);
}

extern "win64" fn load_count(_: Object) -> u32 {
    locked(&SAVED)[PLACE.fetch_add(1, Relaxed)]
}

extern "win64" fn load_form(buffer: Object, id: Object) -> bool {
    write(id, 0, load_count(buffer));
    true
}

/// The plugins of the test. Small ones have another kind of numbers.
const PLUGINS: [(&str, Slot); 4] = [
    ("Main.esm", Slot::Normal(0)),
    ("More.esp", Slot::Normal(1)),
    ("Small.esl", Slot::Small(0x123)),
    ("Abc.esp", Slot::Normal(0xAB)),
];

/// Stands in for what finds a plugin by its name.
extern "win64" fn find_plugin(_: Object, name: *const c_char) -> Object {
    /// The plugins as the game knows them, with what says which numbers their forms have.
    static IN_GAME: LazyLock<[Object; PLUGINS.len()]> = LazyLock::new(|| {
        const FILE_SIZE: usize = 0x600;
        const FILE_FLAGS: usize = 0x334;
        const IS_SMALL: u32 = 1 << 9;
        const SLOT: usize = 0x370;
        const SMALL_SLOT: usize = 0x372;
        PLUGINS.map(|(_, slot)| {
            let plugin = memory(FILE_SIZE);
            match slot {
                Slot::Normal(slot) => write(plugin, SLOT, slot),
                Slot::Small(slot) => {
                    write(plugin, FILE_FLAGS, IS_SMALL);
                    write(plugin, SLOT, 0xFE_u8);
                    write(plugin, SMALL_SLOT, slot);
                }
            }
            plugin
        })
    });

    let name = shared::text(name);
    PLUGINS.iter().position(|(plugin, _)| plugin.eq_ignore_ascii_case(&name)).map_or(0, |place| IN_GAME[place])
}

/// Numbers around those where something changes, and others.
fn some_numbers() -> impl Iterator<Item = u32> {
    let borders =
        [0, 1, 0x7FF, 0x800, 0x3F_FFFF, 0xFF_FFFF, 0x100_0000, 0xFE00_0000, 0xFF00_0000, 0xFF00_0800, u32::MAX];
    let near = borders.into_iter().flat_map(|number: u32| [number.wrapping_sub(1), number, number.wrapping_add(1)]);
    let mut random = Random::new(1);
    near.chain((0..2_000).map(move |_| random.number()))
}

#[test]
#[ignore = "needs the game's executable"]
fn numbers_say_the_same() {
    const IS_BUILT_IN: usize = 0x1_4015_41f0;
    const FORM_IS_BUILT_IN: usize = 0x1_4015_4210;
    const IS_MADE: usize = 0x1_4015_3cc0;
    const IS_SAME_IN_PLUGIN: usize = 0x1_4015_47e0;

    let game = alone();
    let form = memory(0x40);
    let others = [0, 1, 0x0100_0000, 0xFF00_0000, 0x0080_0000];
    for number in some_numbers() {
        let id = FormId(number);
        write(form, ID, number);
        assert_eq!(id.is_built_in(), call!(game, IS_BUILT_IN, fn(u32) -> bool, number), "{id}");
        assert_eq!(id.is_built_in(), call!(game, FORM_IS_BUILT_IN, fn(Object) -> bool, form), "{id}");
        assert_eq!(id.is_made(), call!(game, IS_MADE, fn(Object) -> bool, form), "{id}");
        for other in others.map(|change| number ^ change) {
            let theirs = call!(game, IS_SAME_IN_PLUGIN, fn(Object, u32) -> bool, form, other);
            assert_eq!(id.in_plugin() == FormId(other).in_plugin(), theirs, "{id} {other:#x}");
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn made_forms_get_the_same_numbers() {
    const TAKE: usize = 0x1_4011_5740;
    const RELEASE: usize = 0x1_4011_56a0;
    const RESERVE: usize = 0x1_4015_2ef0;
    const IS_RESERVED: usize = 0x1_4015_3090;
    const SAVE_RESERVED: usize = 0x1_4015_3120;
    const LOAD_RESERVED: usize = 0x1_4015_3200;
    const FORGET_RESERVED: usize = 0x1_4015_3460;
    const SET_ID: usize = 0x1_4015_4800;
    const FORM_BY_NUMBER: usize = 0x1_4015_2c90;
    /// The size of the object with all forms, and where it has the next number.
    const DATA_SIZE: usize = 0x1100;
    const NEXT: usize = 0xFA0;
    /// How many numbers were released.
    const RELEASED: usize = 0x1000;

    let game = alone();
    let data = memory(DATA_SIZE);
    let mut random = Random::new(5);
    // What is made here stays among the forms of the game, so each round has numbers of its own.
    for round in 0..40_u32 {
        call!(game, FORGET_RESERVED, fn(Object), 0);
        locked(&IN_SAVE).clear();
        // The last round begins shortly before the end.
        let first = if round == 39 { 0xFF3F_FFF0 } else { 0xFF00_0800 + round * 0x1000 };
        write(data, NEXT, first);
        write(data, RELEASED, 0_u32);
        let mut ours = MadeNumbers { next: FormId(first), ..MadeNumbers::default() };
        let mut forms: BTreeMap<u32, Object> = BTreeMap::new();
        for _ in 0..300 {
            let near = first.wrapping_add(random.below(200)) | 0xFF00_0000;
            match random.below(8) {
                0 => {
                    ours.reserved.insert(FormId(near));
                    call!(game, RESERVE, fn(u32), near);
                }
                1 => drop(locked(&IN_SAVE).insert(near)),
                2 if random.below(2) == 0 => {
                    // Also some that were never given out.
                    let id = if random.below(4) == 0 { random.number() } else { near };
                    ours.release(FormId(id));
                    call!(game, RELEASE, fn(Object, u32), data, id);
                }
                2 => {
                    if let Some((id, form)) = forms.pop_first() {
                        // A form without a number is no longer among all forms.
                        call!(game, SET_ID, fn(Object, u32, bool), form, 0, false);
                        ours.release(FormId(id));
                        call!(game, RELEASE, fn(Object, u32), data, id);
                    }
                }
                _ => {
                    let in_save = locked(&IN_SAVE).clone();
                    let id = ours.take(|id| forms.contains_key(&id.0) || in_save.contains(&id.0)).unwrap();
                    assert_eq!(id.0, call!(game, TAKE, fn(Object) -> u32, data));
                    if random.below(2) == 0 {
                        let form = game.create_form(Tag(*b"GLOB")).unwrap().address;
                        call!(game, SET_ID, fn(Object, u32, bool), form, id.0, false);
                        assert_eq!(call!(game, FORM_BY_NUMBER, fn(u32) -> Object, id.0), form);
                        forms.insert(id.0, form);
                    }
                }
            }
            assert_eq!(ours.next.0, read::<u32>(data, NEXT));
            let is_reserved = call!(game, IS_RESERVED, fn(u32) -> bool, near);
            assert_eq!(ours.reserved.contains(&FormId(near)), is_reserved);
        }

        // Saves have a list of the reserved ones. What else a save says about them is forgotten.
        locked(&SAVED).clear();
        let mut buffer = memory(8);
        call!(game, SAVE_RESERVED, fn(Object), (&raw mut buffer).expose_provenance());
        let saved = locked(&SAVED).clone();
        assert_eq!(saved[0] as usize, ours.reserved.len());
        assert_eq!(saved[1..].iter().map(|&id| FormId(id)).collect::<BTreeSet<_>>(), ours.reserved);
        call!(game, FORGET_RESERVED, fn(Object), 0);
        assert!(ours.reserved.iter().all(|id| !call!(game, IS_RESERVED, fn(u32) -> bool, id.0)));
        PLACE.store(0, Relaxed);
        call!(game, LOAD_RESERVED, fn(Object), buffer);
        assert!(ours.reserved.iter().all(|id| call!(game, IS_RESERVED, fn(u32) -> bool, id.0)));
        assert!(ours.reserved.iter().all(|id| !locked(&IN_SAVE).contains(&id.0)));
        for form in forms.into_values() {
            call!(game, SET_ID, fn(Object, u32, bool), form, 0, false);
        }
        call!(game, FORGET_RESERVED, fn(Object), 0);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn text_finds_the_same_forms() {
    const FIND: usize = 0x1_4015_3500;
    const FIND_NAME: usize = 0x1_4015_2eb0;
    const SET_ID: usize = 0x1_4015_4800;
    /// The constructor of a form that the game's own code needs, and its size. It makes the form known by its name.
    const CREATE: usize = 0x1_402d_1b70;
    const SIZE: usize = 0x38;
    const NAME_OF_FORM: usize = 0x1_402d_2460;
    const TYPE_BY_NUMBER: usize = 0x1_4015_2c60;
    /// The game's number for such forms.
    const DEFAULT_OBJECT: u8 = 0x6F;
    /// Names that the game does not have itself. Two could be numbers.
    const NAMES: [&str; 5] = ["BasicsFirst", "BasicsSecond", "ABC0123", "Basics Third", "0BA51C5"];

    let game = alone();
    let mut theirs: BTreeMap<FormId, Object> = BTreeMap::new();
    let mut records = [&b"TES4"[..], &[0; 20]].concat();
    for (place, name) in NAMES.iter().enumerate() {
        let id = PLUGINS[place % PLUGINS.len()].1.form_id(0xA51 + place as u32);
        let c_name = CString::new(*name).unwrap();
        let form = memory(SIZE);
        call!(game, CREATE, fn(Object, *const c_char, u8, *const c_char), form, c_name.as_ptr(), 0, c_name.as_ptr());
        call!(game, SET_ID, fn(Object, u32, bool), form, id.0, false);
        assert_eq!(shared::text(call!(game, NAME_OF_FORM, fn(Object) -> *const c_char, form)), *name);
        theirs.insert(id, form);
        let field = [b"EDID", &(name.len() as u16 + 1).to_le_bytes()[..], name.as_bytes(), b"\0"].concat();
        let head = [field.len() as u32, 0, id.0, 0, 131].map(u32::to_le_bytes);
        records.extend([b"DFOB", head.as_flattened(), &field].concat());
    }
    let plugin = |(name, slot): (&str, Slot)| Plugin {
        name: name.to_owned(),
        header: Header::default(),
        slot,
        masters: (0..=0xFF).map(Slot::Normal).collect(),
    };
    let plugins = PLUGINS.map(plugin);
    let mut forms = Forms::default();
    // All numbers stay as they are.
    forms.load(&Plugin { slot: Slot::Normal(0xFF), ..plugins[0].clone() }, &records, None).unwrap();

    let mut random = Random::new(6);
    let (found, missed) = (Cell::new(0), Cell::new(0));
    let check = |text: &str| {
        let ours = forms.find(text, '|', &plugins).and_then(|id| theirs.get(&id).copied()).unwrap_or(0);
        let c_text = CString::new(text).unwrap();
        let form = call!(game, FIND, fn(*const c_char, c_char) -> Object, c_text.as_ptr(), b'|' as c_char);
        // Other forms of the game, such as actor values, are not known here.
        let form = if theirs.values().any(|&other| other == form) { form } else { 0 };
        assert_eq!(ours, form, "{text:?}");
        let count = if form == 0 { &missed } else { &found };
        count.set(count.get() + 1);
    };
    for name in NAMES {
        let c_name = CString::new(name.to_lowercase()).unwrap();
        let form = call!(game, FIND_NAME, fn(*const c_char) -> Object, c_name.as_ptr());
        assert_eq!(forms.named(Name::new(name)).map(|id| theirs[&id]), Some(form));
    }
    // The game gives the number of the type, which is 0 if there is no such form.
    for id in theirs.keys().copied().chain([FormId(0xA50), FormId(0xFF12_3456)]) {
        let kind = call!(game, TYPE_BY_NUMBER, fn(u32) -> u8, id.0);
        let expected = if forms.type_of(id) == Some(DefaultObject::TAG) { DEFAULT_OBJECT } else { 0 };
        assert_eq!(kind, expected, "{id}");
    }
    let spaces = ["", "", " ", "\t ", "\r\n", "\x0B\x0C"];
    let one_of = |random: &mut Random, texts: &[&str]| texts[random.below(texts.len() as u32) as usize].to_owned();
    for _ in 0..20_000 {
        let number = theirs.keys().nth(random.below(NAMES.len() as u32) as usize).unwrap().0;
        let form = match random.below(8) {
            0 | 1 => one_of(&mut random, &NAMES),
            2 => one_of(&mut random, &NAMES).to_uppercase(),
            3 => format!("{number:X}"),
            4 => format!("0x{number:08x}"),
            // The stand-in for `strtoul` knows no negative numbers, which the tests of `find` have.
            5 | 6 => format!("{}{:X}", one_of(&mut random, &["", "+", "0X", "00"]), number & 0xFFF),
            _ => one_of(&mut random, &["", "0", "0x", "-", "FFFFFFFFF", "A51 1", "xyz", "A51|", "G51"]),
        };
        let mut text = one_of(&mut random, &spaces) + &form + &one_of(&mut random, &spaces);
        if random.below(2) == 0 {
            let plugin = one_of(&mut random, &["main.esm", "More.esp", "SMALL.esl", "Abc.esp", "Gone.esp", ""]);
            text = one_of(&mut random, &spaces) + &plugin + &one_of(&mut random, &spaces) + "|" + &text;
        }
        check(&text);
    }
    println!("{} found, {} not", found.get(), missed.get());
    assert!(found.get() > 1_000 && missed.get() > 1_000);
}
