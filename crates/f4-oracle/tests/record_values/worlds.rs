//! Worlds.

use std::collections::BTreeMap;

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Form, FormType,
    world::{CellLevels, LargeReference, World},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare_one, compare_records, field, load_part, map_entries, models::same_path, raw, read, shown, text,
};

pub const SPECIAL: Special = Special::NONE;

#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn same_world(ours: &Form<World>, theirs: &GameForm) {
    let ours = &ours.data;
    let number = |[x, y]: [i16; 2]| u32::from(x as u16) << 16 | u32::from(y as u16);
    assert_eq!(shown(&ours.title), text(theirs, 0x28));
    same_path(&ours.map_image, theirs, 0x38);
    same_path(&ours.tree_shadows, theirs, 0x240);
    same_path(&ours.water_environment, theirs, 0x250);
    // SAFETY, for all of these: the places and types are those of `TESWorldSpace` and its parts.
    unsafe {
        assert_eq!(raw(ours.climate), theirs.get::<u64>(0x80));
        assert_eq!((ours.flags, ours.parent_uses), (theirs.get(0x88), theirs.get(0x8a)));
        assert_eq!(ours.center, theirs.get::<[i16; 2]>(0x8e));
        let links = [raw(ours.parent), raw(ours.lighting), raw(ours.water), raw(ours.far_water)];
        assert_eq!(links, theirs.get::<[u64; 4]>(0x188));
        assert_eq!(ours.far_water_height.to_bits(), theirs.get::<u32>(0x1a8));
        let map = &ours.map;
        assert_eq!(map.size, theirs.get::<[u32; 2]>(0x1ac));
        assert_eq!([map.north_west, map.south_east], theirs.get::<[[i16; 2]; 2]>(0x1b4));
        let numbers = [map.scale, map.offset.x, map.offset.y, map.offset.z].map(f32::to_bits);
        assert_eq!(numbers, theirs.get::<[u32; 4]>(0x1bc));
        assert_eq!(raw(ours.music), theirs.get::<u64>(0x1d0));
        assert_eq!(ours.bounds.map(|place| place.map(f32::to_bits)), theirs.get::<[[u32; 2]; 2]>(0x1d8));
        let numbers = [ours.land_height, ours.water_height, ours.distance_change].map(f32::to_bits);
        assert_eq!(numbers, theirs.get::<[u32; 3]>(0x218));
        assert_eq!([raw(ours.encounter_zone), raw(ours.location)], theirs.get::<[u64; 2]>(0x228));

        let theirs_references = map_entries(theirs.address + 0x258, 0x10).into_iter().map(|entry| {
            let references = GameForm { address: entry.get(8) }.array::<[u32; 2]>(0);
            (entry.get::<u32>(0), references)
        });
        let ours_references = ours.large_references.iter().map(|(&cell, references)| {
            let entry = |it: &LargeReference| [raw(it.reference) as u32 & 0xff_ffff, number(it.cell)];
            (number(cell), references.iter().map(entry).collect::<Vec<_>>())
        });
        assert_eq!(ours_references.collect::<BTreeMap<_, _>>(), theirs_references.collect::<BTreeMap<_, _>>());

        let address: usize = theirs.get(0x2c0);
        assert_eq!(ours.levels.is_some(), address != 0);
        if let Some(CellLevels { first, size, levels }) = &ours.levels {
            assert_eq!((*first, *size), theirs.get::<([i8; 2], [u8; 2])>(0x2bc));
            let theirs = GameForm { address };
            assert!(levels.iter().enumerate().all(|(place, level)| theirs.get::<u8>(place) == *level));
        }
        assert_eq!(ours.max_heights.is_some(), theirs.get::<usize>(0x2c8) != 0);
    }
}

/// Compares how high the game says that the highest thing at a place is.
fn same_height(ours: &Form<World>, theirs: &GameForm, place: [f32; 2]) {
    const HEIGHT_AT: usize = 0x1_4049_7320;
    const CELL: f32 = 4096.0;

    let mut height = f32::NAN;
    // SAFETY: the signature is that of the original. A world without cells looks at its own heights only.
    let is_there = unsafe {
        let height_at =
            game().function::<unsafe extern "win64" fn(usize, *const [f32; 3], *mut f32) -> bool>(HEIGHT_AT);
        // For places below 0, the game takes the other half of the cell.
        let [x, y] = place
            .map(|place| if place < 0.0 { (place / CELL).floor().mul_add(2.0, 1.0) * CELL - place } else { place });
        height_at(theirs.address, &[x, y, 0.0], &mut height)
    };
    let found = ours.data.max_heights.as_ref().and_then(|heights| heights.at(place));
    // It also says that there is a height for cells that it does not know, but gives none.
    assert_eq!(found, Some(height).filter(|height| is_there && !height.is_nan()), "{place:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn worlds_mean_the_same() {
    // The setting `bDisableLargeRefs`, with which the game forgets the large references of a world. It is on by default.
    // SAFETY: a byte that only worlds use.
    unsafe { game().global::<u8>(0x1_436e_b258).write(0) };
    compare_records::<World>(
        &[b"FULL", b"RNAM", b"ICON", b"XWEM", b"WLEV", b"MHDT"],
        &[b"XEZN", b"LTMP"],
        false,
        same_world,
    );

    // With a parent or none, but without what it takes from that.
    for parent in [0, 7] {
        compare_one(131, &field(Tag(*b"WNAM"), &u32::to_le_bytes(parent)), same_world);
    }
    let mut random = Random::new(1);
    for _ in 0..2000 {
        let mut data = Vec::new();
        for _ in 0..random.below(6) {
            // Few cells and objects, so that they are often there again.
            let count = random.below(5);
            let mut value = vec![random.below(3), count];
            value.extend((0..(count + random.below(2)) * 2).map(|_| random.below(4)));
            data.extend(field(Tag(*b"RNAM"), &value.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>()));
            let place = [random.below(9), random.below(9)].map(|place| place as f32 - 4.0);
            let tag = [b"NAM0", b"NAM9"][random.below(2) as usize];
            data.extend(field(Tag(*tag), &place.map(f32::to_le_bytes).concat()));
            let [width, height] = [random.below(4), random.below(4)];
            let first = [random.below(9) as i16 - 4, random.below(9) as i16 - 4];
            let last = [first[0] + width as i16, first[1] + height as i16];
            let mut value = [first[0], first[1], last[0], last[1]].map(i16::to_le_bytes).concat();
            value.extend((0..(width + 1) * (height + 1) * 4).map(|_| random.below(256) as u8));
            data.extend(field(Tag(*b"MHDT"), &value));
            data.extend(field(Tag(*b"WLEV"), &[first[0] as u8, 2, width as u8, height as u8]));
            let count = (width * height).saturating_sub(random.below(3) / 2);
            data.extend(field(Tag(*b"WLEV"), &(0..count).map(|_| random.below(256) as u8).collect::<Vec<_>>()));
        }
        compare_one(131, &data, same_world);

        let (mut ours, theirs) = (read::<World>(131, &data, None), game().load_form(World::TAG, 131, &data));
        for _ in 0..9 {
            same_height(&ours, &theirs, [0, 1].map(|_| (random.below(80_000) as f32 - 40_000.0) * 0.7));
        }
        // A part of another record.
        let mut data = field(Tag(*b"WNAM"), &[1, 0, 0, 0]);
        for tag in [b"NAM0", b"NAM9"] {
            let place = [random.below(20), random.below(20)].map(|place| place as f32 - 10.0);
            data.extend(field(Tag(*tag), &place.map(f32::to_le_bytes).concat()));
        }
        ours = load_part(&ours, &theirs, 0x1_4049_1780, 131, &data);
        same_world(&ours, &theirs);
    }
}
