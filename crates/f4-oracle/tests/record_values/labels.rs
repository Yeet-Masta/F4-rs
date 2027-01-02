//! Keywords, and stand-ins for them and other forms that the game looks for while it reads a record.

use std::{
    cell::{self, RefCell},
    collections::BTreeMap,
    ffi::c_void,
    ptr,
};

use f4_formats::plugin::Tag;
use f4_forms::{
    Form, Link,
    keyword::{Keyword, Keywords},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare_one, found, in_map,
    linked::{self, number_of},
    number_at, number_field, raw,
    weather::WEATHERS,
};

pub const SPECIAL: Special = Special::NONE;

thread_local! {
    /// The address of the functions of labels.
    pub static FUNCTIONS: cell::Cell<usize> = const { cell::Cell::new(0) };
    /// Whether the game also takes labels for keywords.
    pub static ARE_LABELS_KEYWORDS: cell::Cell<bool> = const { cell::Cell::new(false) };
    /// The kinds and numbers of labels in the order in which the game asked for their places among those of a kind.
    pub static PLACES: RefCell<Vec<(i32, u32)>> = const { RefCell::new(Vec::new()) };
    /// The addresses of what the game finds for [`WEATHERS`] and the numbers behind them.
    pub static WEATHER_AND_GLOBAL: cell::Cell<Option<[usize; 2]>> = const { cell::Cell::new(None) };
    /// Stand-ins for labels, by their numbers. The game finds no forms in threads without them.
    pub static LABELS: RefCell<Option<BTreeMap<u32, Box<[u8; 0x1b0]>>>> = const { RefCell::new(None) };
    /// The numbers for which the game gets copies of other forms instead of labels.
    pub static OTHERS: RefCell<BTreeMap<u32, GameForm>> = const { RefCell::new(BTreeMap::new()) };
}

/// Lets the game find a label for each number in this thread, because it looks for them when it reads a record.
pub fn make_labels() {
    /// Stands in for `TESForm::GetFormByNumericID`.
    extern "win64" fn form_of_number(number: u32) -> *const u8 {
        // Other tests have none, and labels for these numbers.
        if let (Some(found), place @ (0 | 0x100)) =
            (WEATHER_AND_GLOBAL.get(), (number & 0xff_ff00).wrapping_sub(WEATHERS))
        {
            return found[place as usize / 0x100] as *const u8;
        }
        LABELS.with_borrow_mut(|labels| {
            let Some(labels) = labels.as_mut().filter(|_| number != 0) else { return ptr::null() };
            let label = labels.entry(number).or_insert_with(|| {
                let mut label = Box::new([0; 0x1b0]);
                if let Some(address) = OTHERS.with_borrow(|others| others.get(&number).map(|other| other.address)) {
                    // SAFETY: the forms there have at least this size.
                    *label = unsafe { GameForm { address }.get(0) };
                } else {
                    label[..8].copy_from_slice(&FUNCTIONS.get().to_le_bytes());
                    label[0x1a] = 4;
                }
                label[0x14..0x18].copy_from_slice(&number.to_le_bytes());
                label
            });
            label.as_ptr()
        })
    }
    /// Stands in for `BGSKeyword::GetIndexForTypedKeyword`.
    extern "win64" fn place_of_label(label: *const u8, kind: i32) -> u16 {
        if label.is_null() {
            return u16::MAX;
        }
        // SAFETY: the game passes labels, and all forms have their number there.
        let id = unsafe { label.add(0x14).cast::<u32>().read_unaligned() };
        PLACES.with_borrow_mut(|places| {
            let place = places.iter().position(|place| *place == (kind, id)).unwrap_or_else(|| {
                places.push((kind, id));
                places.len() - 1
            });
            place.try_into().unwrap()
        })
    }
    let label = game().load_form(Tag(*b"KYWD"), 131, &[]);
    // SAFETY: all forms begin with the address of their functions, by which the game tells their type.
    FUNCTIONS.set(unsafe { label.get(0) });
    LABELS.set(Some(BTreeMap::new()));
    // SAFETY: the signature is that of the original, which finds nothing without the list of all forms.
    unsafe { game().replace(0x1_4015_2c90, form_of_number as *const c_void) };
    // SAFETY: the same. There are no lists of labels either.
    unsafe { game().replace(0x1_4056_8ff0, place_of_label as *const c_void) };
}

/// Compares a label with the place that the game keeps for it.
pub fn same_place(ours: Option<Link<Keyword>>, kind: i32, place: u16) {
    let id = if linked::is_linked() {
        linked::label_at(kind, place)
    } else {
        PLACES.with_borrow(|places| places.get(usize::from(place)).copied())
    };
    assert_eq!(ours.map(|link| (kind, found(link))).filter(|(_, id)| *id != 0), id);
}

/// Compares labels with a `BGSTypedKeywordValueArray` for labels of a kind.
pub fn same_places(ours: &[Option<Link<Keyword>>], kind: i32, theirs: &GameForm, offset: usize) {
    // SAFETY: the places and types are those of the original.
    unsafe {
        assert_eq!(ours.len(), theirs.get::<u32>(offset + 8) as usize);
        let places = GameForm { address: theirs.get(offset) };
        ours.iter().enumerate().for_each(|(at, &label)| same_place(label, kind, places.get(at * 2)));
    }
}

/// The kind of labels of the places for parts.
pub const ATTACH_POINT: i32 = 2;

/// Compares labels with the `BGSKeywordForm` at this offset.
pub fn same_keywords(ours: &Keywords, theirs: &GameForm, offset: usize) {
    // SAFETY: the places and types are those of the original.
    let theirs: Vec<u32> = unsafe {
        let count = theirs.get::<u32>(offset + 0x18) as usize;
        let keywords = GameForm { address: theirs.get(offset + 0x10) };
        (0..count).map(|place| number_at(keywords.get(place * 8))).collect()
    };
    // The game reads these as numbers of the first plugin.
    assert_eq!(ours.0.iter().map(|&link| found(link)).collect::<Vec<_>>(), theirs);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn keywords_mean_the_same() {
    /// Where the game has the rules of keywords by which people are drawn to objects.
    const ATTRACTIONS: usize = 0x1_4371_3b68;

    let same = |ours: &Form<Keyword>, theirs: &GameForm| {
        // SAFETY: a map from forms to forms.
        let rule = unsafe { in_map(ATTRACTIONS, theirs.address).map_or(0, |entry| entry.get::<u64>(8)) };
        assert_eq!(raw(ours.data.attraction), number_of(rule));
    };
    linked::compare(same);
    for rule in 0..20 {
        compare_one(131, &number_field(b"DATA", &[rule]), same);
    }
}
