//! What plugins of F4SE may call, although nothing in the game does: people, references, cells and cameras, against the
//! game's own functions.

/// Calls a function of the game.
macro_rules! call {
    ($game:expr, $address:literal, fn($($argument:ty),*) $(-> $result:ty)? $(, $value:expr)* $(,)?) => {
        // SAFETY: the signature of the original, which gets objects that have all that it looks at.
        unsafe { $game.function::<unsafe extern "win64" fn($($argument),*) $(-> $result)?>($address)($($value),*) }
    };
}

mod cells;
mod contents;
mod heads;
mod land;
mod life;
mod people;
mod references;
mod scene;
mod stage;
mod things;

use std::{iter, slice};

use f4_formats::plugin::{Header, Record, Tag};
use f4_forms::{
    Form, FormType, Forms,
    load_order::{Plugin, Slot},
    record::Origin,
};
use f4_oracle::records::GameForm;

fn field(tag: &[u8; 4], value: &[u8]) -> Vec<u8> {
    [tag, &u16::try_from(value.len()).unwrap().to_le_bytes()[..], value].concat()
}

/// The bytes of numbers, as fields have them.
fn numbers(numbers: &[u32]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
}

/// A made-up record with its head.
fn record(tag: Tag, id: u32, fields: &[u8]) -> Vec<u8> {
    [&tag.0[..], &numbers(&[fields.len() as u32, 0, id, 0, 131]), fields].concat()
}

/// Records in a group, whose meaning depends on its kind.
fn group(kind: u32, label: u32, records: &[Vec<u8>]) -> Vec<u8> {
    const HEAD: usize = 24;
    let records = records.concat();
    [&b"GRUP"[..], &numbers(&[(HEAD + records.len()) as u32, label, kind, 0, 0]), &records].concat()
}

/// The forms of a plugin with these records, whose numbers are as they say.
fn load(records: &[Vec<u8>]) -> Forms {
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &[record(Tag(*b"TES4"), 0, &[]), records.concat()].concat(), None).unwrap();
    forms
}

/// Reads the fields of a record and leaves links as they are in it, as the game does at first.
fn read<T: FormType>(fields: &[u8]) -> Form<T> {
    let plugin = Plugin {
        name: String::new(),
        header: Header::default(),
        slot: Slot::Normal(0xff),
        masters: (0..=0xff).map(Slot::Normal).collect(),
    };
    Form::read(&Record::new(T::TAG, 0x800, 131, fields), Origin { plugin: &plugin, texts: None }, None).unwrap().0
}

/// Writes a value into an object of the game at an address.
fn put<T>(address: usize, offset: usize, value: T) {
    // SAFETY: the callers name places of the original's classes that hold one.
    unsafe { ((address + offset) as *mut T).write_unaligned(value) };
}

/// Writes a value into a form of the game.
fn set<T>(object: &GameForm, offset: usize, value: T) {
    put(object.address, offset, value);
}

/// Reads a value of an object of the game.
fn get<T: Copy>(address: usize, offset: usize) -> T {
    // SAFETY: as for `put`.
    unsafe { GameForm { address }.get(offset) }
}

/// The items of a `BSSimpleList`.
fn list(address: usize) -> Vec<usize> {
    let nodes = iter::successors(Some(address), |&node| Some(get::<usize>(node, 8)).filter(|&next| next != 0));
    nodes.map(|node| get(node, 0)).filter(|&item| item != 0).collect()
}

/// The addresses in a list that is given by its start and its length.
fn addresses(start: usize, count: usize) -> Vec<usize> {
    // SAFETY: the callers give a list of the game.
    if count == 0 { Vec::new() } else { unsafe { slice::from_raw_parts(start as *const usize, count) }.to_vec() }
}
