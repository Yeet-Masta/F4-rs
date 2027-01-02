use f4_forms::load_order::Plugin;

use super::*;
use crate::testing::{header, order, record};

const CELL: u32 = 0x800;
const PARTIAL: u32 = 0x4000;
const ROOM: u8 = 1;
const OUTSIDE: u8 = 0;

fn dated(mut record: Vec<u8>, date: u16) -> Vec<u8> {
    record[16..18].copy_from_slice(&date.to_le_bytes());
    record
}

fn placed(tag: &str, id: u32, date: u16) -> Vec<u8> {
    dated(record(tag, id, 0, &[]), date)
}

fn group(label: u32, kind: u32, contents: &[Vec<u8>]) -> Vec<u8> {
    let contents = contents.concat();
    let head = [contents.len() as u32 + 24, label, kind, 0, 0].map(u32::to_le_bytes);
    [b"GRUP", head.as_flattened(), &contents].concat()
}

/// What a cell says about its joined meshes: the day, and the things in them, if it has lists.
#[derive(Clone, Copy)]
struct Meshes<'a> {
    date: Option<u16>,
    things: Option<&'a [u32]>,
}

const NOTHING: Meshes<'_> = Meshes { date: None, things: None };

fn made(date: u16, things: &[u32]) -> Meshes<'_> {
    Meshes { date: Some(date), things: Some(things) }
}

/// A plugin that has the cell with these things, and another cell before it.
fn plugin_with(kind: u8, flags: u32, meshes: Meshes<'_>, contents: &[Vec<u8>]) -> Vec<u8> {
    const TEMPORARY: u32 = 9;
    const CONTENTS: u32 = 6;
    let date = meshes.date.map(u16::to_le_bytes);
    let lists = meshes.things.map(|things| {
        let pairs = things.iter().flat_map(|&thing| [thing, 0xA]);
        let numbers = [1, things.len() as u32 * 2, 0xA].into_iter().chain(pairs);
        numbers.flat_map(u32::to_le_bytes).collect::<Vec<_>>()
    });
    let mut fields: Vec<(&str, &[u8])> = vec![("DATA", std::slice::from_ref(&kind))];
    fields.extend(date.as_ref().map(|date| ("PCMB", &date[..])));
    fields.extend(lists.as_ref().map(|lists| ("XCRI", &lists[..])));
    let other = [
        record("CELL", 0x700, 0, &[("DATA", &[kind])]),
        group(0x700, CONTENTS, &[group(0x700, TEMPORARY, &[placed("REFR", 0x810, 0)])]),
    ];
    let cell = [record("CELL", CELL, flags, &fields), group(CELL, CONTENTS, &[group(CELL, TEMPORARY, contents)])];
    let cells = group(0, 2, &[group(0, 3, &[other, cell].concat())]);
    [header(), group(u32::from_le_bytes(*b"CELL"), 0, &[cells])].concat()
}

fn plugin(kind: u8, meshes: Meshes<'_>, contents: &[Vec<u8>]) -> Vec<u8> {
    plugin_with(kind, 0, meshes, contents)
}

/// Two plugins, the second of which is no master if that is not wanted.
fn standing(is_master: bool, plugins: [&[u8]; 2]) -> Standing {
    let mut order: Vec<Plugin> = order().plugins().to_vec();
    if !is_master {
        order[1].name = "second.esp".into();
    }
    Standing::of(order.iter().zip(plugins), FormId(CELL)).unwrap()
}

fn usable(changed: &[u32]) -> Standing {
    Standing::Usable { changed: changed.iter().map(|&id| FormId(id)).collect() }
}

#[test]
fn what_is_newer_than_the_meshes_makes_them_useless() {
    let first = |date| plugin(ROOM, made(100, &[0x810]), &[placed("REFR", 0x810, date), placed("REFR", 0x811, 101)]);
    let only = |plugin: &[u8]| Standing::of(order().plugins().iter().zip([plugin]), FormId(CELL)).unwrap();
    assert_eq!(only(&first(100)), usable(&[]));
    assert_eq!(only(&first(101)), Standing::OutOfDate);
    // Without a day, nobody knows.
    assert_eq!(only(&first(0)), Standing::OutOfDate);
    // Land counts always, and where people can walk never.
    let with = |thing| only(&plugin(OUTSIDE, made(100, &[0x810]), &[thing]));
    assert_eq!(with(placed("LAND", 0x900, 101)), Standing::OutOfDate);
    assert_eq!(with(placed("LAND", 0x900, 100)), usable(&[]));
    assert_eq!(with(placed("NAVM", 0x810, 101)), usable(&[]));
}

#[test]
fn later_plugins_change_things_or_make_meshes_anew() {
    let first = plugin(ROOM, made(100, &[0x810, 0x811]), &[placed("REFR", 0x810, 90), placed("REFR", 0x811, 90)]);
    let copy = made(100, &[0x810, 0x811]);
    let after = |second: Vec<u8>| standing(false, [&first, &second]);
    assert_eq!(after(plugin(ROOM, copy, &[placed("REFR", 0x810, 120)])), Standing::OutOfDate);
    // It is new, or not in the meshes, or the day says that it is older.
    assert_eq!(after(plugin(ROOM, copy, &[placed("REFR", 0x0100_0810, 120)])), usable(&[0x0100_0810]));
    assert_eq!(after(plugin(ROOM, copy, &[placed("ACHR", 0x812, 120)])), usable(&[0x812]));
    assert_eq!(after(plugin(ROOM, copy, &[placed("REFR", 0x810, 95)])), usable(&[0x810]));
    // Meshes that were made with the change have it.
    let anew = plugin(ROOM, made(130, &[0x810, 0x811]), &[placed("REFR", 0x810, 120)]);
    assert_eq!(after(anew), usable(&[]));
    let others = plugin(ROOM, made(100, &[0x811]), &[placed("REFR", 0x810, 120)]);
    assert_eq!(after(others), usable(&[]));
}

#[test]
fn a_plugin_that_says_no_day_throws_meshes_away_unless_it_is_a_master() {
    let first = plugin(ROOM, made(100, &[0x810]), &[]);
    let second = plugin(ROOM, NOTHING, &[placed("REFR", 0x810, 120)]);
    assert_eq!(standing(false, [&first, &second]), Standing::OutOfDate);
    // Without a day, the original does not compare any. We notice the change.
    assert_eq!(standing(true, [&first, &second]), usable(&[0x810]));
    // A record that is only there for its contents changes nothing about the cell.
    let part = plugin_with(OUTSIDE, PARTIAL, NOTHING, &[placed("REFR", 0x812, 120)]);
    assert_eq!(standing(false, [&first, &part]), usable(&[0x812]));
}

#[test]
fn rooms_are_compared_with_the_last_day() {
    // The second plugin is made with an older copy of the lists than the first one, and does not change anything itself.
    let first = |kind| plugin(kind, made(200, &[0x810]), &[placed("REFR", 0x810, 150)]);
    let second = |kind| plugin(kind, made(100, &[0x810]), &[]);
    assert_eq!(standing(false, [&first(ROOM), &second(ROOM)]), Standing::OutOfDate);
    assert_eq!(standing(false, [&first(OUTSIDE), &second(OUTSIDE)]), usable(&[]));
}

#[test]
fn meshes_that_were_thrown_away_come_back_only_when_made_anew() {
    let first = plugin(OUTSIDE, made(100, &[0x810]), &[placed("REFR", 0x810, 120)]);
    let day_only = Meshes { date: Some(130), things: None };
    assert_eq!(standing(true, [&first, &plugin(OUTSIDE, day_only, &[])]), Standing::OutOfDate);
    assert_eq!(standing(true, [&first, &plugin(OUTSIDE, made(130, &[0x810]), &[])]), usable(&[]));
}

#[test]
fn only_numbers_of_the_plugin_of_the_cell_count() {
    // The cell is from the first plugin, and the thing in its mesh from the second one.
    let first = plugin(OUTSIDE, NOTHING, &[]);
    let second = plugin(OUTSIDE, made(100, &[0x0100_0810]), &[placed("REFR", 0x0100_0810, 120)]);
    assert_eq!(standing(true, [&first, &second]), usable(&[]));
}
