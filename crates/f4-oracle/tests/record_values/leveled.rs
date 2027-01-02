//! Leveled lists.

use std::ffi::{CStr, c_char};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Form, FormType,
    item::MiscItem,
    leveled::{Leveled, LeveledCharacter, LeveledItem, LeveledSpell},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare, field, labels::make_labels, linked::number_of, models::same_swapped_model, number_field,
    parts::same_object, raw, read, shown,
};

pub const SPECIAL: Special = Special::NONE;

/// Compares what all leveled lists have.
fn same_leveled(ours: &Leveled, theirs: &GameForm) {
    let theirs = GameForm { address: theirs.address + 0x68 };
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let [count, chance_of_none, flags, most] = theirs.get::<[u8; 4]>(0x29);
        assert_eq!([ours.chance_of_none, ours.flags, ours.most], [chance_of_none, flags, most]);
        assert_eq!([raw(ours.global_chance_of_none)], theirs.get::<[u64; 1]>(8));
        let special = game().function::<extern "win64" fn(usize) -> u64>(0x1_4015_b830)(theirs.address);
        assert_eq!(raw(ours.special_global), number_of(special));
        let keywords = GameForm { address: theirs.get(0x10) };
        let keywords = if keywords.address == 0 { Vec::new() } else { keywords.array::<[u64; 2]>(0) };
        let keywords: Vec<_> = keywords.into_iter().map(|[keyword, chance]| (keyword, chance as u32)).collect();
        let ours_are = ours.keywords.iter().map(|&(keyword, chance)| (u64::from(keyword.id.0), chance));
        assert_eq!(ours_are.collect::<Vec<_>>(), keywords);
        if ours.entries.len() > u8::MAX.into() {
            // Another test shows what the game does with so many.
            return;
        }
        assert_eq!(ours.entries.len(), usize::from(count));
        let entries = GameForm { address: theirs.get(0x18) };
        for (place, ours) in ours.entries.iter().enumerate() {
            let theirs = GameForm { address: entries.address + place * 0x18 };
            assert_eq!((raw(ours.form), ours.count, ours.level), (theirs.get(0), theirs.get(0x10), theirs.get(0x12)));
            assert_eq!(ours.chance_of_none, theirs.get::<u8>(0x14));
            let owner = GameForm { address: theirs.get(8) };
            let theirs = (owner.address != 0).then(|| (owner.get(0), owner.get(8), owner.get(0x10)));
            let ours = ours.ownership.map(|owner| (raw(owner.owner), owner.condition, owner.health.to_bits()));
            assert_eq!(ours, theirs);
        }
    }
}

/// Compares a leveled list of items.
fn same_leveled_item(ours: &Form<LeveledItem>, theirs: &GameForm) {
    same_object(ours, theirs);
    same_leveled(&ours.data.list, theirs);
    // SAFETY: the signature is that of the original.
    unsafe {
        let title = game().function::<extern "win64" fn(usize) -> *const c_char>(0x1_4031_c800)(theirs.address + 0x68);
        let title = if title.is_null() { c"" } else { CStr::from_ptr(title) };
        assert_eq!(shown(&ours.data.title), f4_formats::reader::text(title.to_bytes()));
    }
}

/// Compares a leveled list of people.
fn same_leveled_character(ours: &Form<LeveledCharacter>, theirs: &GameForm) {
    same_object(ours, theirs);
    same_leveled(&ours.data.list, theirs);
    same_swapped_model(&ours.data.model, theirs, 0x98);
}

/// Compares a leveled list of spells.
fn same_leveled_spell(ours: &Form<LeveledSpell>, theirs: &GameForm) {
    same_object(ours, theirs);
    same_leveled(&ours.data.list, theirs);
}

/// A made-up leveled list, some of whose entries have no form.
fn any_leveled(random: &mut Random) -> Vec<u8> {
    let mut data = Vec::new();
    let count = random.below(12);
    for _ in 0..random.below(3) {
        data.extend(field(Tag(*b"LLCT"), &[(count + random.below(3)).saturating_sub(1) as u8]));
    }
    for index in 0..count {
        let form = if random.below(6) == 0 { 0 } else { 0x100 + index };
        let mut entry = Vec::new();
        entry.extend((random.below(4) as u16).to_le_bytes());
        entry.extend((random.below(4) as u16).to_le_bytes());
        entry.extend(form.to_le_bytes());
        entry.extend(random.number().to_le_bytes());
        data.extend(field(Tag(*b"LVLO"), &entry));
        for _ in 0..random.below(4).saturating_sub(1) {
            let owner: Vec<_> = (0..3).flat_map(|_| random.below(99).to_le_bytes()).collect();
            data.extend(field(Tag(*b"COED"), &owner));
        }
    }
    let globals = [Tag(*b"LVSG"), Tag(*b"LVLG")].map(|tag| (tag, random.below(3)));
    data.extend(globals.into_iter().filter(|(_, id)| *id != 0).flat_map(|(tag, id)| field(tag, &id.to_le_bytes())));
    data
}

#[test]
#[ignore = "needs the game's executable"]
fn too_many_places_of_components_do_no_harm() {
    make_labels();
    let data = [number_field(b"CVPA", &[1, 5, 2, 5]), field(Tag(*b"CDIX"), &[7, 8, 9])].concat();
    let theirs = game().load_form(MiscItem::TAG, 131, &data);
    // SAFETY: the places and types are those of the original's class.
    let order = unsafe { GameForm { address: theirs.get(0x160) }.get::<[u8; 2]>(0) };
    assert_eq!((order, read::<MiscItem>(131, &data, None).data.component_order), ([7, 0], vec![7, 8]));
}

#[test]
#[ignore = "needs the game's executable"]
fn leveled_lists_can_be_long() {
    make_labels();
    for (count, original) in [(255, 255), (256, 0), (300, 44)] {
        let entry = |form: u32| [&[1, 0, 0, 0], &form.to_le_bytes()[..], &[1, 0, 0, 0]].concat();
        let data: Vec<_> = (0..count).flat_map(|place| field(Tag(*b"LVLO"), &entry(0x100 + place))).collect();
        let theirs = game().load_form(LeveledSpell::TAG, 131, &data);
        let ours = read::<LeveledSpell>(131, &data, None).data.list.entries;
        // The game counts them in a byte, and begins anew when that is full.
        // SAFETY: the place and type are those of the original's class.
        assert_eq!((ours.len(), unsafe { theirs.get::<u8>(0x91) }), (count as usize, original));
        assert!(ours.iter().zip(0x100..).all(|(entry, form)| raw(entry.form) as u32 & 0xff_ffff == form));
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn leveled_lists_mean_the_same() {
    make_labels();
    let texts: [&[u8; 4]; 4] = [b"ONAM", b"MODL", b"MODT", b"LLCT"];
    compare(&texts, &[b"STCP"], false, same_leveled_item);
    compare(&texts, &[b"MODC", b"MODS", b"STCP"], false, same_leveled_character);
    let mut random = Random::new(1);
    let old = game().load_form(LeveledSpell::TAG, 131, &[]);
    let mut ours = read::<LeveledSpell>(131, &[], None);
    same_leveled_spell(&ours, &old);
    for round in 0..2000 {
        let version = [68, 69, 93, 94, 131][round % 5];
        let data = any_leveled(&mut random);
        let theirs = game().load_form(LeveledSpell::TAG, version, &data);
        same_leveled_spell(&read(version, &data, None), &theirs);
        ours = read(version, &data, Some(&ours));
        game().load_form_again(&old, LeveledSpell::TAG, version, &data);
        same_leveled_spell(&ours, &old);
        // Names, some of them empty, which do not count.
        let names = (0..random.below(4)).map(|_| if random.below(2) == 0 { &b"\0"[..] } else { b"Loot\0" });
        let data = [data, names.flat_map(|name| field(Tag(*b"ONAM"), name)).collect()].concat();
        let theirs = game().load_form(LeveledItem::TAG, version, &data);
        same_leveled_item(&read(version, &data, None), &theirs);
    }
}
