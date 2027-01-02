//! Conditions, which many types of records have.

use std::{
    collections::{BTreeMap, HashSet},
    ffi::c_void,
};

use f4_formats::plugin::{Fields, Tag};
use f4_forms::{
    FormType,
    color::ColorForm,
    condition::{Comparison, Condition, Conditions, ParametersAre, Subject, Value},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{Special, each_record, field, linked, raw, read};

pub const SPECIAL: Special = Special::NONE;

/// Compares a condition with a `TESConditionItem`.
fn same_condition(ours: &Condition, theirs: &GameForm) {
    // SAFETY: the places and types are those of the original.
    unsafe {
        let [value, _, reference, subject_data, function, _]: [u32; 6] = theirs.get(0x8);
        let [flags, subject]: [u8; 2] = theirs.get(0x30);
        assert_eq!(ours.function, function as u16, "{ours:?}");
        if linked::is_linked() {
            // The game keeps no reference that does not exist, and there are none here. The label is a form now, or still a
            // number if there is none.
            let label = |label| Some(linked::target(label)).filter(|&id| id != 0).unwrap_or(label.id.0);
            let data = ours.link_keyword.map_or(ours.subject_data, label);
            assert_eq!((reference, data), (0, subject_data));
        } else {
            assert_eq!((raw(ours.reference), ours.subject_data), (reference.into(), subject_data));
        }
        match ours.value {
            Value::Number(number) => assert_eq!((number.to_bits(), 0), (value, flags & 4)),
            Value::Global(link) => assert_eq!((raw(link), 4), (value.into(), flags & 4)),
        }
        assert_eq!((ours.or_next, ours.has_flag_16), (flags & 1 != 0, flags & 16 != 0));
        assert_eq!(ours.parameters_are == ParametersAre::Aliases, flags & 2 != 0);
        assert_eq!(ours.parameters_are == ParametersAre::PackageData, flags & 10 == 8);
        assert_eq!(ours.link_keyword.is_some(), subject == 4 && !matches!(subject_data, 0 | u32::MAX));
        assert_eq!(ours.subject == Subject::Unknown(subject), subject > 10);
        // The original turns old numbers of actor values into forms for some functions.
        let first = usize::from(ours.has_old_actor_values);
        for (index, ours) in ours.parameters.iter().enumerate().skip(first) {
            let theirs = theirs.get::<u64>(0x20 + 8 * index);
            match &ours.text {
                Some(ours) => assert!(ours.eq_ignore_ascii_case(&game().text(theirs as usize)), "{ours}"),
                // What is no form is something else that the game has found for the number, such as a part of a quest.
                None if linked::is_linked() && theirs != 0 => {
                    let is_there = theirs > u32::MAX.into();
                    let numbers = [ours.number, ours.form.0].map(u64::from);
                    assert!(is_there || numbers.contains(&theirs), "{ours:?} {theirs:x}");
                }
                // For functions that want text, a number means nothing.
                None => assert!(theirs == u64::from(ours.number) || theirs == 0, "{ours:?} {theirs:x}"),
            }
        }
    }
}

/// The conditions of a `TESCondition` at this offset.
pub fn conditions(form: &GameForm, offset: usize) -> Vec<GameForm> {
    // SAFETY: the callers know that there is one, which is a list with the next item first.
    let next = |address| unsafe { GameForm { address }.get::<usize>(0) };
    let next = |address| Some(next(address)).filter(|&item| item != 0);
    std::iter::successors(next(form.address + offset), |&item| next(item)).map(|address| GameForm { address }).collect()
}

pub fn same_conditions(ours: &Conditions, theirs: &[GameForm]) {
    assert_eq!(ours.0.len(), theirs.len());
    ours.0.iter().zip(theirs).for_each(|(ours, theirs)| same_condition(ours, theirs));
}

/// All conditions of the owner's plugins, each once, with the version of the record.
fn all_conditions() -> HashSet<(u16, Vec<u8>)> {
    let mut found = HashSet::new();
    // Nothing in cells and worlds has conditions, and these have most of the records.
    let wanted = |tag: Tag| ![*b"CELL", *b"WRLD"].contains(&tag.0);
    each_record(wanted, |record| {
        let data = record.data().unwrap();
        let mut last: Option<Vec<u8>> = None;
        for part in Fields::new(&data) {
            let part = part.unwrap();
            match &part.tag.0 {
                b"CTDA" => {
                    found.extend(last.replace(field(part.tag, part.data)).map(|last| (record.version, last)));
                }
                b"CIS1" | b"CIS2" => last.as_mut().unwrap().extend(field(part.tag, part.data)),
                _ => {}
            }
        }
        found.extend(last.map(|last| (record.version, last)));
    });
    found
}

#[test]
#[ignore = "needs the game's executable and files"]
fn conditions_mean_the_same() {
    let found = all_conditions();
    println!("{} conditions", found.len());
    let mut by_version: BTreeMap<u16, Vec<Vec<u8>>> = BTreeMap::new();
    found.into_iter().for_each(|(version, data)| by_version.entry(version).or_default().push(data));
    let mut texts = 0;
    for (version, conditions_of_version) in by_version {
        // Many in one record take less time.
        for data in conditions_of_version.chunks(100) {
            let record = data.concat();
            let theirs = conditions(&game().load_form(ColorForm::TAG, version, &record), 0x38);
            let ours = read::<ColorForm>(version, &record, None).data.conditions;
            assert_eq!(ours.0.len(), data.len());
            same_conditions(&ours, &theirs);
            texts +=
                ours.0.iter().flat_map(|ours| &ours.parameters).filter(|parameter| parameter.text.is_some()).count();
        }
    }
    println!("{texts} texts");
    assert_ne!(texts, 0);
}

#[test]
#[ignore = "needs the game's executable"]
fn conditions_are_joined_the_same_way() {
    const HOLD: usize = 0x1_4072_b6b0;
    const IS_TRUE: usize = 0x1_4072_c530;
    const COMPARE: usize = 0x1_4072_b050;

    /// Says that a condition is true if its function has an odd number.
    extern "win64" fn is_true(condition: *const c_void, _: *const c_void) -> bool {
        let condition = GameForm { address: condition.addr() };
        // SAFETY: the original passes a condition, which has the number of its function here.
        unsafe { condition.get::<u16>(0x18) % 2 == 1 }
    }

    let mut game = game();
    // SAFETY: the signature is that of the original.
    unsafe { game.replace(IS_TRUE, is_true as *const c_void) };
    for count in 0..=5 {
        for bits in 0..1_u32 << (2 * count) {
            let mut data = Vec::new();
            for index in 0..count {
                let mut condition = [0; 32];
                condition[0] = (bits >> (2 * index) & 1) as u8;
                condition[8] = (bits >> (2 * index + 1) & 1) as u8;
                data.extend(field(Tag(*b"CTDA"), &condition));
            }
            let ours = read::<ColorForm>(131, &data, None).data.conditions;
            let theirs = game.load_form(ColorForm::TAG, 131, &data);
            // SAFETY: the signature is that of the original. It reads what is asked about, which is all zeros.
            let theirs = unsafe {
                game.function::<unsafe extern "win64" fn(usize, *mut u64, *const u64) -> bool>(HOLD)(
                    theirs.address + 0x38,
                    [0; 32].as_mut_ptr(),
                    [0; 2].as_ptr(),
                )
            };
            assert_eq!(ours.hold(|condition| condition.function % 2 == 1), theirs, "{ours:?}");
        }
    }

    let numbers = [-1.0, -0.0, 0.0, 1.0, 2.5, f32::INFINITY, f32::NAN];
    for kind in 0..8_u8 {
        for (left, right) in numbers.iter().flat_map(|&left| numbers.map(|right| (left, right))) {
            let mut condition = [0; 32];
            condition[0] = kind << 5;
            let ours = read::<ColorForm>(131, &field(Tag(*b"CTDA"), &condition), None).data.conditions;
            let ours = ours.0[0].comparison;
            // SAFETY: the signature is that of the original.
            let theirs = unsafe {
                game.function::<unsafe extern "win64" fn(i32, f32, f32) -> bool>(COMPARE)(kind.into(), left, right)
            };
            assert_eq!(ours.holds(left, right), theirs, "{left} {ours:?} {right}");
            assert_eq!(ours == Comparison::Always, kind > 5);
        }
    }
}
