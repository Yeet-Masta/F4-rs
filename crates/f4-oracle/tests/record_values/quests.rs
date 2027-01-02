//! Quests and their aliases.

use std::ffi::c_void;

use f4_formats::plugin::Tag;
use f4_forms::{
    Form,
    alias::{Alias, AliasGifts, AliasKind, Fill},
    condition::Conditions,
    quest::{Quest, StageEntry, Target},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare_one, compare_records,
    conditions::{conditions, same_conditions},
    field,
    furnishings::same_contents,
    in_map,
    labels::{make_labels, same_keywords},
    load_part, raw, raw_all, read, shown, text,
};

pub const SPECIAL: Special = Special { size_in_version, ..Special::NONE };

fn size_in_version(record: Tag, field: Tag, version: u16, _: usize) -> Option<usize> {
    let has = |since, size| if version >= since { size } else { 0 };
    match (&record.0, &field.0) {
        (b"QUST", b"INDX") => Some(if version > 23 { 4 } else { 2 }),
        (b"QUST", b"QSTA") => Some(8 + has(0x52, 4)),
        _ => None,
    }
}

fn same_quest(ours: &Form<Quest>, theirs: &GameForm) {
    fn same_entry(ours: &StageEntry, theirs: &GameForm) {
        same_conditions(&ours.conditions, &conditions(theirs, 0));
        // SAFETY: the places and types are those of `TESQuestStageItem`. It keeps where the text is, not the text.
        unsafe {
            assert_eq!(raw(ours.next_quest), theirs.get::<u64>(0x8));
            assert_eq!((ours.flags, ours.text.is_some()), (theirs.get(0x14), theirs.get(0x16)));
        }
    }
    fn same_target(ours: &Target, theirs: &GameForm) {
        same_conditions(&ours.conditions, &conditions(theirs, 8));
        // SAFETY: the places and types are those of `TESQuestTarget`.
        unsafe {
            assert_eq!((ours.flags, ours.alias), (theirs.get(0), theirs.get(0x10)));
            assert_eq!(raw(ours.keyword), theirs.get::<u64>(0x18));
        }
    }

    let ours = &ours.data;
    assert_eq!(shown(&ours.title), text(theirs, 0x30));
    assert!(shown(&ours.animation).eq_ignore_ascii_case(&text(theirs, 0xe8)));
    same_conditions(&ours.conditions, &conditions(theirs, 0x190));
    same_conditions(&ours.event_conditions, &conditions(theirs, 0x198));
    // SAFETY: the places and types are those of `TESQuest` and what belongs to it.
    unsafe {
        assert_eq!((raw(ours.location), raw(ours.experience)), theirs.get(0xd8));
        assert_eq!((ours.delay.to_bits(), ours.flags), (theirs.get(0xf0), theirs.get(0xf4)));
        assert_eq!([ours.priority, ours.kind], theirs.get::<[u8; 2]>(0xf6));
        assert_eq!(ours.event.map_or(u32::MAX, u32::from_le_bytes), theirs.get::<u32>(0xf8));

        assert_ne!(ours.event, Some([0xff; 4]), "that is none");

        let stages = theirs.array::<usize>(0x100);
        assert_eq!(ours.stages.len(), stages.len());
        for (ours, address) in ours.stages.iter().zip(stages) {
            let theirs = GameForm { address };
            assert_eq!((ours.number, ours.flags), (theirs.get(0x18), theirs.get(0x1a)));
            let entries = theirs.array::<usize>(0);
            assert_eq!(ours.entries.len(), entries.len());
            ours.entries.iter().zip(entries).for_each(|(ours, address)| same_entry(ours, &GameForm { address }));
        }

        let objectives = theirs.array::<usize>(0x118);
        assert_eq!(ours.objectives.len(), objectives.len());
        for (ours, address) in ours.objectives.iter().zip(objectives) {
            let theirs = GameForm { address };
            assert_eq!(shown(&ours.text), text(&theirs, 0));
            assert_eq!((ours.number, ours.flags), (theirs.get(0x1c), theirs.get(0x20)));
            assert_eq!(ours.targets.len(), theirs.get::<u32>(0x18) as usize);
            let targets = GameForm { address: theirs.get(0x10) };
            for (place, ours) in ours.targets.iter().enumerate() {
                same_target(ours, &GameForm { address: targets.get(place * 8) });
            }
        }

        let globals: usize = theirs.get(0x2a8);
        let globals = if globals == 0 { Vec::new() } else { GameForm { address: globals }.array::<u64>(0) };
        assert_eq!(ours.text_globals.iter().map(|&global| raw(Some(global))).collect::<Vec<_>>(), globals);

        let aliases = theirs.array::<usize>(0x70);
        assert_eq!(ours.aliases.len(), aliases.len());
        ours.aliases.iter().zip(aliases).for_each(|(ours, address)| same_alias(ours, &GameForm { address }));
    }
}

fn same_alias(ours: &Alias, theirs: &GameForm) {
    /// Where the game keeps what most aliases do not have: maps from aliases to these.
    const ADDED_TO: usize = 0x1_4371_4130;

    assert!(shown(&ours.name).eq_ignore_ascii_case(&text(theirs, 8)));
    // SAFETY: the places and types are those of `BGSBaseAlias` and the classes made from it.
    unsafe {
        assert_eq!([ours.number, ours.flags], theirs.get::<[u32; 2]>(0x18));
        let added_to = in_map(ADDED_TO, theirs.address).map(|entry| entry.get::<u32>(8));
        assert_eq!(ours.added_to, added_to);
        let list: usize = theirs.get(0x40);
        let list = if list == 0 { Vec::new() } else { conditions(&GameForm { address: list }, 0) };
        same_conditions(ours.conditions.as_ref().unwrap_or(&Conditions::default()), &list);
    }
    if ours.kind == AliasKind::Location {
        assert_eq!(ours.gifts, AliasGifts::default());
        return same_place_fill(&ours.fill, theirs);
    }
    if let AliasKind::References(most) = ours.kind {
        // SAFETY: only the class for several has this.
        assert_eq!(most, unsafe { theirs.get::<u8>(0x48) });
    }
    same_fill(&ours.fill, theirs);
    same_gifts(&ours.gifts, theirs.address);
}

/// Compares how a `BGSRefAlias` is chosen.
fn same_fill(ours: &Fill, theirs: &GameForm) {
    // SAFETY: the places and types are those of `BGSRefAlias::GenericFillData`.
    let (kind, data): (u16, [u64; 3]) = unsafe { (theirs.get(0x20), theirs.get(0x28)) };
    let number = |letters| u64::from(u32::from_le_bytes(letters));
    // What the game would not look at may be from before.
    let (our_kind, our_data) = match *ours {
        Fill::Conditions { closest_to } => (0, vec![closest_to.unwrap_or(u32::MAX).into()]),
        // The game looks for the form at once, and the test has none.
        Fill::Forced(_) => (1, Vec::new()),
        Fill::FromAlias { alias, filter } => {
            assert_eq!(alias, data[0] as u32);
            (2, vec![data[0], raw(filter)])
        }
        Fill::FromEvent { event, data } => (3, vec![number(event), number(data)]),
        Fill::Created { object, at, level } => (4, vec![raw(object), at.into(), level.into()]),
        Fill::External { quest, alias } => (5, vec![raw(quest), alias.into()]),
        Fill::Unique(person) => (6, vec![raw(person)]),
        Fill::Near { alias, kind } => (7, vec![alias.into(), kind.into()]),
    };
    assert_eq!((our_kind, &our_data[..]), (kind, &data[..our_data.len()]));
}

/// Compares how a `BGSLocAlias` is chosen.
fn same_place_fill(ours: &Fill, theirs: &GameForm) {
    // SAFETY: the places and types are those of `BGSLocAlias`.
    unsafe {
        let kind = match *ours {
            Fill::Conditions { closest_to } => {
                assert_eq!(closest_to.unwrap_or(u32::MAX), theirs.get::<u32>(0x58));
                0
            }
            Fill::Forced(place) => {
                assert_eq!(raw(place), theirs.get::<u64>(0x28));
                1
            }
            Fill::FromAlias { alias, filter } => {
                assert_eq!((raw(filter), alias), (theirs.get(0x30), theirs.get(0x48)));
                2
            }
            Fill::FromEvent { event, data } => {
                assert_eq!([event, data], theirs.get::<[[u8; 4]; 2]>(0x4c));
                3
            }
            Fill::External { quest, alias } => {
                assert_eq!((raw(quest), alias), (theirs.get(0x38), theirs.get(0x54)));
                4
            }
            _ => panic!("{ours:?}"),
        };
        assert_eq!(kind, theirs.get::<u16>(0x20));
    }
}

fn same_gifts(ours: &AliasGifts, alias: usize) {
    const CONTENTS: usize = 0x1_4371_4190;
    const SPELLS: usize = 0x1_4371_41c0;
    const FACTIONS: usize = 0x1_4371_41f0;
    const PACKAGES: usize = 0x1_4371_4220;
    const KEYWORDS: usize = 0x1_4371_4250;
    const NAMES: usize = 0x1_4371_4280;
    const SPECIAL_PACKAGES: usize = 0x1_4371_42b0;
    const LINKS: usize = 0x1_4371_42e0;
    const DEATH_ITEMS: usize = 0x1_4057_e010;
    const VOICE: usize = 0x1_4057_e080;

    // SAFETY: these are such maps, with pointers to values of these classes. Both functions are for aliases.
    unsafe {
        let find = |map| in_map(map, alias).map(|entry| GameForm { address: entry.get(8) });
        let list = |map| find(map).map_or(Vec::new(), |list| list.array::<u64>(0));
        assert_eq!(raw_all(&ours.spells), list(SPELLS));
        assert_eq!(raw_all(&ours.factions), list(FACTIONS));
        assert_eq!(raw_all(&ours.packages), list(PACKAGES));
        let links = find(LINKS).map_or(Vec::new(), |list| list.array::<(u64, u32)>(0));
        assert_eq!(ours.links.iter().map(|&(label, alias)| (raw(label), alias)).collect::<Vec<_>>(), links);
        assert_eq!(raw(ours.name), find(NAMES).map_or(0, |name| name.address as u64));
        match find(CONTENTS) {
            Some(contents) => same_contents(&ours.contents, contents.address),
            None => assert!(ours.contents.items.is_empty()),
        }
        match find(KEYWORDS) {
            Some(keywords) => same_keywords(&ours.keywords, &keywords, 0),
            None => assert!(ours.keywords.0.is_empty()),
        }
        let special = &ours.special_packages;
        let lists = [
            special.spectator,
            special.sees_body,
            special.guard_warns,
            special.enters_combat,
            special.follower_order,
            special.elevator,
        ];
        assert_eq!(lists.map(raw), find(SPECIAL_PACKAGES).map_or([0; 6], |lists| lists.get::<[u64; 6]>(8)));
        for (ours, function) in [(raw(ours.death_items), DEATH_ITEMS), (raw(ours.voice), VOICE)] {
            let theirs = game().function::<unsafe extern "win64" fn(usize) -> u64>(function)(alias);
            assert_eq!(ours, theirs);
        }
    }
}

/// Quests of a kind that the files do not have, with their versions.
fn unusual_quests() -> Vec<(u16, Vec<u8>)> {
    let part = |tag: &[u8; 4], data: &[u8]| field(Tag(*tag), data);
    let number = |tag: &[u8; 4], number: u32| part(tag, &number.to_le_bytes());
    let condition = |value: f32| {
        let mut data = [0; 32];
        data[4..8].copy_from_slice(&value.to_le_bytes());
        part(b"CTDA", &data)
    };
    let end = part(b"ALED", &[]);
    let objective = |place: u16, text: &[u8]| [part(b"QOBJ", &place.to_le_bytes()), part(b"NNAM", text)].concat();
    let cases = vec![
        (131, vec![part(b"DNAM", &[0xff; 12]), number(b"QTGL", 0), number(b"QTGL", 5), number(b"QTGL", 5)]),
        (131, vec![part(b"DATA", &[0xfe, 7, 0, 0, 0, 0, 0x80, 0x3f, 9, 1, 0, 0]), number(b"ENAM", u32::MAX)]),
        // Stages of old records have shorter numbers.
        (23, vec![part(b"INDX", &[7, 3]), part(b"QSDT", &[1]), number(b"NAM0", 5), condition(1.0)]),
        // Conditions belong to the last entry, also behind a stage without one and behind the mark for events.
        (
            131,
            vec![
                condition(1.0),
                part(b"INDX", &[1, 0, 2, 0]),
                part(b"QSDT", &[1]),
                part(b"CNAM", b"text\0"),
                part(b"NEXT", &[]),
                condition(2.0),
                part(b"INDX", &[2, 0, 4, 0]),
                condition(3.0),
            ],
        ),
        // Then to the last target, with which stages end.
        (
            131,
            vec![
                part(b"INDX", &[1, 0, 2, 0]),
                part(b"QSDT", &[1]),
                objective(3, b"three\0"),
                condition(1.0),
                part(b"QSTA", &[1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0]),
                part(b"CNAM", b"text\0"),
                part(b"NEXT", &[]),
                condition(2.0),
            ],
        ),
        // An objective for a target that has none, and a target without a label.
        (0x51, vec![part(b"QSTA", &[1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0]), objective(2, b"two\0")]),
        // Numbers of objectives in any order, twice, and with four bytes. A flag behind the text is for nothing.
        (
            131,
            vec![
                objective(5, b"a\0"),
                objective(2, b"b\0"),
                objective(9, b"c\0"),
                objective(5, b"d\0"),
                objective(2, b"e\0"),
                [number(b"QOBJ", 0x1_0005), number(b"FNAM", 3), part(b"NNAM", b"f\0"), number(b"FNAM", 9)].concat(),
                objective(5, b"g\0"),
                objective(9, b"h\0"),
            ],
        ),
        // Aliases of old records have flags on their own.
        (131, vec![number(b"ALST", 1), part(b"BNAM", &[]), part(b"QNAM", &[]), end.clone()]),
        (131, vec![number(b"ALST", 1), part(b"FNAM", &[1, 2]), part(b"ONAM", &[]), end.clone()]),
        (131, vec![number(b"ALLS", 1), part(b"BNAM", &[]), part(b"ONAM", &[]), end.clone()]),
        (131, vec![number(b"ALLS", 1), part(b"FNAM", &[1, 2]), end.clone()]),
        // What an alias has if fields say that there is nothing.
        (
            131,
            vec![number(b"ALST", 1), number(b"ALFI", u32::MAX), number(b"ALCC", u32::MAX), condition(1.0), end.clone()],
        ),
        (131, vec![number(b"ALLS", 1), number(b"ALFA", 2), number(b"KNAM", 5), end.clone()]),
        (131, vec![number(b"ALST", 1), number(b"ALFA", 2), number(b"ALRT", 5), number(b"ALDN", 0), end.clone()]),
        // Fields that say that there is nothing do not take away what was there.
        (
            131,
            vec![
                number(b"ALST", 1),
                [number(b"ALFI", 3), number(b"ALFI", u32::MAX), number(b"ALDN", 5), number(b"ALDN", 0)].concat(),
                end.clone(),
            ],
        ),
        // An event without what it is about, and another quest without the number of its alias.
        (131, vec![number(b"ALST", 1), number(b"ALFE", 5), end.clone()]),
        (131, vec![number(b"ALLS", 1), number(b"ALFE", 5), end.clone()]),
        (131, vec![number(b"ALST", 1), number(b"ALEQ", 5), end.clone()]),
        (131, vec![number(b"ALLS", 1), number(b"ALEQ", 5), end.clone()]),
        // Two aliases, with something behind them.
        (
            131,
            vec![
                number(b"ALCS", 1),
                part(b"ALMI", &[7]),
                number(b"ALST", 1),
                [number(b"ALSP", 5), number(b"ALSP", 5), number(b"ALFC", 5), number(b"ALFC", 5)].concat(),
                [number(b"ALPC", 5), number(b"ALPC", 5), part(b"ALLA", &[5; 20])].concat(),
                end.clone(),
                number(b"ALLS", 2),
                end,
                number(b"LNAM", 5),
            ],
        ),
    ];
    cases.into_iter().map(|(version, fields): (u16, Vec<Vec<u8>>)| (version, fields.concat())).collect()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn quests_mean_the_same() {
    /// Stands in for `BGSStoryEventManager::GetEventIndex` and `GetEventMemberIndex`, because the test has no events.
    extern "win64" fn event(_: *const c_void, event: u32) -> u32 {
        event
    }
    extern "win64" fn member(_: *const c_void, _: u32, member: u32) -> u32 {
        member
    }

    make_labels();
    // SAFETY: the signatures are those of the original.
    unsafe {
        game().replace(0x1_407e_d270, event as *const c_void);
        game().replace(0x1_407e_d300, member as *const c_void);
    }
    let texts =
        [b"FULL", b"FLTR", b"NAM2", b"CNAM", b"NNAM", b"SNAM", b"ALID", b"CTDA", b"CIS1", b"CIS2", b"KSIZ", b"COCT"];
    compare_records::<Quest>(&texts, &[], false, same_quest);

    for (version, fields) in unusual_quests() {
        compare_one(version, &fields, same_quest);
    }

    // A record for a part leaves the quest as it is. The original only notes the file.
    let data = |number: u8| {
        let fields: [(_, &[u8]); 4] =
            [(b"DNAM", &[number; 12]), (b"QOBJ", &[number, 0]), (b"NNAM", b"text\0"), (b"LNAM", &[number, 0, 0, 0])];
        fields.map(|(tag, data)| field(Tag(*tag), data)).concat()
    };
    let theirs = game().load_form(Tag(*b"QUST"), 131, &data(1));
    let ours = read(131, &data(1), None);
    same_quest(&load_part(&ours, &theirs, 0x1_405d_5560, 131, &data(2)), &theirs);
}
