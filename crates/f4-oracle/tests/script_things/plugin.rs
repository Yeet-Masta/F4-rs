//! A plugin that is made here: one thing for each kind of base, in a room or in squares of a world.

use std::sync::{Arc, OnceLock};

use f4_formats::plugin::{Header, Tag};
use f4_forms::{
    FormId, Forms,
    load_order::{Plugin, Slot},
};
use f4_world::cells::CellRecords;

pub const WORLD: FormId = FormId(0x900);
/// The room that all things are in, and the one behind the doors.
pub const ROOMS: [FormId; 2] = [FormId(0xa00), FormId(0xa01)];

/// Kinds of bases with their numbers. The last ones are people.
pub const BASES: [(&[u8; 4], FormId); 11] = [
    (b"MISC", FormId(0x800)),
    (b"DOOR", FormId(0x801)),
    (b"ACTI", FormId(0x802)),
    (b"CONT", FormId(0x803)),
    (b"FURN", FormId(0x804)),
    (b"TERM", FormId(0x805)),
    (b"TACT", FormId(0x806)),
    (b"STAT", FormId(0x807)),
    (b"FLOR", FormId(0x808)),
    (b"NPC_", FormId(0x809)),
    (b"NPC_", FormId(0x80a)),
];

pub const KEYWORDS: [FormId; 3] = [FormId(0x820), FormId(0x821), FormId(0x822)];
/// What things are for in locations. Some bases are for the first one.
pub const ROLES: [FormId; 2] = [FormId(0x830), FormId(0x831)];
pub const LOCATIONS: [FormId; 2] = [FormId(0x840), FormId(0x841)];
pub const MESSAGES: [FormId; 2] = [FormId(0x850), FormId(0x851)];
pub const VOICES: [FormId; 3] = [FormId(0x860), FormId(0x861), FormId(0x862)];
pub const SCENE: FormId = FormId(0x870);
pub const BODY: FormId = FormId(0x880);
pub const LISTS: [FormId; 3] = [FormId(0x890), FormId(0x891), FormId(0x892)];
/// An actor value of the plugin that stands for a choice, although it has none.
pub const CHOICE: FormId = FormId(0x8a0);
/// Conditions of limbs, and the parts of a body that have them: number, value, and whether they can be crippled.
pub const LIMBS: [(u8, FormId, bool); 4] =
    [(5, FormId(880), true), (2, FormId(881), true), (7, FormId(880), false), (9, FormId(880), true)];

/// What the lists have: nothing, keywords among others, and bases among others.
pub fn listed(list: FormId) -> Vec<FormId> {
    match LISTS.iter().position(|&known| known == list) {
        Some(1) => vec![KEYWORDS[0], ROLES[0], BASES[0].1, KEYWORDS[2], KEYWORDS[0]],
        Some(2) => vec![BASES[0].1, KEYWORDS[1], BASES[2].1, BASES[9].1, MESSAGES[0], BASES[2].1],
        _ => Vec::new(),
    }
}

/// The flags of the furniture and of the terminal, which say which places there are.
pub const PLACES: u32 = 0b1011 | 1 << 21 | 1 << 24;

/// Things in the room: their number, and the place of their base.
pub fn things() -> impl Iterator<Item = (FormId, usize)> {
    (0..BASES.len()).map(|base| (FormId(0xc00 + base as u32), base))
}

/// The same outside, two in each of some squares. Every third is always there.
pub fn outside() -> impl Iterator<Item = (FormId, usize, [i32; 2], bool)> {
    (0..98).map(|place| {
        let square = [place / 2 % 7 - 3, place / 2 / 7 - 3];
        (FormId(0xd00 + place as u32), place as usize % BASES.len(), square, place % 3 == 0)
    })
}

fn field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [tag, &(data.len() as u16).to_le_bytes()[..], data].concat()
}

fn link(tag: &[u8; 4], form: FormId) -> Vec<u8> {
    field(tag, &form.0.to_le_bytes())
}

fn record(tag: &[u8; 4], id: FormId, flags: u32, fields: &[Vec<u8>]) -> Vec<u8> {
    let data = fields.concat();
    let numbers = [data.len() as u32, flags, id.0, 0, 131].map(u32::to_le_bytes);
    [tag, numbers.as_flattened(), &data].concat()
}

fn group(label: [u8; 4], kind: u32, contents: &[Vec<u8>]) -> Vec<u8> {
    let contents = contents.concat();
    let size = (contents.len() as u32 + 24).to_le_bytes();
    [&b"GRUP"[..], &size, &label, &kind.to_le_bytes(), &[0; 8], &contents].concat()
}

fn thing(id: FormId, base: usize, [x, y]: [f32; 2]) -> Vec<u8> {
    let (kind, base) = BASES[base];
    let place = [x, y, 0.0, 0.0, 0.0, 0.0].map(f32::to_le_bytes);
    let tag = if kind == b"NPC_" { b"ACHR" } else { b"REFR" };
    record(tag, id, 0, &[link(b"NAME", base), field(b"DATA", place.as_flattened())])
}

/// A cell with what is always there, and with the rest.
fn cell(id: FormId, flags: u32, fields: &[Vec<u8>], always: &[Vec<u8>], others: &[Vec<u8>]) -> Vec<u8> {
    let [cell, always_there, temporary] = [6, 8, 9];
    let label = id.0.to_le_bytes();
    let groups = [group(label, always_there, always), group(label, temporary, others)];
    [record(b"CELL", id, flags, fields), group(label, cell, &groups)].concat()
}

fn square(id: FormId, flags: u32, [x, y]: [i32; 2], always: &[Vec<u8>], others: &[Vec<u8>]) -> Vec<u8> {
    let at = [x, y, 0].map(i32::to_le_bytes);
    cell(id, flags, &[field(b"DATA", &[0, 0]), field(b"XCLC", at.as_flattened())], always, others)
}

/// Which bases are for the first of [`ROLES`]. The records of all say so but that of the second person, and the game does
/// not listen to some.
pub fn has_role(tag: &[u8; 4], id: FormId) -> bool {
    [b"ACTI", b"CONT", b"FURN", b"TERM", b"STAT", b"FLOR"].contains(&tag) || id == BASES[9].1
}

fn base(&(tag, id): &(&[u8; 4], FormId)) -> Vec<u8> {
    let mut fields = Vec::new();
    match tag {
        b"FURN" | b"TERM" => fields.push(field(b"MNAM", &PLACES.to_le_bytes())),
        b"TACT" => fields.push(link(b"VNAM", VOICES[0])),
        _ => {}
    }
    if id != BASES[10].1 {
        fields.push(link(b"FTYP", ROLES[0]));
    }
    group(*tag, 0, &[record(tag, id, 0, &fields)])
}

/// What a part of the body says about itself.
fn limb(&(kind, value, can_be_crippled): &(u8, FormId, bool)) -> [Vec<u8>; 2] {
    let mut data = vec![0; 0x40];
    data.extend([u8::from(can_be_crippled) << 5, kind, 50]);
    data.extend(value.0.to_le_bytes());
    data.extend([0; 48]);
    [field(b"BPNN", b"bone\0"), field(b"BPND", &data)]
}

fn plugin() -> Vec<u8> {
    let all = |tag: &[u8; 4], ids: &[FormId]| {
        group(*tag, 0, &ids.iter().map(|&id| record(tag, id, 0, &[])).collect::<Vec<_>>())
    };
    let lists = LISTS.map(|id| {
        let forms: Vec<_> = listed(id).into_iter().map(|form| link(b"LNAM", form)).collect();
        record(b"FLST", id, 0, &forms)
    });
    let choice = [field(b"AVFL", &4_u32.to_le_bytes()), field(b"NAM1", &8_u32.to_le_bytes())];
    let in_room: Vec<_> = things().map(|(id, base)| thing(id, base, [0.0; 2])).collect();
    let rooms: Vec<_> = ROOMS
        .iter()
        .zip([in_room, Vec::new()])
        .map(|(&id, things)| cell(id, 0, &[field(b"DATA", &[1, 0])], &[], &things))
        .collect();
    let at = |square: [i32; 2], id: FormId| square.map(|place| (place as f32 + id.0 as f32 % 7.0 / 7.0) * 4096.0);
    let place = |(id, base, square, _): (FormId, usize, [i32; 2], bool)| thing(id, base, at(square, id));
    let always: Vec<_> = outside().filter(|thing| thing.3).map(place).collect();
    let squares: Vec<_> = (0..49)
        .map(|number| {
            let here = [number % 7 - 3, number / 7 - 3];
            let others: Vec<_> = outside().filter(|thing| !thing.3 && thing.2 == here).map(place).collect();
            square(FormId(0xb00 + number as u32), 0, here, &[], &others)
        })
        .collect();
    let persistent = square(FormId(0xaff), 0x400, [0, 0], &always, &[]);
    let blocks = group([0; 4], 4, &[group([0; 4], 5, &squares)]);
    let world = record(b"WRLD", WORLD, 0, &[field(b"DATA", &[0])]);
    [
        record(b"TES4", FormId(0), 0, &[]),
        all(b"KYWD", &KEYWORDS),
        all(b"LCRT", &ROLES),
        group(*b"AVIF", 0, &[record(b"AVIF", CHOICE, 0, &choice)]),
        BASES[..9].iter().flat_map(base).collect(),
        group(*b"NPC_", 0, &BASES[9..].iter().map(|form| base(form)[24..].to_vec()).collect::<Vec<_>>()),
        all(b"LCTN", &LOCATIONS),
        all(b"MESG", &MESSAGES),
        all(b"VTYP", &VOICES),
        group(*b"FLST", 0, &lists),
        group(*b"BPTD", 0, &[record(b"BPTD", BODY, 0, LIMBS.map(|part| limb(&part).concat()).as_slice())]),
        group(*b"CELL", 0, &[group([0; 4], 2, &[group([0; 4], 3, &rooms)])]),
        group(*b"WRLD", 0, &[world, group(WORLD.0.to_le_bytes(), 1, &[persistent, blocks])]),
    ]
    .concat()
}

fn made_up() -> Plugin {
    Plugin { name: "made up.esm".to_owned(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() }
}

/// An empty form of each kind that plugins can have, with their kinds and numbers.
pub fn one_of_each() -> (Forms, Vec<(Tag, FormId)>) {
    let letters = || (b'A'..=b'Z').chain([b'_']);
    let pairs = || letters().flat_map(|one| letters().map(move |other| [one, other]));
    let tags = pairs().flat_map(|[a, b]| pairs().map(move |[c, d]| Tag([a, b, c, d])));
    let kinds: Vec<_> = tags.filter(|&tag| Forms::has_type(tag)).zip((0x1000..).map(FormId)).collect();
    let groups = kinds.iter().map(|(tag, id)| group(tag.0, 0, &[record(&tag.0, *id, 0, &[])]));
    let data = [record(b"TES4", FormId(0), 0, &[])].into_iter().chain(groups).collect::<Vec<_>>().concat();
    let mut forms = Forms::default();
    forms.load(&made_up(), &data, None).unwrap();
    (forms, kinds)
}

/// What is read from it. Forms do not change, so all tests have the same.
pub fn read() -> (Forms, Arc<CellRecords>) {
    static DATA: OnceLock<Vec<u8>> = OnceLock::new();
    let data = DATA.get_or_init(plugin);
    let made_up = made_up();
    let mut forms = Forms::default();
    forms.load(&made_up, data, None).unwrap();
    let mut records = CellRecords::default();
    records.add(&made_up, data, Box::new(data.clone()), &forms).unwrap();
    (forms, Arc::new(records))
}
