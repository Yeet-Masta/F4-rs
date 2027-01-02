//! Races.

use std::{
    cell::RefCell,
    ffi::{CStr, c_char, c_void},
    sync::OnceLock,
};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Form, FormId, FormType,
    race::{AnimationSet, Animations, BodyShapes, FaceRegion, Head, Race, RaceNumbers, TintChoice, TintFiles},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special,
    actor_values::same_properties,
    compare,
    conditions::{conditions, same_conditions},
    field,
    labels::{ATTACH_POINT, make_labels, same_keywords, same_places},
    map_entries,
    models::{same_model, same_path},
    parts::same_sound_tags,
    people::same_attacks,
    raw, raw_all, read, shown, sorted, text,
};

pub const SPECIAL: Special = Special { size_in_version, least_version, ..Special::NONE };

fn size_in_version(record: Tag, field: Tag, version: u16, size: usize) -> Option<usize> {
    let has = |since, size| if version >= since { size } else { 0 };
    match (&record.0, &field.0) {
        (b"RACE", b"ATKD") => Some(44),
        (b"RACE", b"DATA") => {
            let weights = if version < 109 { 8 } else { 24 };
            let unused = if version < 89 { 12 } else { 0 };
            let old = 106 + weights + unused;
            Some(old + has(124, 4) + has(83, 36) + has(96, 18) + has(118, 4) + has(98, 4) + has(101, 4))
        }
        (b"RACE", b"TTEC") => Some(size / 14 * (10 + has(0x6e, 4))),
        _ => None,
    }
}

fn least_version(tag: Tag) -> u16 {
    match &tag.0 {
        b"RACE" => 0x4e,
        _ => 0,
    }
}

/// What the game does with the animations of a race: other races that share them, and folders.
#[derive(Debug, Default, PartialEq)]
struct GameAnimations {
    shared: Vec<[u32; 2]>,
    /// For each race and by each race.
    sets: Vec<([u32; 2], AnimationSet)>,
    /// The labels for the next one.
    keywords: Vec<Vec<u64>>,
}

thread_local! {
    /// What the game said in this thread, so that tests beside each other have their own.
    static ANIMATIONS: RefCell<GameAnimations> = RefCell::default();
}

/// Makes the game tell the test about animations. It has no list of them, and no labels to look for.
pub fn watch_animations() {
    /// Pointers to texts, 32 of them and then where the next ones are.
    const PAGE: usize = 32;
    /// Gives the text of a `BSFixedString`. While the game runs, the test has the lock for it, so it calls this itself.
    static TEXT: OnceLock<unsafe extern "win64" fn(usize) -> *const c_char> = OnceLock::new();

    unsafe fn raw_text(address: usize) -> String {
        // SAFETY: the caller has a text there.
        unsafe { CStr::from_ptr(TEXT.get().unwrap()(address)) }.to_str().unwrap().to_owned()
    }

    extern "win64" fn add_keywords(_: usize, ids: usize, _: usize) {
        // SAFETY: a `BSScrapArray` of pointers, which are still numbers.
        let ids = unsafe {
            let ids = GameForm { address: ids };
            let first = GameForm { address: ids.get(8) };
            (0..ids.get::<u32>(0x18) as usize).map(|place| first.get(place * 8)).collect()
        };
        ANIMATIONS.with_borrow_mut(|animations| animations.keywords.push(ids));
    }
    extern "win64" fn clear(_: usize, _: u32) {
        ANIMATIONS.take();
    }
    extern "win64" fn share(_: usize, race: u32, other: u32) -> bool {
        ANIMATIONS.with_borrow_mut(|animations| animations.shared.push([race, other]));
        true
    }
    extern "win64" fn add(
        _: usize,
        race: u32,
        by: u32,
        role: &u32,
        _: usize,
        _: usize,
        is_first_person: bool,
        behavior: usize,
        folders: usize,
    ) -> bool {
        // SAFETY: a text, and a list of texts in pages.
        let (behavior, folders) = unsafe {
            let folders = GameForm { address: folders };
            let mut page = GameForm { address: folders.get(8) };
            let names = (0..folders.get::<u32>(0x38) as usize).map(|place| {
                if place != 0 && place % PAGE == 0 {
                    page = GameForm { address: page.get(PAGE * 8) };
                }
                raw_text(page.address + place % PAGE * 8)
            });
            (raw_text(behavior), names.collect())
        };
        let mut keywords =
            ANIMATIONS.with_borrow_mut(|animations| std::mem::take(&mut animations.keywords)).into_iter().map(|ids| {
                let ids = ids.into_iter().map(|id| FormId(id as u32).link());
                ids.collect()
            });
        let (keywords, target_keywords) = (keywords.next().unwrap(), keywords.next().unwrap());
        let set = AnimationSet { behavior, role: *role as u16, is_first_person, keywords, target_keywords, folders };
        ANIMATIONS.with_borrow_mut(|animations| animations.sets.push(([race, by], set)));
        true
    }

    let mut game = game();
    // SAFETY: the signatures are those of the original.
    unsafe {
        TEXT.get_or_init(|| game.function(0x1_401b_2e10));
        game.replace(0x1_4060_7ff0, add_keywords as *const c_void);
        game.replace(0x1_4003_0600, clear as *const c_void);
        game.replace(0x1_4003_0420, share as *const c_void);
        game.replace(0x1_4003_01e0, add as *const c_void);
    }
}

/// Compares what a tint can look like.
fn same_tint_choice(ours: &TintChoice, theirs: &GameForm) {
    assert_eq!(ours.title, text(theirs, 8));
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        same_conditions(&ours.conditions, &conditions(theirs, 0x10));
        assert_eq!((u32::from(ours.slot), ours.id, ours.flags), (theirs.get(0x18), theirs.get(0x1c), theirs.get(0x1e)));
        match &ours.look {
            TintFiles::Mask { file, mixing } => {
                assert_eq!((file.to_lowercase(), *mixing), (text(theirs, 0x20).to_lowercase(), theirs.get(0x28)));
            }
            TintFiles::Palette { file, first, colors } => {
                assert_eq!((file.to_lowercase(), *first), (text(theirs, 0x20).to_lowercase(), theirs.get(0x28)));
                let theirs = theirs.array::<(u64, u32, u32, u16)>(0x30);
                let ours =
                    colors.iter().map(|color| (raw(color.color), color.strength.to_bits(), color.mixing, color.id));
                assert_eq!(ours.collect::<Vec<_>>(), theirs);
            }
            TintFiles::Textures { files, mixing, strength } => {
                let their_files = [0x20, 0x28, 0x30].map(|offset| text(theirs, offset).to_lowercase());
                assert_eq!(files.each_ref().map(|file| file.to_lowercase()), their_files);
                assert_eq!([*mixing, strength.to_bits()], theirs.get::<[u32; 2]>(0x38));
            }
        }
    }
}

/// Compares heads with the `FaceRelatedData` at an address, or with none.
fn same_head(ours: &Head, address: usize) {
    if address == 0 {
        return assert_eq!(*ours, Head::default());
    }
    let theirs = GameForm { address };
    // SAFETY: the places and types are those of the original's classes. Lists that nothing is in can be missing.
    unsafe {
        let list = |offset| {
            let address = theirs.get::<usize>(offset);
            if address == 0 { Vec::new() } else { GameForm { address }.array::<u64>(0) }
        };
        let raw_links = |links: Vec<FormId>| links.into_iter().map(|id| u64::from(id.0)).collect::<Vec<_>>();
        assert_eq!(raw_links(ours.faces.iter().map(|link| link.id).collect()), list(8));
        assert_eq!(raw_links(ours.presets.iter().map(|link| link.id).collect()), list(0x18));
        assert_eq!(raw_links(ours.hair_colors.iter().map(|link| link.id).collect()), list(0x20));
        assert_eq!(raw_links(ours.parts.iter().map(|link| link.id).collect()), list(0x30));
        assert_eq!([raw(ours.face), raw(ours.hair_color)], [theirs.get::<u64>(0x10), theirs.get(0x28)]);
        assert_eq!(ours.neck_scales.map(f32::to_bits), theirs.get::<[u32; 3]>(0x50));
        assert_eq!(ours.wrinkles.to_lowercase(), text(&theirs, 0x60).to_lowercase());

        let groups = list(0);
        assert_eq!(ours.tints.len(), groups.len());
        for (ours, group) in ours.tints.iter().zip(groups) {
            let theirs = GameForm { address: group as usize };
            assert_eq!((&ours.title, ours.place), (&text(&theirs, 0), theirs.get(0xc)));
            let choices = theirs.array::<usize>(0x10);
            assert_eq!(ours.choices.len(), choices.len());
            ours.choices.iter().zip(choices).for_each(|(ours, address)| same_tint_choice(ours, &GameForm { address }));
        }
        let groups = list(0x38);
        assert_eq!(ours.shapes.len(), groups.len());
        for (ours, group) in ours.shapes.iter().zip(groups) {
            let theirs = GameForm { address: group as usize };
            assert_eq!(ours.name.to_lowercase(), text(&theirs, 0).to_lowercase());
            assert_eq!((&ours.sliders, ours.mask), (&theirs.array(0x20), theirs.get(0x38)));
            let choices = GameForm { address: theirs.get(8) };
            assert_eq!(ours.choices.len(), theirs.get::<u32>(0x18) as usize);
            for (place, ours) in ours.choices.iter().enumerate() {
                let theirs = GameForm { address: choices.address + place * 0x20 };
                assert_eq!(ours.title, text(&theirs, 0));
                assert_eq!(ours.shape.to_lowercase(), text(&theirs, 8).to_lowercase());
                assert_eq!((raw(ours.textures), ours.is_playable), (theirs.get(0x10), theirs.get(0x18)));
                assert_eq!(ours.id, theirs.get::<u32>(0x1c));
            }
        }
        let regions = list(0x40).into_iter().map(|address| GameForm { address: address as usize });
        let regions: Vec<_> =
            regions.map(|region| FaceRegion { id: region.get(0x88), title: text(&region, 0x28) }).collect();
        assert_eq!(ours.regions, regions);
    }
}

/// Compares animations with what the game did with them last.
fn same_animations(ours: &Animations, theirs: &GameForm) {
    // SAFETY: all forms have their number there.
    let id: u32 = unsafe { theirs.get(0x14) };
    let mut game = ANIMATIONS.take();
    // Nothing to share with is nothing.
    game.shared.retain(|[_, other]| *other != 0);
    // The game reads this as a number of the first plugin.
    let shared = ours.shared_with.map(|race| race.id.0 & 0xff_ffff);
    assert_eq!(shared.map(|other| [id, other]).into_iter().collect::<Vec<_>>(), game.shared);
    let owner = if ours.are_for_other { shared.unwrap_or(0) } else { id };
    let lower = |mut set: AnimationSet| {
        set.behavior.make_ascii_lowercase();
        set.folders.iter_mut().for_each(|folder| folder.make_ascii_lowercase());
        set
    };
    let ours: Vec<_> = ours.sets.iter().map(|set| ([owner, id], lower(set.clone()))).collect();
    assert_eq!(ours, game.sets.into_iter().map(|(races, set)| (races, lower(set))).collect::<Vec<_>>());
}

fn same_race(ours: &Form<Race>, theirs: &GameForm) {
    const CHATTER_TIMES: usize = 0x1_4371_5fc0;

    let data = &ours.data;
    same_sound_tags(ours, theirs, 0x380);
    assert_eq!(shown(&data.title), text(theirs, 0x28));
    same_keywords(&data.keywords, theirs, 0x78);
    same_properties(&data.properties, theirs, 0xb0);
    same_places(&data.attach_points, ATTACH_POINT, theirs, 0x390);
    for sex in 0..2 {
        same_path(&data.skeletons[sex], theirs, 0xc8 + sex * 0x30);
        same_path(&data.face_skeletons[sex], theirs, 0x128 + sex * 0x30);
        same_model(&data.bodies[sex], theirs, 0x288 + sex * 0x30);
        same_model(&data.behaviors[sex], theirs, 0x2e8 + sex * 0x30);
        same_path(&data.hair_colors[sex], theirs, 0x6c0 + sex * 0x10);
    }
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!(data.description.is_some(), theirs.get::<u32>(0x3c) != 0);
        same_attacks(&data.attacks, theirs.get(0xa0));
        let spells = GameForm { address: theirs.get(0x50) };
        let spells: Vec<u64> = if spells.address == 0 {
            Vec::new()
        } else {
            let list = GameForm { address: spells.get(0) };
            (0..spells.get::<u32>(0x18) as usize).map(|place| list.get(place * 8)).collect()
        };
        assert_eq!(raw_all(&data.spells), spells);
        assert_eq!((raw(data.skin), data.body_parts), (theirs.get(0x60), theirs.get(0x70)));
        same_race_numbers(&data.numbers, theirs);

        assert_eq!(data.face_limits.map(f32::to_bits), theirs.get::<[u32; 2]>(0x280));
        assert_eq!(data.voices.map(raw), theirs.get::<[u64; 2]>(0x368));
        assert_eq!(raw(data.body_part_data), theirs.get::<u64>(0x378));
        let blood = [raw(data.blood), raw(data.lost_limb), raw(data.meat_cap), raw(data.meat_collar)];
        assert_eq!(blood, theirs.get::<[u64; 4]>(0x3a8));
        assert_eq!([raw(data.open_sound), raw(data.close_sound)], theirs.get::<[u64; 2]>(0x3c8));
        for (place, name) in data.part_names.iter().enumerate() {
            assert_eq!(name.to_lowercase(), text(theirs, 0x3d8 + place * 8).to_lowercase());
        }
        assert_eq!(data.part_values.map(raw), theirs.get::<[u64; 32]>(0x4d8));
        let slots = GameForm { address: theirs.get(0x5d8) };
        assert_eq!(data.slots.len(), theirs.get::<u32>(0x5e8) as usize);
        for (place, (slot, bone)) in data.slots.iter().enumerate() {
            assert_eq!(raw(*slot), slots.get::<u64>(place * 16));
            assert_eq!(bone.to_lowercase(), text(&slots, place * 16 + 8).to_lowercase());
        }
        assert_eq!((data.usable_weapons, raw(data.unarmed)), (theirs.get(0x5f0), theirs.get(0x5f8)));
        let races = [raw(data.face_race), raw(data.armor_race), raw(data.dialogue)];
        assert_eq!(races, theirs.get::<[u64; 3]>(0x600));
        let speeds: Vec<_> = data
            .speeds
            .iter()
            .map(|(kind, speeds)| (raw(*kind), speeds.map(|speeds| speeds.map(f32::to_bits))))
            .collect();
        assert_eq!(speeds, theirs.array::<(u64, [[u32; 4]; 7])>(0x618));
        let phonemes = GameForm { address: theirs.get(0x630) };
        let phonemes = (0..theirs.get::<u32>(0x640) as usize).map(|place| text(&phonemes, place * 8).to_lowercase());
        assert_eq!(
            data.phonemes.iter().map(|name| name.to_lowercase()).collect::<Vec<_>>(),
            phonemes.collect::<Vec<_>>()
        );
        let mut sliders: Vec<_> = map_entries(theirs.address + 0x648, 0x10)
            .into_iter()
            .map(|entry| {
                let slider = GameForm { address: entry.get(8) };
                assert_eq!(entry.get::<u32>(0), slider.get::<u32>(0x10));
                (entry.get::<u32>(0), [text(&slider, 0), text(&slider, 8)].map(|name| name.to_lowercase()))
            })
            .collect();
        sliders.sort_unstable();
        let mut our_sliders: Vec<_> =
            data.sliders.iter().map(|(id, names)| (*id, names.each_ref().map(|name| name.to_lowercase()))).collect();
        our_sliders.sort_unstable();
        assert_eq!(our_sliders, sliders);
        assert_eq!(data.movements.map(raw), theirs.get::<[u64; 4]>(0x678));

        for sex in 0..2 {
            same_head(&data.heads[sex], theirs.get(0x698 + sex * 8));
            let shapes = &data.body_shapes[sex];
            let address: usize = theirs.get(0x6a8 + sex * 8);
            if address == 0 {
                assert_eq!(*shapes, BodyShapes::default());
                continue;
            }
            let [scales, limits] = [0, 0x30].map(|map| map_entries(address + map, 0x10));
            let value = |entry: &GameForm| GameForm { address: entry.get(8) };
            let scales = scales.iter().map(|entry| (text(entry, 0), value(entry).get::<[[u32; 3]; 3]>(0)));
            let limits = limits.iter().map(|entry| (text(entry, 0), value(entry).get::<[u32; 4]>(0)));
            let ours =
                shapes.scales.iter().map(|(bone, value)| (bone.clone(), value.map(|part| part.map(f32::to_bits))));
            assert_eq!(sorted(ours), sorted(scales));
            let ours = shapes.limits.iter().map(|(bone, value)| (bone.clone(), value.map(f32::to_bits)));
            assert_eq!(sorted(ours), sorted(limits));
        }
        let times = map_entries(CHATTER_TIMES, 0x10).into_iter().find(|entry| entry.get::<usize>(0) == theirs.address);
        let times = times.map_or([0; 2], |entry| entry.get::<[u32; 2]>(8));
        assert_eq!(data.chatter_times.map(|time| (time + 0.0).to_bits()), times);
    }
    same_animations(&data.animations, theirs);
}

/// Compares the numbers of a race.
fn same_race_numbers(ours: &RaceNumbers, theirs: &GameForm) {
    let theirs = GameForm { address: theirs.address + 0x180 };
    let bits = |numbers: [f32; 3]| numbers.map(f32::to_bits);
    // SAFETY: the places and types are those of `RACE_DATA`.
    unsafe {
        assert_eq!((ours.heights.map(f32::to_bits), ours.weights.map(bits)), (theirs.get(0), theirs.get(8)));
        let [acceleration, deceleration] = [ours.acceleration, ours.deceleration].map(f32::to_bits);
        let [head, hair, beard, shield, body] =
            [ours.head, ours.hair, ours.beard, ours.shield, ours.body].map(i32::cast_unsigned);
        let mut numbers = vec![ours.flags, acceleration, deceleration, ours.size, head, hair, beard];
        numbers.extend([ours.injured_health.to_bits(), shield, body]);
        let turns = [ours.aim_tolerance, ours.flight_radius, ours.turn_acceleration, ours.turn_tolerance];
        numbers.extend(turns.map(f32::to_bits));
        numbers.push(ours.more_flags);
        numbers.extend([ours.mount_offset, ours.dismount_offset, ours.mount_camera_offset].map(bits).as_flattened());
        numbers.push(ours.pip_boy.cast_unsigned());
        assert_eq!(numbers, theirs.get::<[u32; 25]>(0x20));
        assert_eq!(ours.experience, theirs.get::<i16>(0x84));
        for (ours, offset) in [(&ours.crippled, 0x88), (&ours.dismembered, 0xa8), (&ours.exploded, 0xc8)] {
            let links = [raw(ours.explosion), raw(ours.debris), raw(ours.impacts)];
            assert_eq!(links, theirs.get::<[u64; 3]>(offset));
            assert_eq!(ours.debris_scale.to_bits(), theirs.get::<u32>(offset + 0x18));
            assert_eq!([ours.debris_count, ours.decal_count], theirs.get::<[u8; 2]>(offset + 0x1c));
        }
        assert_eq!(raw(ours.part_explosion), theirs.get::<u64>(0xe8));
        assert_eq!([ours.highest_pitch, ours.highest_roll].map(f32::to_bits), theirs.get::<[u32; 2]>(0xf0));
    }
}

fn few_bytes(random: &mut Random) -> [u8; 4] {
    random.below(5).to_le_bytes()
}

fn any_bytes(random: &mut Random, count: usize) -> Vec<u8> {
    (0..count).map(|_| random.below(256) as u8).collect()
}

fn any_name(random: &mut Random) -> &'static [u8] {
    [&b"First\0"[..], b"FIRST\0", b"Second\0", b"Third\0"][random.below(4) as usize]
}

/// A made-up group of tints.
fn any_tints(version: u16, random: &mut Random, add: &mut impl FnMut(&[u8; 4], &[u8])) {
    add(b"TTGP", any_name(random));
    for _ in 0..random.below(4) {
        let slot = random.below(24) as u16;
        add(b"TETI", &[slot.to_le_bytes(), [7, random.below(3) as u8]].concat());
        add(b"TTGP", any_name(random));
        add(b"TTEF", &any_bytes(random, 2));
        let files = if slot < 21 { 1 } else { 3 };
        (0..files).for_each(|_| add(b"TTET", any_name(random)));
        if (7..21).contains(&slot) {
            let size = if version < 0x6e { 10 } else { 14 };
            let colors = (0..random.below(4)).flat_map(|_| any_bytes(random, size)).collect::<Vec<_>>();
            add(b"TTEC", &colors);
        } else if random.below(2) == 0 {
            add(b"TTEB", &random.below(7).to_le_bytes());
        }
        if slot >= 7 && random.below(2) == 0 {
            add(b"TTED", &few_bytes(random));
        }
    }
    let place = few_bytes(random);
    add(b"TTGE", if random.below(4) == 0 { &[] } else { &place });
}

/// Parts of a made-up race, with things that are there twice, in any order.
fn any_race(version: u16, random: &mut Random) -> Vec<u8> {
    let mut has_limits = false;
    let mut data = Vec::new();
    let mut add = |tag: &[u8; 4], value: &[u8]| data.extend(field(Tag(*tag), value));

    for _ in 0..random.below(30) {
        match random.below(23) {
            0 => add([b"MNAM", b"FNAM"][random.below(2) as usize], &[]),
            1 => add([b"NAM0", b"NAM1", b"NAM3", b"NAM6"][random.below(4) as usize], &[]),
            2 => {
                add(b"HEAD", &few_bytes(random));
                add(b"MODL", any_name(random));
            }
            3 => add(
                [b"INAM", b"JNAM", b"HCLF"][random.below(3) as usize],
                &[few_bytes(random), few_bytes(random)].concat(),
            ),
            4 => {
                let tags = [b"FTSM", b"FTSF", b"DFTM", b"DFTF", b"AHCM", b"AHCF", b"RPRM", b"RPRF"];
                add(tags[random.below(8) as usize], &few_bytes(random));
            }
            5 => {
                let sex = random.below(2).to_le_bytes();
                add(b"XNAM", &[few_bytes(random), few_bytes(random), sex].concat());
            }
            6 => {
                add(b"QNAM", &few_bytes(random));
                add(b"ZNAM", any_name(random));
            }
            7 => {
                let size = [4, 8, 12][random.below(3) as usize];
                add(b"VTCK", &few_bytes(random).repeat(size / 4));
            }
            8 => {
                add(b"MTYP", &few_bytes(random));
                let numbers: Vec<_> = (0..28).flat_map(|_| (random.below(100) as f32).to_le_bytes()).collect();
                add(b"SPED", &numbers[..crate::size_in_version(Tag(*b"MOVT"), Tag(*b"SPED"), version, 0).unwrap()]);
            }
            9 => add([b"NAM7", b"NAM8", b"RNAM", b"SNMV", b"QSTI"][random.below(5) as usize], &few_bytes(random)),
            10 => add(b"HLTX", any_name(random)),
            11 => {
                add(b"MPGN", any_name(random));
                add(b"MPGS", &any_bytes(random, 8));
            }
            12 => {
                add(b"MPPI", &few_bytes(random));
                add(b"MPPN", any_name(random));
                add(b"MPPM", any_name(random));
                add(b"MPPT", &few_bytes(random));
                if random.below(2) == 0 {
                    add(b"MPPF", &any_bytes(random, 1));
                }
            }
            13 => add(b"MPPK", &any_bytes(random, 2)),
            14 => {
                add(b"MSID", &few_bytes(random));
                add(b"MSM1", any_name(random));
            }
            15 => {
                add(b"FMRI", &few_bytes(random));
                add(b"FMRN", any_name(random));
            }
            16 => {
                has_limits = random.below(2) == 1;
                add(if has_limits { b"BMMP" } else { b"BSMP" }, &random.below(2).to_le_bytes());
            }
            17 => {
                add(b"BSMB", any_name(random));
                add(b"BSMS", &any_bytes(random, if has_limits { 16 } else { 36 }));
            }
            18 => add([b"PTOP", b"NTOP"][random.below(2) as usize], &(random.below(3) as f32).to_le_bytes()),
            19 => {
                add([b"SRAC", b"SADD"][random.below(2) as usize], &few_bytes(random));
            }
            20 => {
                (0..random.below(3)).for_each(|_| add(b"SAKD", &few_bytes(random)));
                (0..random.below(3)).for_each(|_| add(b"STKD", &few_bytes(random)));
                add(b"SGNM", any_name(random));
                // More than fit into a page.
                (0..random.below(40)).for_each(|_| add(b"SAPT", any_name(random)));
                add(b"SRAF", &[random.below(9) as u8, 0, random.below(4) as u8, 0]);
            }
            21 => {
                let mut numbers = any_bytes(random, 220);
                numbers.truncate(crate::size_in_version(Race::TAG, Tag(*b"DATA"), version, 0).unwrap());
                add(b"DATA", &numbers);
                add(b"ANAM", [&b"Meshes\\body.nif\0"[..], b".nif\0", b"a\0"][random.below(3) as usize]);
            }
            _ => any_tints(version, random, &mut add),
        }
    }
    data
}

#[test]
#[ignore = "needs the game's executable and files"]
fn races_mean_the_same() {
    make_labels();
    watch_animations();
    // Texts, counts of what follows, and numbers for which only some values are allowed.
    let texts: Vec<_> = [
        &b"FULLDESCKSIZKWDAANAMMODTMODLATKEATKTNAMEZNAMPHTNSGNMSAPTMPGNMPPMMPPNMSM0MSM1FMRNTETITTGP"[..],
        b"TTETBSMPBMMPBSMBHNAMHLTXWMAPSPCTAPPRMPPCCTDA",
    ]
    .concat()
    .as_chunks::<4>()
    .0
    .to_vec();
    compare(&texts.iter().collect::<Vec<_>>(), &[], false, same_race);

    let mut random = Random::new(1);
    let least = field(Tag(*b"PRPS"), &[0; 8]);
    let old = game().load_form(Race::TAG, 131, &least);
    let mut ours = read::<Race>(131, &least, None);
    same_race(&ours, &old);
    for round in 0..3000 {
        let version = [0x4e, 109, 110, 124, 131][round % 5];
        let data = [&least[..], &any_race(version, &mut random)].concat();
        let theirs = game().load_form(Race::TAG, version, &data);
        same_race(&read(version, &data, None), &theirs);
        ours = read(version, &data, Some(&ours));
        game().load_form_again(&old, Race::TAG, version, &data);
        same_race(&ours, &old);
    }
}
