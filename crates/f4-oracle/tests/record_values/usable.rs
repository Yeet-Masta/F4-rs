//! What can be used where it is: activators, plants, furniture and terminals.

use f4_core::random::Random;
use f4_formats::plugin::{Fields, Tag};
use f4_forms::{
    Form, FormType,
    activator::{Activator, Flora, Furniture, MenuResult, RadioReceiver, Terminal},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special,
    actor_values::same_properties,
    compare,
    conditions::{conditions, same_conditions},
    each_record, field,
    furnishings::same_contents,
    labels::{ATTACH_POINT, make_labels, same_keywords, same_places},
    linked,
    models::{same_destructible, same_swapped_model},
    navigation::{register_cells_and_doors, same_mesh},
    parts::same_object,
    raw, read, shown, text,
};

pub const SPECIAL: Special = Special { size_in_version, ..Special::NONE };

fn size_in_version(record: Tag, field: Tag, version: u16, size: usize) -> Option<usize> {
    let has = |since, size| if version >= since { size } else { 0 };
    match (&record.0, &field.0) {
        (b"FURN" | b"TERM", b"SNAM") => Some(size / 24 * (20 + has(0x7d, 4))),
        (b"FURN" | b"TERM", b"WBDT") => Some(if version < 0x4e { 2 } else { 1 }),
        (b"ACTI", b"RADR") => Some(9 + has(0x5c, 4) + has(0x79, 1)),
        _ => None,
    }
}

/// Compares what all things have that can be used.
pub fn same_activator(ours: &Activator, theirs: &GameForm) {
    /// Finds the conditions, or nothing if there are none.
    const CONDITIONS: usize = 0x1_4032_8ad0;
    const USE_TEXT: usize = 0x1_4032_8ec0;
    const RADIO: usize = 0x1_4032_93b0;

    assert_eq!(shown(&ours.title), text(theirs, 0x70));
    same_swapped_model(&ours.model, theirs, 0x78);
    same_destructible(&ours.destructible, theirs, 0xb8);
    same_keywords(&ours.keywords, theirs, 0xd0);
    same_properties(&ours.properties, theirs, 0xf8);
    // SAFETY: the places and types are those of the original's classes, and the signatures those of its functions.
    unsafe {
        assert_eq!([raw(ours.location_type)], theirs.get::<[u64; 1]>(0x108));
        assert_eq!([raw(ours.terminal)], theirs.get::<[u64; 1]>(0x118));
        same_mesh(&ours.navmesh, theirs.get(0x120));
        assert_eq!([raw(ours.loop_sound), raw(ours.use_sound), raw(ours.water)], theirs.get::<[u64; 3]>(0x128));
        assert_eq!(ours.flags, theirs.get::<u16>(0x140));

        let form = theirs.address;
        let list = game().function::<unsafe extern "win64" fn(usize) -> usize>(CONDITIONS)(form);
        let list = if list == 0 { Vec::new() } else { conditions(&GameForm { address: list }, 0) };
        same_conditions(&ours.conditions, &list);

        let mut found = 0usize;
        let has_text =
            game().function::<unsafe extern "win64" fn(usize, *mut usize) -> bool>(USE_TEXT)(form, &mut found);
        assert_eq!(ours.use_text.is_some(), has_text);
        assert_eq!(shown(&ours.use_text), text(&GameForm { address: (&raw const found).addr() }, 0));

        let mut radio = [0u32; 6];
        game().function::<unsafe extern "win64" fn(usize, *mut [u32; 6])>(RADIO)(form, &mut radio);
        let RadioReceiver { output, frequency, volume, is_on, is_clear } = ours.radio.unwrap_or_default();
        let flags = [is_on, is_clear].map(u8::from);
        let [on, clear, ..] = radio[4].to_le_bytes();
        let their_output = linked::number_of(u64::from(radio[0]) | u64::from(radio[1]) << 32);
        assert_eq!(raw(output), their_output);
        let numbers = [frequency.to_bits(), volume.to_bits()];
        assert_eq!((numbers, flags), ([radio[2], radio[3]], [on != 0, clear != 0].map(u8::from)));
    }
}

/// Compares what all furniture has.
fn same_furniture(ours: &Furniture, theirs: &GameForm) {
    const CONTAINER: usize = 0x1_4031_5260;
    const IS_ENABLED: usize = 0x1_4031_5170;

    same_activator(&ours.activator, theirs);
    // SAFETY: the places and types are those of the original's classes, and the signature that of its function.
    unsafe {
        // The game has a list for the entries of each marker, but there is never more than one.
        let entries = if ours.entries == 0 { Vec::new() } else { vec![[u32::MAX, ours.entries]] };
        assert_eq!(entries, theirs.array::<[u32; 2]>(0x148));
        same_places(&ours.attach_points, ATTACH_POINT, theirs, 0x168);
        assert_eq!((ours.workbench, ours.flags), (theirs.get(0x178), theirs.get(0x17c)));
        assert_eq!(raw(ours.associated), theirs.get::<u64>(0x180));
        for marker in 0..33 {
            let enabled =
                game().function::<unsafe extern "win64" fn(usize, u32) -> bool>(IS_ENABLED)(theirs.address, marker);
            assert_eq!(ours.is_marker_enabled(marker as usize), enabled);
        }
        let markers = ours.markers.iter().map(|marker| {
            (marker.position.map(f32::to_bits), raw(marker.keyword), marker.heading.to_bits(), marker.entries)
        });
        let game_markers = theirs.array::<([u32; 4], u64, u32, u32)>(0x188).into_iter();
        let game_markers =
            game_markers.map(|([x, y, z, _], keyword, heading, entries)| ([x, y, z], keyword, heading, entries));
        assert_eq!(markers.collect::<Vec<_>>(), game_markers.collect::<Vec<_>>());
        let container = game().function::<unsafe extern "win64" fn(usize) -> usize>(CONTAINER)(theirs.address);
        if container == 0 {
            assert!(ours.contents.items.is_empty());
        } else {
            same_contents(&ours.contents, container);
        }
    }
}

/// Fields of things that can be used in which not every value is allowed.
pub const USABLE_TEXTS: [&[u8; 4]; 14] = [
    b"FULL", b"MODL", b"MODT", b"KSIZ", b"DMDL", b"DMDT", b"DSTA", b"ATTX", b"RNAM", b"CTDA", b"CIS1", b"CIS2",
    b"CITC", b"NVNM",
];

#[test]
#[ignore = "needs the game's executable and files"]
fn usable_things_mean_the_same() {
    make_labels();
    register_cells_and_doors();
    compare::<Activator>(&USABLE_TEXTS, &[b"MODC", b"STCP"], false, |ours, theirs| {
        same_object(ours, theirs);
        same_activator(&ours.data, theirs);
    });
    for version in [0x5b, 0x5c, 0x78, 0x79] {
        let data = field(Tag(*b"RADR"), &[1; 14]);
        let theirs = game().load_form(Activator::TAG, version, &data);
        same_activator(&read::<Activator>(version, &data, None).data, &theirs);
    }
    compare::<Flora>(&USABLE_TEXTS, &[b"MODC", b"VNAM"], false, |ours, theirs| {
        same_object(ours, theirs);
        let data = &ours.data;
        same_activator(&data.activator, theirs);
        // SAFETY: the places and types are those of the original's classes.
        unsafe {
            assert_eq!([raw(data.harvest_sound), raw(data.product)], theirs.get::<[u64; 2]>(0x150));
            assert_eq!(data.chances, theirs.get::<[u8; 4]>(0x160));
        }
    });

    let same_furniture_form = |ours: &Form<Furniture>, theirs: &GameForm| {
        same_object(ours, theirs);
        same_furniture(&ours.data, theirs);
    };
    let templates = [b"OBTE", b"OBTS", b"OBTF", b"STOP", b"COCT", b"ENAM"];
    compare(&[&USABLE_TEXTS[..], &templates].concat(), &[b"MODC", b"FNMK"], false, same_furniture_form);

    // Weapons, armor and people have more templates.
    let mut templates = Vec::new();
    each_record(
        |tag| [Tag(*b"WEAP"), Tag(*b"ARMO"), Tag(*b"NPC_")].contains(&tag),
        |record| {
            let data = record.data().unwrap();
            let fields = Fields::new(&data).map(Result::unwrap).skip_while(|part| part.tag != Tag(*b"OBTE"));
            let own = [b"OBTE", b"OBTF", b"FULL", b"OBTS"].map(|&tag| Tag(tag));
            let data: Vec<_> = fields.take_while(|part| own.contains(&part.tag)).collect();
            if !data.is_empty() {
                templates.push(data.into_iter().flat_map(|part| field(part.tag, part.data)).collect::<Vec<_>>());
            }
        },
    );
    let check = |version, data: &[u8]| {
        let theirs = game().load_form(Furniture::TAG, version, data);
        same_furniture_form(&read(version, data, None), &theirs);
    };
    let end = field(Tag(*b"STOP"), &[]);
    for (place, data) in templates.iter().enumerate() {
        let data = [data, &end[..]].concat();
        check(131, &data);
        check([0x2f, 0x30, 0x31, 0x3d, 0x3e, 0x57, 0x58, 0x5a, 0x5b][place % 9], &data);
    }
    println!("{} objects with templates", templates.len());
    assert_ne!(templates.len(), 0);
    // Each kind of change, and numbers that are too large.
    let mut random = Random::new(1);
    for kind in 0..64 {
        let step = [1.234, -2.5, 400.0, 1e9, -1e30, f32::NAN, 21_474_836.0][kind as usize % 7];
        let change = [kind, kind / 8, random.number(), random.number(), random.number(), step.to_bits()];
        let head = [0u32, 1].map(u32::to_le_bytes).concat();
        let rest = [&[3, 1, 9, 2, 7, 0, 1, 1, 5, 0, 0, 0, 4, 6][..], &change.map(u32::to_le_bytes).concat()].concat();
        let data = [field(Tag(*b"OBTE"), &[1, 0, 0, 0]), field(Tag(*b"OBTS"), &[head, rest].concat()), end.clone()];
        check(131, &data.concat());
    }
    // Fields that no furniture of the owner has.
    let place: Vec<u8> = [1.5f32, 2.5, 3.5, 4.5].into_iter().flat_map(f32::to_le_bytes).collect();
    let marker = [&place[..], &[8, 0, 0, 0, 6, 0, 0, 0]].concat();
    let parts = [
        field(Tag(*b"KNAM"), &[7, 0, 0, 0]),
        field(Tag(*b"RNAM"), &place),
        field(Tag(*b"SNAM"), &marker.repeat(3)),
        field(Tag(*b"ENAM"), &[1, 0, 0, 0]),
        field(Tag(*b"ENAM"), &[5, 0, 0, 0]),
        field(Tag(*b"NAM0"), &[3, 0, 0, 0]),
        field(Tag(*b"NAM0"), &[0; 4]),
        field(Tag(*b"FNAM"), &[3, 0]),
        field(Tag(*b"ENAM"), &[0xff; 4]),
        field(Tag(*b"FNMK"), &[9, 0, 0, 0]),
    ];
    for start in 0..parts.len() {
        for end in start + 1..=parts.len() {
            let data = parts[start..end].concat();
            // Markers of older versions are shorter, which another part of the test has.
            check(131, &data);
            if !(start..end).contains(&2) {
                check(0x24, &data);
                check(0x25, &data);
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn terminals_mean_the_same() {
    make_labels();
    register_cells_and_doors();
    let same_terminal = |ours: &Form<Terminal>, theirs: &GameForm| {
        same_object(ours, theirs);
        let data = &ours.data;
        same_furniture(&data.furniture, theirs);
        assert_eq!([shown(&data.header), shown(&data.welcome)], [text(theirs, 0x1d0), text(theirs, 0x1d8)]);
        // SAFETY: the places and types are those of the original's classes.
        unsafe {
            let texts = GameForm { address: theirs.get(0x1a0) };
            assert_eq!(data.texts.len(), theirs.get::<u32>(0x1b0) as usize);
            for (place, ours) in data.texts.iter().enumerate() {
                let theirs = GameForm { address: texts.address + place * 0x10 };
                assert_eq!(ours.text, text(&theirs, 0));
                same_conditions(&ours.conditions, &self::conditions(&theirs, 8));
            }
            let entries = GameForm { address: theirs.get(0x1b8) };
            assert_eq!(data.entries.len(), theirs.get::<u32>(0x1c8) as usize);
            for (place, ours) in data.entries.iter().enumerate() {
                let theirs = GameForm { address: entries.address + place * 0x28 };
                assert_eq!([&ours.text, shown(&ours.response)], [text(&theirs, 0), text(&theirs, 8)]);
                same_conditions(&ours.conditions, &self::conditions(&theirs, 0x18));
                let (flags, result) = (theirs.get::<u8>(0x22), GameForm { address: theirs.get(0x10) });
                assert_eq!((ours.id.unwrap_or(0xffff), ours.flags), (theirs.get(0x20), flags & 3));
                let shown = |offset| if result.address == 0 { String::new() } else { text(&result, offset) };
                // The lowest of these bits counts.
                let kind = flags & 0x3c & (flags & 0x3c).wrapping_neg();
                match &ours.result {
                    MenuResult::Open(link) => {
                        assert!([4, 0x20].contains(&kind));
                        assert_eq!(raw(*link), result.address as u64);
                    }
                    MenuResult::Text(text) => assert_eq!((kind, text), (8, &shown(0))),
                    MenuResult::Image(path) => assert_eq!((kind, path), (0x10, &shown(8))),
                }
            }
        }
    };
    let own = [b"NAM0", b"WNAM", b"DESC", b"BTXT", b"BSIZ", b"ISIZ", b"ITXT", b"ANAM", b"UNAM", b"COCT"];
    compare(&[&USABLE_TEXTS[..], &own].concat(), &[b"MODC"], false, same_terminal);
    // Kinds of entries that no terminal of the owner has.
    for flags in 0..0x20 {
        let result = |tag: &[u8; 4], value: &[u8]| [field(Tag(*b"ANAM"), &[flags]), field(Tag(*tag), value)].concat();
        let results = [result(b"UNAM", b"Text\0"), result(b"TNAM", &[5, 0, 0, 0]), result(b"VNAM", b"Picture.dds\0")];
        for result in results.into_iter().chain([field(Tag(*b"ANAM"), &[flags]), Vec::new()]) {
            let condition = field(Tag(*b"CTDA"), &[0; 32]);
            let head = [&condition[..], &result, &field(Tag(*b"RNAM"), b"Nothing\0")].concat();
            let entry = [&field(Tag(*b"ITXT"), b"Entry\0")[..], &result, &condition].concat();
            let text = [field(Tag(*b"BTXT"), b"Body\0"), condition].concat();
            let data = [&head[..], &entry, &text, &entry].concat();
            let theirs = game().load_form(Terminal::TAG, 131, &data);
            same_terminal(&read(131, &data, None), &theirs);
        }
    }
}
