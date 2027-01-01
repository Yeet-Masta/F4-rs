//! Perks.

use std::ffi::{CStr, c_char};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Form, FormType,
    perk::{Operand, Perk, PerkChange, PerkEffect},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare,
    conditions::{conditions, same_conditions},
    field,
    labels::make_labels,
    magic::choice,
    raw, read, shown, text,
};

pub const SPECIAL: Special = Special { size_in_version, ..Special::NONE };

fn size_in_version(record: Tag, field: Tag, version: u16, _: usize) -> Option<usize> {
    match (&record.0, &field.0) {
        (b"PERK", b"EPF3") => Some(if (35..127).contains(&version) { 4 } else { 2 }),
        _ => None,
    }
}

/// Compares what a perk does where the game asks perks.
fn same_perk_change(ours: &PerkChange, theirs: &GameForm) {
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let [place, operation, count] = theirs.get::<[u8; 3]>(0x10);
        let our_operation = ours.operation.map(|operation| operation as u32);
        assert_eq!((ours.place, our_operation), (place, choice(operation.into(), 16)));
        assert_eq!(ours.conditions.len(), usize::from(count));
        let lists = GameForm { address: theirs.get(0x20) };
        for (index, ours) in ours.conditions.iter().enumerate() {
            same_conditions(ours, &conditions(&lists, index * 8));
        }
        let operand = GameForm { address: theirs.get(0x18) };
        let Some(ours_is) = &ours.operand else { return assert_eq!(operand.address, 0) };
        assert_eq!(ours.id, operand.get::<u16>(0x10));
        // Each kind has a function of its own that reads it.
        let functions = GameForm { address: operand.get(0) }.get::<[u64; 8]>(0);
        let reads = match ours_is {
            Operand::Number(number) => {
                assert_eq!(number.to_bits(), operand.get::<u32>(0x18));
                0x1_4056_2380
            }
            Operand::Range(from, to) => {
                assert_eq!([from, to].map(|number| number.to_bits()), operand.get::<[u32; 2]>(0x18));
                0x1_4056_2490
            }
            Operand::Items(items) => {
                assert_eq!([raw(*items)], operand.get::<[u64; 1]>(0x18));
                0x1_4056_2650
            }
            Operand::Choice { title, spell, flags } => {
                assert_eq!(shown(title), text(&operand, 0x18));
                assert_eq!((raw(*spell), *flags), (operand.get(0x20), operand.get(0x28)));
                0x1_4056_2990
            }
            Operand::Spell(spell) => {
                assert_eq!([raw(*spell)], operand.get::<[u64; 1]>(0x18));
                0x1_4056_2720
            }
            Operand::GraphVariable(name) => {
                let theirs = operand.get::<*const c_char>(0x18);
                let theirs = if theirs.is_null() { c"" } else { CStr::from_ptr(theirs) };
                assert_eq!(name.as_str(), theirs.to_str().unwrap());
                0x1_4056_2800
            }
            Operand::Text(shown_text) => {
                assert_eq!(shown(shown_text), text(&operand, 0x18));
                0x1_4056_28a0
            }
            Operand::ActorValue(value, factor) => {
                assert_eq!((raw(*value), factor.to_bits()), (operand.get(0x18), operand.get(0x20)));
                0x1_4056_2560
            }
        };
        assert!(functions.contains(&reads), "another kind");
    }
}

/// Compares a perk.
fn same_perk(ours: &Form<Perk>, theirs: &GameForm) {
    let data = &ours.data;
    assert_eq!([shown(&data.title), shown(&data.movie)], [text(theirs, 0x28), text(theirs, 0x90)]);
    same_conditions(&data.conditions, &conditions(theirs, 0x60));
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!(data.description.is_some(), theirs.get::<u32>(0x30 + 0xc) != 0);
        let [is_trait, level, ranks, is_playable, is_hidden] = theirs.get::<[u8; 5]>(0x58);
        assert_eq!((data.level, data.ranks), (level, ranks));
        let flags = [data.is_trait, data.is_playable, data.is_hidden];
        assert_eq!(flags, [is_trait, is_playable, is_hidden].map(|flag| flag != 0));
        assert_eq!([raw(data.next), raw(data.sound)], theirs.get::<[u64; 2]>(0x80));
        let entries = theirs.array::<usize>(0x68);
        assert_eq!(data.entries.len(), entries.len());
        for (ours, address) in data.entries.iter().zip(entries) {
            let theirs = GameForm { address };
            let kind = GameForm { address: theirs.get(0) }.get::<usize>(0x20);
            let kind = game().function::<extern "win64" fn(usize) -> u32>(kind)(address);
            assert_eq!([ours.rank, ours.priority], theirs.get::<[u8; 2]>(8));
            match &ours.effect {
                PerkEffect::Quest(quest, stage) => {
                    assert_eq!((kind, raw(*quest), *stage), (0, theirs.get(0x10), theirs.get(0x18)));
                }
                PerkEffect::Ability(ability) => assert_eq!((kind, raw(*ability)), (1, theirs.get(0x10))),
                PerkEffect::Change(change) => {
                    assert_eq!(kind, 2);
                    same_perk_change(change, &theirs);
                }
            }
        }
    }
}

/// A made-up perk as a version of the editor's format has it.
fn any_perk(version: u16, random: &mut Random) -> Vec<u8> {
    let numbers = |random: &mut Random, count: usize| (0..count).map(|_| random.below(256) as u8).collect::<Vec<_>>();
    let condition = |random: &mut Random| {
        let mut value = [0; 32];
        value[4..8].copy_from_slice(&random.number().to_le_bytes());
        field(Tag(*b"CTDA"), &value)
    };
    let mut data = Vec::new();
    if random.below(4) != 0 {
        let size = 3 + random.below(3) as usize;
        data.extend(field(Tag(*b"DATA"), &numbers(random, size)));
    }
    if random.below(2) == 0 {
        data.extend(condition(random));
    }
    let count = random.below(12);
    for index in 0..count {
        let kind = random.below(3) as u8;
        data.extend(field(Tag(*b"PRKE"), &[kind, random.below(3) as u8, random.below(3) as u8]));
        match kind {
            0 => data.extend(field(Tag(*b"DATA"), &numbers(random, 6))),
            1 => data.extend(field(Tag(*b"DATA"), &numbers(random, 4))),
            _ => {
                let lists = random.below(4) as u8;
                data.extend(field(Tag(*b"DATA"), &[random.below(158) as u8, random.below(18) as u8, lists]));
                for _ in 0..if lists > 0 { random.below(4) } else { 0 } {
                    if random.below(3) != 0 {
                        data.extend(field(Tag(*b"PRKC"), &[random.below(lists.into()) as u8]));
                    }
                    data.extend(condition(random));
                }
                let operand = random.below(9) as u8;
                if operand != 0 {
                    data.extend(field(Tag(*b"EPFT"), &[operand]));
                    if random.below(2) == 0 {
                        data.extend(field(Tag(*b"EPFB"), &numbers(random, 2)));
                    }
                    if operand == 4 {
                        data.extend(field(Tag(*b"EPF2"), b"Open\0"));
                        let size = crate::size_in_version(Perk::TAG, Tag(*b"EPF3"), version, 0).unwrap();
                        data.extend(field(Tag(*b"EPF3"), &numbers(random, size)));
                    }
                    let value = match operand {
                        2 | 8 => numbers(random, 8),
                        6 | 7 => b"bIsReady\0".to_vec(),
                        _ => numbers(random, 4),
                    };
                    if random.below(5) != 0 {
                        data.extend(field(Tag(*b"EPFD"), &value));
                    }
                }
            }
        }
        // Without this, the last one also gets what is meant for the perk.
        if index + 1 < count || random.below(4) != 0 {
            data.extend(field(Tag(*b"PRKF"), &[]));
        }
    }
    data.extend(field(Tag(*b"NNAM"), &numbers(random, 4)));
    data
}

#[test]
#[ignore = "needs the game's executable and files"]
fn perks_mean_the_same() {
    make_labels();
    let texts: [&[u8; 4]; 14] = [
        b"FULL", b"DESC", b"DATA", b"PRKE", b"PRKC", b"CTDA", b"CIS1", b"CIS2", b"EPFT", b"EPFD", b"EPF2", b"FNAM",
        b"KSIZ", b"KWDA",
    ];
    compare(&texts, &[], false, same_perk);
    let mut random = Random::new(1);
    let old = game().load_form(Perk::TAG, 131, &[]);
    let mut ours = read::<Perk>(131, &[], None);
    same_perk(&ours, &old);
    for round in 0..4000 {
        let version = [20, 34, 35, 126, 127, 131][round % 6];
        let data = any_perk(version, &mut random);
        let theirs = game().load_form(Perk::TAG, version, &data);
        same_perk(&read(version, &data, None), &theirs);
        ours = read(version, &data, Some(&ours));
        game().load_form_again(&old, Perk::TAG, version, &data);
        same_perk(&ours, &old);
    }
}
