//! What a plugin says that is made here.

use f4_formats::plugin::{Header, Tag};
use f4_forms::{
    FormId, Forms,
    load_order::{Plugin, Slot},
};

/// Kinds of things: what they are, their number, the flags of their record, and their title.
pub const KINDS: [(&[u8; 4], u32, u32, &str); 9] = [
    (b"MISC", 0x800, 0, "Cup"),
    (b"DOOR", 0x801, 0, "Way out"),
    (b"STAT", 0x802, IS_MARKER, ""),
    (b"TXST", 0x803, 0, ""),
    (b"STAT", 0x61, IS_MARKER, ""),
    (b"STAT", 0x62, IS_MARKER, ""),
    (b"NPC_", 0x804, 0, ""),
    (b"NPC_", 0x805, 0, ""),
    (b"NPC_", 7, 0, ""),
];
const IS_MARKER: u32 = 1 << 23;

/// What places on the map are one of.
pub const MAP_MARKER: u32 = 0x10;

/// How tall people are at least and at most, and whether they are women.
pub const PEOPLE: [(u32, [f32; 2], bool); 3] =
    [(0x804, [0.9, 1.2], false), (0x805, [1.05, 1.05], true), (7, [0.95, 1.1], true)];
pub const RACE: u32 = 0x810;
/// How much taller men and women of the race are.
pub const HEIGHTS: [f32; 2] = [1.1, 0.95];

pub const WORLD: u32 = 0x900;
pub const SQUARE: u32 = 0xb00;
/// Where the square is in its world.
pub const AT: [i16; 2] = [1, -2];
pub const ROOMS: [u32; 3] = [0xa00, 0xa01, 0xa02];
pub const OWNER: u32 = 0x820;
/// An area with enemies that belongs to somebody, one that belongs to nobody, and what stands for none.
pub const ZONES: [u32; 3] = [0x830, 0x831, 0x1e];
/// Cells with a name for the console.
const NAMES: [(u32, &str); 2] = [(ROOMS[0], "MadeUpRoom"), (SQUARE, "MadeUpSquare")];
/// Whether a cell says itself whose it is, and the area with enemies that it is in.
pub const CELLS: [(u32, bool, Option<u32>); 4] = [
    (ROOMS[0], true, None),
    (ROOMS[1], false, Some(ZONES[0])),
    (ROOMS[2], false, Some(ZONES[2])),
    (SQUARE, false, Some(ZONES[1])),
];
pub const MESSAGE: u32 = 0x840;
pub const MESSAGE_TITLE: &str = "Home";
pub const LIST: u32 = 0x850;
pub const WEATHER: u32 = 0x860;
pub const LOCATIONS: [u32; 2] = [0x870, 0x871];
pub const KEYWORD: u32 = 0x880;

fn field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [tag, &(data.len() as u16).to_le_bytes()[..], data].concat()
}

fn link(tag: &[u8; 4], form: u32) -> Vec<u8> {
    field(tag, &form.to_le_bytes())
}

pub fn title(title: &str) -> Vec<u8> {
    field(b"FULL", &[title.as_bytes(), &[0]].concat())
}

fn record(tag: &[u8; 4], id: u32, flags: u32, fields: &[Vec<u8>]) -> Vec<u8> {
    let data = fields.concat();
    let numbers = [data.len() as u32, flags, id, 0, 131].map(u32::to_le_bytes);
    [tag, numbers.as_flattened(), &data].concat()
}

fn group(label: [u8; 4], kind: u32, contents: &[Vec<u8>]) -> Vec<u8> {
    let contents = contents.concat();
    let size = (contents.len() as u32 + 24).to_le_bytes();
    [&b"GRUP"[..], &size, &label, &kind.to_le_bytes(), &[0; 8], &contents].concat()
}

fn cell(id: u32, data: u8, mut fields: Vec<Vec<u8>>) -> Vec<u8> {
    let &(_, has_owner, zone) = CELLS.iter().find(|cell| cell.0 == id).unwrap();
    fields.insert(0, field(b"DATA", &[data, 0]));
    if let Some((_, name)) = NAMES.iter().find(|name| name.0 == id) {
        fields.insert(0, field(b"EDID", &[name.as_bytes(), &[0]].concat()));
    }
    if has_owner {
        fields.push(field(b"XOWN", &[OWNER.to_le_bytes(), [0; 4], [0; 4]].concat()));
    }
    fields.extend(zone.map(|zone| link(b"XEZN", zone)));
    record(b"CELL", id, 0, &fields)
}

/// Our forms.
pub fn read() -> Forms {
    let kinds = KINDS.map(|(tag, id, flags, name)| {
        let mut fields = if name.is_empty() { Vec::new() } else { vec![title(name)] };
        if let Some((_, [least, most], is_female)) = PEOPLE.into_iter().find(|person| person.0 == id) {
            fields.push(field(b"ACBS", &[&u32::from(is_female).to_le_bytes()[..], &[0; 16]].concat()));
            fields.push(link(b"RNAM", RACE));
            fields.push(field(b"NAM6", &least.to_le_bytes()));
            fields.push(field(b"NAM4", &most.to_le_bytes()));
        }
        group(*tag, 0, &[record(tag, id, flags, &fields)])
    });
    let zones = ZONES.map(|id| {
        let owner = if id == ZONES[1] { 0 } else { OWNER };
        record(b"ECZN", id, 0, &[field(b"DATA", &[&owner.to_le_bytes()[..], &[0; 8]].concat())])
    });
    let at = AT.map(|at| i32::from(at).to_le_bytes());
    let square = cell(SQUARE, 0, vec![field(b"XCLC", &[&at.concat()[..], &[0; 4]].concat())]);
    let blocks = group([0; 4], 4, &[group([0; 4], 5, &[square])]);
    let rooms = ROOMS.map(|id| cell(id, 1, Vec::new()));
    let other = |tag: &[u8; 4], id, fields: &[Vec<u8>]| group(*tag, 0, &[record(tag, id, 0, fields)]);
    let data = [
        record(b"TES4", 0, 0, &[]),
        kinds.concat(),
        other(b"STAT", MAP_MARKER, &[]),
        other(b"RACE", RACE, &[field(b"DATA", HEIGHTS.map(f32::to_le_bytes).as_flattened())]),
        other(b"FACT", OWNER, &[]),
        group(*b"ECZN", 0, &zones),
        other(b"MESG", MESSAGE, &[title(MESSAGE_TITLE)]),
        other(b"FLST", LIST, &[]),
        other(b"WTHR", WEATHER, &[]),
        LOCATIONS.map(|id| other(b"LCTN", id, &[])).concat(),
        other(b"KYWD", KEYWORD, &[]),
        group(*b"CELL", 0, &[group([0; 4], 2, &[group([0; 4], 3, &rooms)])]),
        group(
            *b"WRLD",
            0,
            &[record(b"WRLD", WORLD, 0, &[field(b"DATA", &[0])]), group(WORLD.to_le_bytes(), 1, &[blocks])],
        ),
    ]
    .concat();
    let plugin = Plugin {
        name: "made up.esm".to_owned(),
        header: Header::default(),
        slot: Slot::Normal(0),
        masters: Vec::new(),
    };
    let mut forms = Forms::default();
    forms.load(&plugin, &data, None).unwrap();
    for (tag, id) in KINDS.map(|kind| (*kind.0, kind.1)).into_iter().chain([(*b"CELL", SQUARE), (*b"RACE", RACE)]) {
        assert_eq!(forms.type_of(FormId(id)), Some(Tag(tag)), "{id:x}");
    }
    forms
}
