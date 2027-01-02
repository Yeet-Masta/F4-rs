//! Locations.

use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::c_void,
};

use f4_core::random::Random;
use f4_formats::plugin::{Fields, Record, Tag};
use f4_forms::{
    Form, FormType, Link,
    world_location::{UnloadedReference, WorldLocation},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare_one, compare_records, each_record, field,
    labels::{LABELS, OTHERS, make_labels, same_keywords},
    linked, load_part, map_entries, raw, read, shown, text,
};

pub const SPECIAL: Special = Special::NONE;

/// Lets the game find people, kinds of references, worlds and references for the numbers that locations have for them,
/// and gives the numbers of each of these.
fn make_parts_of_locations() -> [BTreeSet<u32>; 4] {
    /// Stands in for `TESObjectREFR::GetHandle`, which counts who uses the reference.
    extern "win64" fn handle_of(reference: *const u8, handle: *mut u32) -> *mut u32 {
        // SAFETY: the game passes a reference and the place for a number.
        unsafe { handle.write(reference.add(0x14).cast::<u32>().read_unaligned()) };
        handle
    }

    make_labels();
    // SAFETY: the signature is that of the original.
    unsafe { game().replace(0x1_4041_1410, handle_of as *const c_void) };
    // Those of the records, and some for made-up ones.
    let mut numbers = [1100, 1110, 1120, 1130].map(|first| (first..first + 10).collect::<BTreeSet<u32>>());
    each_record(
        |tag| tag == WorldLocation::TAG,
        |record| {
            let data = record.data().unwrap();
            for part in Fields::new(&data).map(Result::unwrap) {
                let (kind, size, offset) = match &part.tag.0 {
                    b"ACUN" | b"LCUN" => (0, 12, 0),
                    b"ACSR" | b"LCSR" => (1, 16, 0),
                    b"ACEC" | b"LCEC" | b"RCEC" => (2, part.data.len(), 0),
                    b"ACEP" | b"LCEP" => (3, 12, 4),
                    _ => continue,
                };
                let links = part.data.chunks_exact(size).map(|entry| &entry[offset..offset + 4]);
                numbers[kind].extend(links.map(|link| u32::from_le_bytes(link.try_into().unwrap()) & 0xff_ffff));
            }
        },
    );
    for (tag, numbers) in [b"NPC_", b"LCRT", b"WRLD", b"REFR"].into_iter().zip(&numbers) {
        let form = game().create_form(Tag(*tag)).unwrap();
        let forms = numbers.iter().map(|&number| (number, GameForm { address: form.address }));
        OTHERS.with_borrow_mut(|others| others.extend(forms));
    }
    numbers
}

#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn same_world_location(ours: &Form<WorldLocation>, theirs: &GameForm, numbers: &[BTreeSet<u32>; 4]) {
    /// The maps of all locations for objects that are not there at first, and for those that come with others.
    const DISABLED: usize = 0x1_436e_8d10;
    const ENABLE_PARENTS: usize = 0x1_436e_8cb0;
    /// The place of a reference that has none.
    const NO_CELL: u32 = 0x7fff_7fff;

    let ours = &ours.data;
    // The game counts plugins, of which there is only one here. The port keeps those that do not exist.
    let number = |link: Option<Link<f4_forms::Any>>| raw(link) as u32 & 0xff_ffff;
    let [people, kinds, worlds, references] = numbers;
    let cell = |[x, y]: [i16; 2]| u32::from(x as u16) << 16 | u32::from(y as u16);
    let unloaded = |it: &UnloadedReference| {
        // That is what the game has if there is none.
        assert_ne!(it.cell.map(cell), Some(NO_CELL));
        [number(it.reference), number(it.parent), it.cell.map_or(NO_CELL, cell)]
    };
    // SAFETY, for all of these: the places and types are those of `BGSLocation` and its parts.
    unsafe {
        assert_eq!(shown(&ours.title), text(theirs, 0x28));
        // A made-up number can be that of something else.
        let mut keywords = ours.keywords.clone();
        keywords.0.retain(|link| numbers.iter().all(|numbers| !numbers.contains(&(link.id.0 & 0xff_ffff))));
        same_keywords(&keywords, theirs, 0x30);
        let links = [raw(ours.parent), raw(ours.crime_faction), raw(ours.music)];
        assert_eq!(links, theirs.get::<[u64; 3]>(0x50));
        let numbers = [raw(ours.marker) as u32, ours.radius.to_bits(), ours.actor_fade.to_bits()];
        assert_eq!(numbers, theirs.get::<[u32; 3]>(0x70));
        assert_eq!(raw(ours.horse_marker) as u32, theirs.get::<u32>(0x7c));

        let id = |address: usize| GameForm { address }.get::<u32>(0x14);
        let ours_references = ours.special_references.iter().filter(|it| kinds.contains(&(it.kind.id.0 & 0xff_ffff)));
        let ours_references = ours_references.map(|it| (it.kind.id.0 & 0xff_ffff, unloaded(&it.reference)));
        let theirs_references = theirs.array::<[usize; 3]>(0x80);
        let theirs_references = theirs_references.iter().map(|it| {
            let entry = GameForm { address: it.as_ptr().addr() };
            (id(it[0]), entry.get::<[u32; 3]>(8))
        });
        assert_eq!(ours_references.collect::<Vec<_>>(), theirs_references.collect::<Vec<_>>());

        let ours_people = ours.people.iter().filter(|it| people.contains(&(it.person.id.0 & 0xff_ffff)));
        let ours_people = ours_people.map(|it| (it.person.id.0 & 0xff_ffff, number(it.reference), raw(it.home)));
        let theirs_people = theirs.array::<[usize; 3]>(0x98).into_iter();
        let theirs_people = theirs_people.map(|[who, reference, home]| (id(who), reference as u32, home as u64));
        assert_eq!(ours_people.collect::<Vec<_>>(), theirs_people.collect::<Vec<_>>());
    }

    let mut belonging = BTreeMap::new();
    for change in &ours.cells {
        let world = number(change.world);
        if worlds.contains(&world) {
            belonging.extend(change.cells.iter().map(|&place| ((world, cell(place)), change.do_belong)));
        }
    }
    let changed: BTreeSet<_> = belonging.keys().map(|(world, _)| *world).collect();
    for world in changed {
        let address = LABELS.with_borrow(|labels| labels.as_ref().unwrap()[&world].as_ptr().addr());
        let theirs_cells: BTreeMap<u32, usize> =
            unsafe { map_entries(address + 0x118, 0x10).iter().map(|entry| (entry.get(0), entry.get(8))).collect() };
        for (&(_, place), &do_belong) in belonging.range((world, 0)..=(world, u32::MAX)) {
            assert_eq!(theirs_cells.get(&place), do_belong.then_some(&theirs.address));
        }
    }

    if !ours.disabled.is_empty() {
        let disabled: BTreeMap<u32, bool> =
            unsafe { map_entries(DISABLED, 8).iter().map(|entry| (entry.get(0), entry.get::<u8>(4) != 0)).collect() };
        assert!(ours.disabled.iter().all(|link| disabled[&(link.id.0 & 0xff_ffff)]));
    }
    let mut parents: BTreeMap<_, _> = BTreeMap::new();
    for it in &ours.enable_parents {
        if references.contains(&number(it.parent)) {
            parents.insert(number(it.reference), (number(it.parent), it.flags));
        }
    }
    if !parents.is_empty() {
        let theirs: BTreeMap<u32, (u32, u8)> = unsafe {
            let entries = map_entries(ENABLE_PARENTS, 0x10);
            entries.iter().map(|entry| (entry.get(0), (entry.get(4), entry.get(8)))).collect()
        };
        assert!(parents.iter().all(|(reference, parent)| theirs[reference] == *parent));
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn locations_mean_the_same() {
    let numbers = make_parts_of_locations();
    let same = |ours: &Form<WorldLocation>, theirs: &GameForm| same_world_location(ours, theirs, &numbers);
    compare_records::<WorldLocation>(&[b"FULL", b"KSIZ"], &[b"FNAM", b"NAM0"], false, same);

    let mut random = Random::new(1);
    let mut parts = (read(131, &[], None), game().load_form(WorldLocation::TAG, 131, &[]));
    let tags = [b"ACUN", b"LCUN", b"RCUN", b"ACSR", b"LCSR", b"RCSR", b"ACEC", b"RCEC", b"LCID", b"LCEP", b"ACPR"];
    for _ in 0..3000 {
        let mut data = Vec::new();
        for _ in 0..random.below(9) {
            let tag = tags[random.below(tags.len() as u32) as usize];
            // Few numbers, so that they are often there again.
            let value = (0..random.below(5)).flat_map(|_| {
                let mut number = |first: u32| first + random.below(9);
                match tag {
                    b"ACUN" | b"LCUN" => vec![number(1098), number(0), number(0)],
                    b"RCUN" => vec![number(1098)],
                    b"ACSR" | b"LCSR" => vec![number(1110), number(1), number(0), number(0)],
                    b"RCSR" | b"LCID" => vec![number(1)],
                    b"ACEC" | b"RCEC" => vec![number(1118)],
                    b"LCEP" => vec![number(1), number(1128), number(0)],
                    _ => vec![number(1), number(1), number(1)],
                }
            });
            data.extend(field(Tag(*tag), &value.flat_map(u32::to_le_bytes).collect::<Vec<_>>()));
        }
        compare_one(131, &data, same);
        if random.below(9) == 0 {
            parts = (read(131, &data, None), game().load_form(WorldLocation::TAG, 131, &data));
        }
        let number = random.below(1000).to_le_bytes();
        data.extend(field(Tag(*[b"PNAM", b"RNAM", b"MNAM"][random.below(3) as usize]), &number));
        parts.0 = load_part(&parts.0, &parts.1, 0x1_4037_eb00, 131, &data);
        same(&parts.0, &parts.1);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn squares_belong_to_the_same_locations() {
    linked::compare_squares();
}

/// Gives what the game finds in the first plugin and what other plugins changed.
fn persistent_references(form: &GameForm, data: &[u8]) -> Vec<[u32; 3]> {
    const LOAD: usize = 0x1_4037_f3d0;

    let list = GameForm { address: Box::leak(Box::new([0_u64; 3])).as_mut_ptr().expose_provenance() };
    let game = game();
    // SAFETY: the signature is that of the original, and three zeros are an empty array.
    game.with_record(&Record::new(WorldLocation::TAG, 0x800, 131, data), |_| unsafe {
        game.function::<unsafe extern "win64" fn(usize, usize) -> bool>(LOAD)(form.address, list.address);
    });
    drop(game);
    // SAFETY: the type is that of `UnloadedRefData`.
    unsafe { list.array(0) }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn locations_have_the_same_references() {
    /// Stands in for `TESFile::GetThreadSafeFile`, which opens the plugin again.
    extern "win64" fn same_plugin(plugin: *const u8, _: u32) -> *const u8 {
        plugin
    }
    /// Stands in for `TESFile::FindForm`. The test has the plugin at the record.
    extern "win64" fn is_there(_: *const u8, _: *const u8) -> bool {
        true
    }

    make_labels();
    // SAFETY: the signatures are those of the originals.
    unsafe {
        game().replace(0x1_4013_22b0, same_plugin as *const c_void);
        game().replace(0x1_4013_0a20, is_there as *const c_void);
    }
    let same = |ours: &Form<WorldLocation>, theirs: Vec<[u32; 3]>| {
        let number = |link: Option<Link<f4_forms::Any>>| raw(link) as u32 & 0xff_ffff;
        let ours = ours.data.persistent_references().map(|it| {
            let [x, y] = it.cell.unwrap_or([i16::MAX; 2]).map(|number| u32::from(number as u16));
            [number(it.reference), number(it.parent), x << 16 | y]
        });
        // The game has empty places for those that another plugin took away.
        let theirs = theirs.into_iter().filter(|entry| entry[0] != 0);
        assert_eq!(ours.collect::<Vec<_>>(), theirs.collect::<Vec<_>>());
    };
    each_record(
        |tag| tag == WorldLocation::TAG,
        |record| {
            let data = record.data().unwrap();
            let theirs = game().load_form(WorldLocation::TAG, 131, &data);
            same(&read(131, &data, None), persistent_references(&theirs, &data));
        },
    );

    let mut random = Random::new(1);
    for _ in 0..2000 {
        let mut entries = |tag, size| {
            let numbers = (0..random.below(9) * size).map(|_| 1 + random.below(12));
            field(Tag(tag), &numbers.collect::<Vec<_>>().into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>())
        };
        let first = entries(*b"LCPR", 3);
        let mut ours = read::<WorldLocation>(131, &first, None);
        let theirs = game().load_form(WorldLocation::TAG, 131, &first);
        for _ in 0..2 {
            let other = [entries(*b"LCPR", 3), entries(*b"ACPR", 3), entries(*b"RCPR", 1)].concat();
            ours = read(131, &other, Some(&ours));
            game().load_form_again(&theirs, WorldLocation::TAG, 131, &other);
            same(&ours, persistent_references(&theirs, &first));
        }
    }
}
