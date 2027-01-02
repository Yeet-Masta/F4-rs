//! Cells.

use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::c_void,
};

use f4_formats::plugin::Tag;
use f4_forms::{
    Form,
    cell::{Cell, CellKind},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare_one, compare_records, extra_data, field, found, lights::same_room_light, map_entries, raw, shown,
    text,
};

pub const SPECIAL: Special = Special::NONE;

fn same_extra_data_of_cell(data: &Cell, list: usize) {
    let extra = |kind| extra_data(list, kind);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let links: [(u8, u64); 9] = [
            (3, raw(data.water)),
            (7, raw(data.music)),
            (8, raw(data.sky_region)),
            (0x56, raw(data.image_space)),
            (0x70, raw(data.encounter_zone)),
            (0x76, raw(data.god_rays)),
            (0x7d, raw(data.acoustic_space)),
            (0xa3, raw(data.lock_list)),
            (0x89, raw(data.location)),
        ];
        for (kind, link) in links {
            assert_eq!(extra(kind).map_or(0, |extra| extra.get::<u64>(0x18)), link, "{kind:#x}");
        }
        assert_eq!(data.owner_rank, extra(0x23).map(|extra| extra.get(0x18)));
        // For old records, it already gave the owner the place of the plugin, which is the first one.
        let owner = data.owner.as_ref().map(|owner| {
            let id = owner.owner.map_or(0, found);
            (id, owner.reference, owner.is_no_crime)
        });
        let theirs =
            extra(0x21).map(|extra| (extra.get::<u32>(0x18) & 0xff_ffff, extra.get(0x20), extra.get::<u8>(0x24) != 0));
        assert_eq!(owner, theirs);
        let view = data.far_view.as_ref().map(|view| (raw(view.world), view.offset.to_array().map(f32::to_bits)));
        assert_eq!(view, extra(0xca).map(|extra| (extra.get(0x18), extra.get(0x20))));

        let mut regions = Vec::new();
        let mut next = extra(4).map_or(0, |extra| extra.get::<usize>(0x18) + 8);
        while next != 0 {
            let node = GameForm { address: next };
            regions.extend(Some(node.get::<u64>(0)).filter(|&region| region != 0));
            next = node.get(8);
        }
        // It already gave these the place of the plugin, which is the first one.
        let ours: Vec<_> = data.regions.iter().map(|&region| raw(Some(region)) & 0xff_ffff).collect();
        assert_eq!(ours, regions);

        let currents = extra(0xaa).map_or_else(Vec::new, |extra| {
            let array = GameForm { address: extra.get(0x20) };
            let list = GameForm { address: array.get(0) };
            (0..array.get::<u32>(0xc) as usize).map(|place| list.get::<[u32; 4]>(place * 16)).collect()
        });
        let ours: Vec<_> = data.currents.iter().map(|current| current.to_array().map(f32::to_bits)).collect();
        assert_eq!(ours, currents);

        // The number 0 is no object.
        let seen = extra(0x15).map_or_else(Vec::new, |extra| map_entries(extra.address + 0x18, 8));
        let seen: BTreeSet<u32> = seen.iter().map(|entry| entry.get(0)).filter(|&id| id != 0).collect();
        assert!(data.visibility.references.iter().map(|link| link.id.0).eq(seen));
        let combined = extra(0xc5);
        let entries = combined.as_ref().map_or_else(Vec::new, |extra| map_entries(extra.address + 0x18, 8));
        let theirs: BTreeMap<u32, u32> =
            entries.iter().map(|entry| (entry.get(0), entry.get(4))).filter(|&(id, _)| id != 0).collect();
        // It already gave these the place of the plugin, which is the first one.
        let ours = data.combined.references.iter().map(|(link, &mesh)| (found(*link), mesh));
        assert!(ours.filter(|&(id, _)| id != 0).collect::<BTreeMap<_, _>>() == theirs);
        assert_eq!(data.combined.meshes, combined.map_or_else(Vec::new, |extra| extra.array::<u32>(0x48)));
    }
}

fn same_cell(ours: &Form<Cell>, theirs: &GameForm) {
    let data = &ours.data;
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!(shown(&data.title), text(theirs, 0x28));
        assert_eq!((data.flags, data.water_height.to_bits()), (theirs.get(0x40), theirs.get(0x60)));
        assert_eq!([data.visibility.date, data.combined.date], theirs.get::<[u16; 2]>(0xec));
        assert_eq!(raw(data.lighting), theirs.get::<u64>(0xd8));
        let kind = GameForm { address: theirs.get(0x50) };
        match &data.kind {
            None => assert_eq!(kind.address, 0),
            Some(CellKind::Room(light)) => same_room_light(light, &kind, 0),
            Some(CellKind::Land(land)) => {
                assert_eq!((land.position, land.hidden_quarters), (kind.get(0), kind.get(0x24)));
                let west_south = land.position.map(|place| (place.wrapping_mul(4096) as f32).to_bits());
                assert_eq!(west_south, kind.get::<[u32; 2]>(0x1c));
                let heights = GameForm { address: kind.get(8) };
                assert_eq!(land.heights.is_some(), heights.address != 0);
                if let Some(ours) = &land.heights {
                    let steps: Vec<u8> = (0..ours.steps.len()).map(|place| heights.get(4 + place)).collect();
                    assert_eq!((ours.lowest.to_bits(), &ours.steps), (heights.get(0), &steps));
                    assert_eq!(ours.highest().to_bits(), kind.get::<u32>(0x18));
                }
                let bits = kind.get::<usize>(0x10);
                assert_eq!(land.visible_land.is_some(), bits != 0);
                if let Some(ours) = &land.visible_land {
                    let bits = GameForm { address: GameForm { address: bits }.get(0) };
                    let count = bits.get::<u32>(0x10);
                    let words = if count > 1 {
                        GameForm { address: bits.get(8) }
                    } else {
                        GameForm { address: bits.address + 8 }
                    };
                    let words: Vec<u32> = (0..count as usize).map(|place| words.get(place * 4)).collect();
                    assert!(ours.chunks(4).eq(words.iter().map(|word| word.to_le_bytes())), "{ours:?} {words:?}");
                }
            }
        }
        same_extra_data_of_cell(data, theirs.get(0x48));
        let other = Some(theirs.get::<u32>(0xe8)).filter(|&cell| cell != 0 && cell != u32::MAX);
        assert_eq!(data.visibility.cell.map(|cell| cell.id.0), other);
    }
}

/// Cells such as the files do not have.
fn unusual_cells() -> Vec<(u16, Vec<u8>)> {
    let part = |tag: &[u8; 4], value: &[u8]| field(Tag(*tag), value);
    let numbers = |tag: &[u8; 4], values: &[u32]| {
        field(Tag(*tag), &values.iter().flat_map(|value| value.to_le_bytes()).collect::<Vec<_>>())
    };
    let reals = |tag: &[u8; 4], values: &[f32]| {
        field(Tag(*tag), &values.iter().flat_map(|value| value.to_le_bytes()).collect::<Vec<_>>())
    };
    let current = |speed: &[f32]| reals(b"XWCU", &[speed, &vec![0.0; 12 - speed.len()]].concat());
    let light = |length: usize| part(b"XCLL", &(0..length as u8).collect::<Vec<_>>());
    let place = numbers(b"XCLC", &[-5_i32 as u32, 7, 0x1234_5678]);
    let mut cases = vec![
        // Without flags, and with some that change.
        (131, [light(136), place.clone(), numbers(b"LNAM", &[3])].concat()),
        (131, [part(b"DATA", &[0]), place.clone(), part(b"DATA", &[1, 0]), light(136)].concat()),
        (131, [part(b"DATA", &[0x40]), light(136), place.clone()].concat()),
        (131, [part(b"DATA", &[0x51, 0xff]), place.clone(), light(140), numbers(b"LNAM", &[3])].concat()),
        (131, [part(b"DATA", &[1]), light(92), numbers(b"TVDT", &[5])].concat()),
        (131, [part(b"DATA", &[1]), part(b"XCLL", &[0; 136])].concat()),
        // Heights and bits, also twice.
        (131, [part(b"DATA", &[2, 0]), part(b"MHDT", &[0, 0, 0x80, 0x3f, 1, 200, 3])].concat()),
        (131, [part(b"DATA", &[2, 0]), reals(b"MHDT", &[-9.5]), numbers(b"TVDT", &[1, 2, 3])].concat()),
        (131, [part(b"DATA", &[2, 0]), numbers(b"TVDT", &[1, 2, 3]), numbers(b"TVDT", &[4])].concat()),
        // Owners and ranks of old and new records.
        (0x53, [numbers(b"XOWN", &[7, 8, 9]), numbers(b"XRNK", &[4])].concat()),
        (
            0x53,
            [numbers(b"XOWN", &[7]), numbers(b"XOWN", &[0]), numbers(b"XRNK", &[4]), numbers(b"XRNK", &[u32::MAX])]
                .concat(),
        ),
        (0x54, [numbers(b"XOWN", &[0, 8, 0x100])].concat()),
        (0x54, [numbers(b"XOWN", &[7, 8, 0x102])].concat()),
        // Regions, of which some do not exist.
        (131, numbers(b"XCLR", &[7, 0, 9, 7])),
        (131, [numbers(b"XCLR", &[7]), part(b"XCLR", &[1, 0, 0, 0, 2])].concat()),
        // Currents, one of which is too slow, and none.
        (131, [numbers(b"XWCN", &[3]), current(&[0.0, 0.0009, 0.0, 0.0, -0.0009])].concat()),
        (131, [numbers(b"XWCN", &[3]), current(&[0.0, 0.0, 0.0, 0.0, -0.001])].concat()),
        (131, [numbers(b"XWCN", &[3]), current(&[0.0, 0.0, 0.0, 0.0, f32::NAN])].concat()),
        (131, [numbers(b"XWCN", &[3]), current(&[1.0]), current(&[2.0]), numbers(b"XCLW", &[0])].concat()),
        (131, [numbers(b"XWCN", &[0]), numbers(b"XCIM", &[5]), numbers(b"XCMO", &[5])].concat()),
        // Two worlds that are seen.
        (131, [numbers(b"XILW", &[5, 6, 7, 8]), numbers(b"XILW", &[9, 10, 11, 12])].concat()),
        // The other cell, and none.
        (131, [numbers(b"RVIS", &[5]), numbers(b"RVIS", &[u32::MAX])].concat()),
        // Meshes, before there were numbers of them for each object and after.
        (0x71, numbers(b"XCRI", &[2, 3, 100, 101, 7, 8, 9])),
        (0x72, numbers(b"XCRI", &[2, 4, 100, 101, 7, 100, 8, 101])),
        (0x72, numbers(b"XCRI", &[1, 2, 100, 7, 100, 8, 101, 9, 102])),
        (
            0x72,
            [numbers(b"XCRI", &[1, 4, 100, 7, 1, 7, 2]), numbers(b"XCRI", &[0, 2, 9, 3]), numbers(b"XPRI", &[4, 5, 4])]
                .concat(),
        ),
        (131, [numbers(b"XPRI", &[4, 5, 4]), numbers(b"XPRI", &[6]), part(b"XPRI", &[]), part(b"XCRI", &[])].concat()),
    ];
    for height in [0.4, 0.5, -0.4, -0.5, -1.7, 12.5, 1e9, -1e9, 2.2e9, -2.2e9, f32::MAX, f32::MIN, f32::NAN] {
        cases.push((131, reals(b"XCLW", &[height])));
    }
    cases
}

#[test]
#[ignore = "needs the game's executable and files"]
fn cells_mean_the_same() {
    // The game looks for regions among those that it has. This says that all exist, and that their number is where they
    // are.
    extern "win64" fn find_region(_: *mut c_void, id: u32) -> usize {
        id as usize
    }
    // SAFETY: the signature is that of the original.
    unsafe { game().replace(0x1_4029_26b0, find_region as *const c_void) };
    for (version, data) in unusual_cells() {
        compare_one(version, &data, same_cell);
    }
    let texts = [b"FULL", b"DATA", b"MHDT", b"XCRI", b"XWCN", b"XWCU"];
    compare_records::<Cell>(&texts, &[b"XRNK", b"XILL", b"XCIM", b"XGDR"], false, same_cell);
}
