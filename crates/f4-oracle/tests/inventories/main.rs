//! What people and containers have: the game's own functions do the same deeds with the same things.
//!
//! The game makes its lists, and its own functions change them and give things their particulars. After each deed, both
//! have the same kinds in the same order, with the same stacks.

use std::{
    collections::BTreeMap,
    ffi::c_void,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use f4_core::random::Random;
use f4_formats::plugin::{Header, Tag};
use f4_forms::{
    FormId, FormType, Forms, Link,
    faction::Faction,
    global::Global,
    instance::{Assembly, Attached},
    item::MiscItem,
    leveled::LeveledItem,
    light::Light,
    list::Outfit,
    load_order::{Plugin, Slot},
    magic::{Enchantment, Ingestible},
    part::Part,
    person::Person,
    quest::Quest,
};
use f4_gameplay::inventory::{
    Inventory, Marks, Particulars, Stack, Then, Wearing,
    stack::{QuestAlias, UniqueNumber},
};
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};
use f4_world::ownership::{Owner, Ownership, Who};
use proptest::prelude::*;

/// An object of the game.
type Object = usize;

/// The forms that the game finds by number.
static KNOWN: Mutex<BTreeMap<u32, Object>> = Mutex::new(BTreeMap::new());

fn known() -> MutexGuard<'static, BTreeMap<u32, Object>> {
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:literal, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}

mod things;
mod worth;

/// Writes into an object of the game.
fn write<T>(object: Object, offset: usize, value: T) {
    // SAFETY: the tests only write numbers and addresses into fields of this type.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

fn read<T: Copy>(object: Object, offset: usize) -> T {
    // SAFETY: as for `write`.
    unsafe { GameForm { address: object }.get(offset) }
}

extern "win64" fn find_form(id: u32) -> Object {
    known().get(&id).copied().unwrap_or(0)
}

/// Stands in for what menus hear, and for what makes their lists new.
extern "win64" fn nothing() {}

/// The slot that the next thing is put into, which depends on forms that are not made here.
static SLOT: Mutex<u64> = Mutex::new(0);

extern "win64" fn slot(_: Object, _: Object) -> u64 {
    *SLOT.lock().unwrap_or_else(PoisonError::into_inner)
}

const KINDS: [FormId; 4] = [FormId(0x810), FormId(0x811), FormId(0x812), LAMP];
const LAMP: FormId = FormId(0x820);
const PARTS: [FormId; 3] = [FormId(0x830), FormId(0x831), COLLECTION];
/// A part that only stands for others.
const COLLECTION: FormId = FormId(0x832);
const POISON: FormId = FormId(0x840);
const MAGIC: FormId = FormId(0x841);
const PERSON: FormId = FormId(0x842);
const FACTION: FormId = FormId(0x843);
const GLOBAL: FormId = FormId(0x844);
/// A leveled list, and what stands for another one.
const LISTS: [FormId; 2] = [FormId(0x845), FormId(0x846)];
const OUTFITS: [FormId; 2] = [FormId(0x847), FormId(0x848)];
const QUESTS: [FormId; 2] = [FormId(0x849), FormId(0x84a)];

/// The forms of these tests, with the flags of their records.
const FORMS: [(Tag, FormId, u32); 18] = [
    (MiscItem::TAG, KINDS[0], 0),
    (MiscItem::TAG, KINDS[1], 0),
    (MiscItem::TAG, KINDS[2], 0),
    (Light::TAG, LAMP, 0),
    (Part::TAG, PARTS[0], 0),
    (Part::TAG, PARTS[1], 0),
    (Part::TAG, COLLECTION, 1 << 7),
    (Ingestible::TAG, POISON, 0),
    (Enchantment::TAG, MAGIC, 0),
    (Person::TAG, PERSON, 0),
    (Faction::TAG, FACTION, 0),
    (Global::TAG, GLOBAL, 0),
    (LeveledItem::TAG, LISTS[0], 0),
    (LeveledItem::TAG, LISTS[1], 0),
    (Outfit::TAG, OUTFITS[0], 0),
    (Outfit::TAG, OUTFITS[1], 0),
    (Quest::TAG, QUESTS[0], 0),
    (Quest::TAG, QUESTS[1], 0),
];

/// The forms from a plugin that is made here.
fn forms() -> &'static Forms {
    static FORMS_HERE: OnceLock<Forms> = OnceLock::new();
    FORMS_HERE.get_or_init(|| load(&FORMS.map(|(tag, id, flags)| (tag, id, flags, 131, Vec::new()))))
}

/// Forms from a plugin that is made here, by their type, number, flags, version and fields.
fn load(records: &[Made]) -> Forms {
    let header = |tag: &[u8; 4], size: u32, numbers: [u32; 4]| {
        let numbers = [size].into_iter().chain(numbers).flat_map(u32::to_le_bytes);
        tag.iter().copied().chain(numbers).collect::<Vec<u8>>()
    };
    let mut plugin = header(b"TES4", 0, [1, 0, 0, 131]);
    for (tag, id, flags, version, data) in records {
        let size = data.len() as u32;
        plugin.extend(header(b"GRUP", 48 + size, [u32::from_le_bytes(tag.0), 0, 0, 0]));
        plugin.extend(header(&tag.0, size, [*flags, id.0, 0, (*version).into()]));
        plugin.extend(data);
    }
    let made_up = Plugin {
        name: "made up.esm".to_owned(),
        header: Header::default(),
        slot: Slot::Normal(0),
        masters: Vec::new(),
    };
    let mut forms = Forms::default();
    forms.load(&made_up, &plugin, None).unwrap();
    assert!(records.iter().all(|(tag, id, ..)| forms.type_of(*id) == Some(*tag)));
    forms
}

/// A field of a record.
fn field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let Ok(size) = u16::try_from(data.len()) else {
        // Another field in front has the size.
        return [b"XXXX\x04\0", &(data.len() as u32).to_le_bytes()[..], tag, &[0; 2], data].concat();
    };
    [&tag[..], &size.to_le_bytes(), data].concat()
}

/// The game with the same forms, and without menus.
fn alone() -> MutexGuard<'static, Game> {
    let mut game = game();
    // SAFETY: the signatures are those of the originals, or nothing is read of them. All tests here want the same.
    unsafe {
        game.replace(0x1_4015_2c90, find_form as *const c_void);
        // `BGSInventoryInterface::HandleItemRemoval`, `BGSEquipType::GetEquipSlotIndex`.
        game.replace(0x1_401a_4050, nothing as *const c_void);
        game.replace(0x1_4013_f710, slot as *const c_void);
    }
    if !known().contains_key(&LAMP.0) {
        for (tag, id, flags) in FORMS {
            let form = game.create_form(tag).unwrap().address;
            write(form, 0x10, flags);
            write(form, 0x14, id.0);
            known().insert(id.0, form);
        }
    }
    game
}

/// Memory of the game.
fn allocate(game: &Game, size: u32) -> Object {
    call!(game, 0x1_4000_30d0, fn(u32) -> Object, size)
}

/// The same as [`make_particulars`], with what the game calculates from parts beside them. That is there if they are more
/// than an empty list, and counts when things are compared, but the tests do not look into it.
fn make_calculated(game: &Game, particulars: &Particulars) -> Object {
    let list = make_particulars(game, particulars);
    let parts = particulars.assembly.as_ref();
    if parts.is_some_and(|assembly| assembly.template.is_some() || !assembly.parts.is_empty()) {
        let extra = call!(game, 0x1_400c_5bf0, fn(Object) -> Object, allocate(game, 0x28));
        call!(game, 0x1_4004_2fa0, fn(Object, Object) -> Object, list, extra);
    }
    list
}

/// A new list of extra data of the game that says the same.
fn make_particulars(game: &Game, particulars: &Particulars) -> Object {
    let list = call!(game, 0x1_4008_0750, fn(Object) -> Object, allocate(game, 0x28));
    let add = |extra: Object| call!(game, 0x1_4004_2fa0, fn(Object, Object) -> Object, list, extra);
    let Particulars { item, ownership, assembly, part_rank, scale, unique, .. } = particulars;
    if let Some(health) = item.health() {
        call!(game, 0x1_4008_6ec0, fn(Object, f32), list, health);
    }
    if let Some(charge) = item.charge {
        add(call!(game, 0x1_400b_8880, fn(Object, f32) -> Object, allocate(game, 0x20), charge));
    }
    if let Some(time_left) = item.time_left {
        call!(game, 0x1_4008_7090, fn(Object, f32), list, time_left);
    }
    if let Some((poison, hits)) = item.poison {
        call!(game, 0x1_4008_fce0, fn(Object, Object, u32), list, find_form(poison.id.0), hits);
    }
    if let Some((magic, charge)) = item.enchantment {
        call!(game, 0x1_4009_8ec0, fn(Object, Object, u16, bool), list, find_form(magic.id.0), charge, false);
    }
    if let Some(from) = item.leveled_list {
        call!(game, 0x1_4008_8300, fn(Object, u32), list, from.0);
    }
    if let Some(outfit) = item.outfit {
        call!(game, 0x1_4008_8d60, fn(Object, Object), list, find_form(outfit.0));
    }
    if let Some(rounds) = item.rounds {
        call!(game, 0x1_4009_74c0, fn(Object, u32), list, rounds);
    }
    if let Some(QuestAlias { quest, alias }) = particulars.given_for {
        call!(game, 0x1_4008_a750, fn(Object, Object, u32), list, find_form(quest.id.0), alias);
    }
    if let Some(key) = item.favorite_key {
        call!(game, 0x1_4008_a5e0, fn(Object, i8), list, key);
    }
    if item.is_not_to_wear {
        add(call!(game, 0x1_400b_87b0, fn(Object) -> Object, allocate(game, 0x18)));
    }
    if item.is_to_wear {
        add(call!(game, 0x1_400b_8760, fn(Object) -> Object, allocate(game, 0x18)));
    }
    if let Some(name) = &item.name
        && let f4_world::item::NameSource::Written(name) = &name.source
    {
        let name = [name.as_bytes(), &[0]].concat();
        call!(game, 0x1_4008_9440, fn(Object, *const u8), list, name.as_ptr());
    }
    if let Some(Owner { who: Who::Base(owner), is_no_crime }) = ownership.owner {
        call!(game, 0x1_4008_6740, fn(Object, Object, bool), list, find_form(owner.id.0), is_no_crime);
    }
    if let Some(rank) = ownership.rank {
        call!(game, 0x1_4008_6ab0, fn(Object, i32), list, rank);
    }
    if let Some(global) = ownership.global {
        call!(game, 0x1_4008_69d0, fn(Object, Object), list, find_form(global.id.0));
    }
    if let Some(assembly) = assembly {
        let extra = call!(game, 0x1_4004_2480, fn(Object) -> Object, allocate(game, 0x28));
        for &Attached { part, index, rank, .. } in &assembly.parts {
            let part = find_form(part.id.0);
            call!(game, 0x1_4003_bf70, fn(Object, Object, u8, u8, bool), extra, part, index, rank, false);
        }
        write(extra, 0x20, assembly.template.unwrap_or(u16::MAX));
        for (place, attached) in assembly.parts.iter().enumerate() {
            write(read(read(extra, 0x18), 0), place * 8 + 6, attached.is_disabled);
        }
        add(extra);
    }
    if let Some(rank) = part_rank {
        call!(game, 0x1_4008_9630, fn(Object, u32), list, *rank);
    }
    if let Some(scale) = scale {
        call!(game, 0x1_4008_7410, fn(Object, f32), list, scale.factor());
    }
    if let Some(UniqueNumber { number, container }) = unique {
        call!(game, 0x1_4009_7c70, fn(Object, u16, u32), list, *number, container.0);
    }
    if particulars.is_known {
        call!(game, 0x1_4009_83b0, fn(Object, u32, bool), list, IS_KNOWN, true);
    }
    list
}

/// The bit of `ExtraFlags` for what the player was told about.
const IS_KNOWN: u32 = 1 << 1;

/// A record of a made-up plugin: type, number, flags, version and fields.
type Made = (Tag, FormId, u32, u16, Vec<u8>);
/// What a list has: kinds with their stacks, and each with its number, marks and extra data.
type Listed = Vec<(FormId, Vec<(u32, u16, Extras)>)>;
/// Extra data by kind, as numbers.
type Extras = BTreeMap<u8, Vec<u64>>;

/// What a list of extra data of the game says.
fn extras_there(list: Object) -> Extras {
    let id = |form: Object| if form == 0 { 0 } else { u64::from(read::<u32>(form, 0x14)) };
    let mut extras = Extras::new();
    let mut next: Object = read(list, 8);
    while next != 0 {
        let (word, form): (u32, Object) = (read(next, 0x18), read(next, 0x18));
        let kind: u8 = read(next, 0x12);
        let value = match kind {
            0x25 | 0x28 | 0x27 | 0x2f | 0x23 | 0x2e | 0x8e | 0xc9 | 0xa0 | 0x6a => vec![word.into()],
            0x3e => vec![word.into(), id(read(next, 0x20))],
            0x9b => vec![u64::from(read::<u16>(next, 0x18)), id(read(next, 0x20))],
            0x21 => vec![id(form), u64::from(read::<u8>(next, 0x24))],
            0x22 => vec![id(form)],
            0x95 => vec![id(form), u64::from(read::<u32>(next, 0x20))],
            0x49 => vec![u64::from(read::<u8>(next, 0x18))],
            0x9f => vec![u64::from(read::<u16>(next, 0x18)), u64::from(read::<u32>(next, 0x1c))],
            0x3d | 0x96 | 0x99 => vec![],
            0x35 => {
                let values: Object = form;
                let count = if values == 0 { 0 } else { read::<u32>(read(values, 0), read::<u32>(values, 8) as usize) };
                let parts = (0..(count & 0xff_ffff) as usize / 8).map(|place| read::<u64>(read(values, 0), place * 8));
                let parts = parts.map(|part| part & 0xff_ffff_ffff_ffff);
                [u64::from(read::<u16>(next, 0x20))].into_iter().chain(parts).collect()
            }
            0xba => {
                next = read(next, 8);
                continue;
            }
            other => panic!("nobody gave anything {other:#x}"),
        };
        extras.insert(kind, value);
        next = read(next, 8);
    }
    extras
}

/// The same for ours.
fn extras_here(particulars: &Particulars) -> Extras {
    let Particulars { item, ownership, assembly, part_rank, scale, unique, is_known, given_for, .. } = particulars;
    let float = |number: f32| vec![u64::from(number.to_bits())];
    let assembly = assembly.as_ref().map(|assembly| {
        let part = |part: &Attached| {
            let numbers = [part.index, part.rank, part.is_disabled.into(), 0];
            u64::from(part.part.id.0) | u64::from(u32::from_le_bytes(numbers)) << 32
        };
        [assembly.template.unwrap_or(u16::MAX).into()].into_iter().chain(assembly.parts.iter().map(part)).collect()
    });
    let owner = ownership.owner.map(|owner| match owner.who {
        Who::Base(base) => vec![base.id.0.into(), owner.is_no_crime.into()],
        Who::Actor(actor) => panic!("nobody gave anything to {actor}"),
    });
    let all = [
        (0x25, item.health().map(float)),
        (0x28, item.charge.map(float)),
        (0x27, item.time_left.map(float)),
        (0x2f, scale.map(|scale| float(scale.factor()))),
        (0x3e, item.poison.map(|(poison, hits)| vec![hits.into(), poison.id.0.into()])),
        (0x9b, item.enchantment.map(|(magic, charge)| vec![charge.into(), magic.id.0.into()])),
        (0x21, owner),
        (0x22, ownership.global.map(|global| vec![global.id.0.into()])),
        (0x23, ownership.rank.map(|rank| vec![rank.cast_unsigned().into()])),
        (0x2e, item.leveled_list.map(|list| vec![list.0.into()])),
        (0x8e, item.outfit.map(|outfit| vec![outfit.0.into()])),
        (0x6a, item.rounds.map(|rounds| vec![rounds.into()])),
        (0x95, given_for.map(|given| vec![given.quest.id.0.into(), given.alias.into()])),
        (0x49, item.favorite_key.map(|key| vec![key.cast_unsigned().into()])),
        (0xc9, part_rank.map(|rank| vec![rank.into()])),
        (0x9f, unique.map(|unique| vec![unique.number.into(), unique.container.0.into()])),
        (0xa0, is_known.then(|| vec![IS_KNOWN.into()])),
        (0x3d, item.is_not_to_wear.then(Vec::new)),
        (0x96, item.is_to_wear.then(Vec::new)),
        (0x99, item.name.as_ref().map(|_| Vec::new())),
        (0x35, assembly),
    ];
    all.into_iter().filter_map(|(kind, value)| Some((kind, value?))).collect()
}

/// Some particulars, which are often those of something else too.
fn any_particulars(random: &mut Random) -> Particulars {
    let mut particulars = Particulars::default();
    let seldom = |random: &mut Random| random.below(6) == 0;
    let item = &mut particulars.item;
    if seldom(random) {
        item.set_health([0.5, 1.2, 0.0][random.below(3) as usize]);
    }
    item.charge = seldom(random).then(|| random.below(2) as f32);
    item.time_left = seldom(random).then(|| random.below(2) as f32 * 10.0);
    item.poison = seldom(random).then(|| (Link::new(POISON), 1 + random.below(2)));
    item.enchantment = seldom(random).then(|| (Link::new(MAGIC), random.below(2) as u16));
    item.leveled_list = seldom(random).then(|| LISTS[random.below(2) as usize]);
    item.outfit = seldom(random).then(|| OUTFITS[random.below(2) as usize]);
    item.rounds = seldom(random).then(|| 1 + random.below(2));
    item.favorite_key = (random.below(4) == 0).then(|| random.integer_between(-1, 3) as i8);
    item.is_not_to_wear = seldom(random);
    item.is_to_wear = seldom(random);
    if seldom(random) {
        item.rename(["Iron", "iron", "Lead"][random.below(3) as usize]);
    }
    let owner = [PERSON, FACTION][random.below(2) as usize];
    particulars.ownership = Ownership {
        owner: seldom(random).then(|| Owner { who: Who::Base(Link::new(owner)), is_no_crime: random.below(2) == 0 }),
        rank: seldom(random).then(|| random.integer_between(0, 1)),
        global: seldom(random).then(|| Link::new(GLOBAL)),
    };
    particulars.assembly = (random.below(3) == 0).then(|| Assembly {
        template: [None, Some(0), Some(1)][random.below(3) as usize],
        parts: (0..random.below(4)).map(|_| any_part(random)).collect(),
    });
    particulars.part_rank = seldom(random).then(|| random.below(2));
    particulars.scale = seldom(random).then(|| f4_world::Scale::from_factor(1.5));
    particulars.unique = seldom(random).then(|| UniqueNumber { number: 1 + random.below(2) as u16, container: PERSON });
    particulars.is_known = seldom(random);
    particulars.given_for = seldom(random)
        .then(|| QuestAlias { quest: Link::new(QUESTS[random.below(2) as usize]), alias: random.below(2) });
    particulars
}

fn any_part(random: &mut Random) -> Attached {
    Attached {
        part: Link::new(PARTS[random.below(3) as usize]),
        index: random.below(2) as u8,
        rank: 1 + random.below(4).saturating_sub(2) as u8,
        is_disabled: random.below(5) == 0,
    }
}

/// Settings of a test whose cases make objects, which the game never frees.
fn few_cases() -> ProptestConfig {
    ProptestConfig { cases: 300, ..ProptestConfig::default() }
}

/// An empty list of the game.
fn make_list(game: &Game) -> Object {
    const NO_OWNER: u32 = 0;
    let list = allocate(game, 0x80);
    call!(game, 0x1_401a_b0e0, fn(Object, Object, &u32) -> Object, list, 0, &NO_OWNER)
}

/// What a list of the game has: kinds with their stacks, and each with its number, marks and extra data.
fn list_there(list: Object) -> Listed {
    let items: Object = read(list, 0x58);
    let items = (0..read::<u32>(list, 0x68) as usize).map(|place| items + place * 0x10);
    let stacks = |item: Object| {
        let mut stacks = Vec::new();
        let mut next: Object = read(item, 8);
        while next != 0 {
            let count = read(next, 0x20);
            // What is left of an empty one shares its extra data with what was taken out of it.
            let extras = if count == 0 { Extras::new() } else { extras_there(read(next, 0x18)) };
            stacks.push((count, read(next, 0x24), extras));
            next = read(next, 0x10);
        }
        stacks
    };
    items.map(|item| (FormId(read(read(item, 0), 0x14)), stacks(item))).collect()
}

fn list_here(inventory: &Inventory) -> Listed {
    let stack = |stack: &Stack| {
        let extras = if stack.count == 0 { Extras::new() } else { extras_here(&stack.particulars) };
        (stack.count, stack.marks.bits(), extras)
    };
    inventory.held().iter().map(|held| (held.object(), held.stacks().iter().map(stack).collect())).collect()
}

/// The place in the game of a kind in a list.
fn item_there(list: Object, kind: FormId) -> Option<Object> {
    let items: Object = read(list, 0x58);
    let mut items = (0..read::<u32>(list, 0x68) as usize).map(|place| items + place * 0x10);
    items.find(|&item| read::<u32>(read(item, 0), 0x14) == kind.0)
}

proptest! {
    #![proptest_config(few_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_things_are_alike(seed: u32) {
        let (game, forms) = (alone(), forms());
        let random = &mut Random::new(seed);
        for _ in 0..40 {
            let ours = any_particulars(random);
            // Most differ in one thing at most.
            let mut other = ours.clone();
            let new = any_particulars(random);
            match random.below(14) {
                0 => other.item = new.item,
                1 => other.ownership = new.ownership,
                2 => other.assembly = new.assembly,
                3 => other.part_rank = new.part_rank,
                4 => other.scale = new.scale,
                5 => other.unique = new.unique,
                6 => other.is_known = new.is_known,
                7 => other.item.favorite_key = new.item.favorite_key,
                8 => if let Some(assembly) = &mut other.assembly { assembly.parts.reverse() },
                9 => if let Some(part) = other.assembly.as_mut().and_then(|assembly| assembly.parts.first_mut()) {
                    *part = any_part(random);
                },
                10 => if let Some(assembly) = &mut other.assembly { assembly.template = Some(1) },
                11 => other.item.time_left = new.item.time_left,
                12 => other.item.name = new.item.name,
                _ => {}
            }
            let theirs = [&ours, &other].map(|particulars| make_calculated(&game, particulars));
            assert_eq!(extras_there(theirs[0]), extras_here(&ours));
            let differs = call!(game, 0x1_4008_28b0, fn(Object, Object) -> bool, theirs[0], theirs[1]);
            assert_eq!(ours.can_join(&other, forms), !differs, "{ours:?} {other:?}");
            let differs = call!(game, 0x1_4008_28d0, fn(Object, Object) -> bool, theirs[0], theirs[1]);
            assert_eq!(ours.looks_like(&other, forms), !differs, "{ours:?} {other:?}");
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_deeds_lead_to_the_same_stacks(seed: u32) {
        let (game, forms) = (alone(), forms());
        let random = &mut Random::new(seed);
        let theirs = make_list(&game);
        let mut ours = Inventory::default();
        // Few, so that many are alike.
        let things: Vec<_> = (0..5).map(|_| any_particulars(random)).collect();
        let thing = |random: &mut Random| {
            if random.below(3) == 0 { Particulars::default() } else { things[random.below(5) as usize].clone() }
        };
        for deed in 0..40 {
            let kind = KINDS[random.below(4) as usize];
            let form = find_form(kind.0);
            let stacks = ours.get(kind).map_or(0, |held| held.stacks().len() as u32);
            let place = random.below(stacks + 1) as usize;
            let action = random.below(16);
            match action {
                0..=4 => {
                    let (count, particulars) = (1 + random.below(5), thing(random));
                    let marks = if random.below(4) == 0 { random.below(64) as u16 } else { 0 };
                    let list = make_calculated(&game, &particulars);
                    call!(game, 0x1_401a_b460, fn(Object, Object, u32, Object, u16), theirs, form, count, list, marks);
                    ours.add(kind, Stack { count, marks: Marks::from_bits_retain(marks), particulars }, forms);
                }
                5..=7 if (place as u32) < stacks => {
                    let mut remove = |count, waits| {
                        let removed = call!(game, 0x1_401a_bfb0, fn(Object, Object, u32, u32, bool) -> u32,
                            theirs, form, place as u32, count, waits);
                        let then = if waits { Then::Wait } else { Then::Join };
                        assert_eq!(ours.remove(kind, place, count, then, forms), removed);
                        assert_eq!(list_here(&ours), list_there(theirs), "deed {deed}: {waits}");
                    };
                    let (count, next) = (random.below(7), random.below(7));
                    if stacks > 1 && random.below(4) == 0 {
                        remove(count, true);
                        // What waited joins with this one.
                        remove(next, false);
                    } else {
                        remove(count, false);
                    }
                }
                8 | 9 => if let Some(item) = item_there(theirs, kind) {
                    let like = (random.below(3) > 0).then(|| thing(random));
                    let list = like.as_ref().map_or(0, |like| make_calculated(&game, like));
                    let (is_on, is_fixed, is_forced) = (random.below(3) > 0, random.below(3) == 0, random.below(2) == 0);
                    let slot = random.below(5);
                    *SLOT.lock().unwrap_or_else(PoisonError::into_inner) = slot.into();
                    // The game reads what is not there if it splits a stack that it was not told to look for. And the
                    // others get what it was told, which differs if one is a favorite and the other is not.
                    let meant = ours.get(kind).into_iter().flat_map(|held| held.stacks());
                    let meant = like.as_ref().and_then(|like| {
                        meant.map(|stack| &stack.particulars).find(|particulars| like.can_join(particulars, forms))
                    });
                    let count = if meant.is_some() && meant == like.as_ref() { 1 + random.below(4) } else { u32::MAX };
                    call!(game, 0x1_401a_6fd0, fn(Object, bool, Object, Object, u32, bool, bool),
                        item, is_on, list, 0, count, is_fixed, is_forced);
                    let slot = Marks::of_slot(slot as usize);
                    let wearing = Wearing { like: like.as_ref(), slot, is_fixed, is_forced };
                    if is_on {
                        ours.put_on(kind, count, wearing, forms);
                    } else {
                        ours.take_off(kind, wearing, forms);
                    }
                },
                10 => {
                    let is_fixed = random.below(2) == 0;
                    call!(game, 0x1_401a_bde0, fn(Object, Object, bool), theirs, form, is_fixed);
                    ours.set_fixed(kind, is_fixed, forms);
                }
                11 => if let Some(item) = item_there(theirs, kind) {
                    let place = (random.below(2) == 0).then_some(place);
                    let key = (random.below(3) > 0).then(|| random.integer_between(-1, 5) as i8);
                    call!(game, 0x1_401a_7210, fn(Object, u32, i8),
                        item, place.map_or(u32::MAX, |place| place as u32), key.unwrap_or(-2));
                    ours.set_favorite(kind, place, key, forms);
                },
                12 => {
                    let hits = random.below(3);
                    call!(game, 0x1_401a_c6c0, fn(Object, Object, Object, u32), theirs, form, find_form(POISON.0), hits);
                    ours.poison(kind, Link::new(POISON), hits, forms);
                }
                13 => {
                    let magic = (random.below(3) > 0).then(|| Link::new(MAGIC));
                    let there = magic.map_or(0, |magic: Link<Enchantment>| find_form(magic.id.0));
                    call!(game, 0x1_401a_c760, fn(Object, Object, Object), theirs, form, there);
                    ours.enchant(kind, magic, forms);
                }
                14 => {
                    let seconds = random.integer_between(-10, 10) as f32;
                    if random.below(2) == 0 {
                        call!(game, 0x1_401a_c2d0, fn(Object, f32), theirs, seconds);
                        ours.set_torch_time(seconds, forms);
                    } else {
                        let left = call!(game, 0x1_401a_c3e0, fn(Object, f32) -> f32, theirs, seconds);
                        if let Some(ours) = ours.change_torch_time(seconds, forms) {
                            assert_eq!(ours, left);
                        }
                    }
                }
                15 if random.below(4) == 0 => {
                    if random.below(2) == 0 {
                        call!(game, 0x1_401a_c270, fn(Object), theirs);
                        ours.remove_where(|stack| stack.marks.contains(Marks::IS_TEMPORARY), forms);
                    } else {
                        call!(game, 0x1_401a_c290, fn(Object), theirs);
                        ours.remove_where(|stack| stack.particulars.item.leveled_list.is_some(), forms);
                    }
                }
                _ => {}
            }
            assert_eq!(list_here(&ours), list_there(theirs), "deed {deed}: {action}");
            assert_eq!(ours.count(kind), call!(game, 0x1_401a_bb40, fn(Object, Object) -> u32, theirs, form));
            if let Some(item) = item_there(theirs, kind) {
                let held = ours.get(kind).unwrap();
                assert_eq!(held.used_slots(), call!(game, 0x1_401a_6c60, fn(Object) -> u32, item));
                let key = call!(game, 0x1_401a_7190, fn(Object, u32) -> i8, item, u32::MAX);
                assert_eq!(held.favorite_key().unwrap_or(-2), key);
            }
        }
    }
}

/// `BSScrapArray`.
#[repr(C)]
struct ScrapArray {
    heap: usize,
    items: usize,
    capacity: u64,
    size: u32,
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_things_are_put_on_again() {
    let (game, forms) = (alone(), forms());
    let random = &mut Random::new(1);
    let mut count = 0;
    for _ in 0..200 {
        let theirs = make_list(&game);
        let mut ours = Inventory::default();
        for _ in 0..random.below(10) {
            let kind = KINDS[random.below(4) as usize];
            let (marks, particulars) = (random.below(32) as u16, any_particulars(random));
            let list = make_particulars(&game, &particulars);
            call!(game, 0x1_401a_b460, fn(Object, Object, u32, Object, u16), theirs, find_form(kind.0), 1, list, marks);
            ours.add(kind, Stack { count: 1, marks: Marks::from_bits_retain(marks), particulars }, forms);
        }
        let mut places = ScrapArray { heap: 0, items: 0, capacity: 0, size: 0 };
        call!(game, 0x1_401a_be70, fn(Object, &mut ScrapArray), theirs, &mut places);
        let places: Vec<_> = (0..places.size as usize).map(|place| read::<[u32; 2]>(places.items, place * 8)).collect();
        let again = ours.take_to_wear_again().into_iter().map(|(kind, stack)| [kind as u32, stack as u32]);
        assert_eq!(again.collect::<Vec<_>>(), places);
        assert_eq!(list_here(&ours), list_there(theirs));
        count += places.len();
    }
    assert!(count > 0);
}

/// Somebody puts one of three on that cannot be taken off. In the game, both halves of the stack have the same extra
/// data then, so that what happens to one happens to the other. Ours are apart, as `halves_of_a_stack_are_changed_apart`
/// says beside the code.
#[test]
#[ignore = "needs the game's executable"]
fn the_game_confuses_halves_of_a_stack() {
    let game = alone();
    let (theirs, own) = (make_list(&game), make_particulars(&game, &Particulars::default()));
    call!(game, 0x1_401a_b460, fn(Object, Object, u32, Object, u16), theirs, find_form(KINDS[0].0), 3, own, 0);
    *SLOT.lock().unwrap_or_else(PoisonError::into_inner) = 0;
    let item = item_there(theirs, KINDS[0]).unwrap();
    call!(game, 0x1_401a_6fd0, fn(Object, bool, Object, Object, u32, bool, bool), item, true, own, 0, 1, true, false);
    call!(game, 0x1_401a_7210, fn(Object, u32, i8), item, 0, 4);
    let stacks = &list_there(theirs)[0].1;
    let keys: Vec<_> = stacks.iter().map(|(count, _, extras)| (*count, extras[&0x49].clone())).collect();
    assert_eq!(keys, [(1, vec![4]), (2, vec![4])]);
}
