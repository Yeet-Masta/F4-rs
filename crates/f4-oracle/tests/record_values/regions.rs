//! Regions.

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Form,
    region::{Region, RegionEntry, RegionEntryKind},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare_one, compare_records, field, list,
    models::same_path,
    raw, text,
    weather::{WEATHERS, make_weathers, same_weathers},
};

pub const SPECIAL: Special = Special::NONE;

#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn same_region(ours: &Form<Region>, theirs: &GameForm) {
    /// The functions that say whether an entry is of a kind, from 3 on.
    const IS_KIND: [usize; 5] = [0x1_4028_e260, 0x1_4028_e2a0, 0x1_4028_e2e0, 0x1_4028_e320, 0x1_4028_e360];

    let ours = &ours.data;
    // SAFETY, for all of these: the places and types are those of `TESRegion` and its parts, and the signature that of
    // the functions.
    unsafe {
        assert_eq!(raw(ours.world), theirs.get::<u64>(0x30));
        let numbers = [ours.distance_change, ours.occlusion_accuracy].map(f32::to_bits);
        assert_eq!(numbers, theirs.get::<[u32; 2]>(0x4c));
    }

    let areas = list(&GameForm { address: unsafe { theirs.get(0x28) } }, 0);
    let areas = areas.iter().map(|area| unsafe {
        let mut corners: Vec<[u32; 2]> = list(area, 0).iter().map(|corner| corner.get(0)).collect();
        corners.reverse();
        (corners, area.get::<u32>(0x2c))
    });
    let bits = |corner: &[f32; 2]| corner.map(f32::to_bits);
    let ours_areas = ours.areas.iter().map(|area| (area.corners.iter().map(bits).collect(), area.fade_distance));
    assert_eq!(ours_areas.collect::<Vec<_>>(), areas.collect::<Vec<_>>());

    let mut entries = list(&GameForm { address: unsafe { theirs.get(0x20) } }, 0);
    entries.reverse();
    assert_eq!(ours.entries.len(), entries.len());
    for (RegionEntry { is_override, priority, kind }, theirs) in ours.entries.iter().zip(&entries) {
        unsafe { assert_eq!((*is_override, *priority), (theirs.get::<u8>(8) != 0, theirs.get(0xa))) };
        let is_kind = |kind: usize| unsafe {
            game().function::<unsafe extern "win64" fn(usize, usize) -> usize>(IS_KIND[kind - 3])(0, theirs.address)
                != 0
        };
        match kind {
            RegionEntryKind::Weather(weathers) => {
                assert!(is_kind(3));
                same_weathers(weathers, theirs, 0x10);
            }
            RegionEntryKind::Map(name) => {
                assert!(is_kind(4));
                assert_eq!(*name, text(theirs, 0x10));
            }
            RegionEntryKind::Landscape(shadow) => {
                assert!(is_kind(5));
                same_path(&Some(shadow.clone()), &GameForm { address: unsafe { theirs.get(0x10) } }, 8);
            }
            RegionEntryKind::Grass => assert!(is_kind(6)),
            RegionEntryKind::Sound { music, sounds } => unsafe {
                assert!(is_kind(7));
                assert_eq!(raw(*music), theirs.get::<u64>(0x10));
                let ours = sounds.iter().map(|sound| (raw(sound.sound), [sound.flags, sound.chance.to_bits()]));
                let theirs = theirs.array::<usize>(0x18).into_iter().map(|address| GameForm { address });
                let theirs = theirs.map(|sound| (sound.get(0), sound.get(8)));
                assert_eq!(ours.collect::<Vec<_>>(), theirs.collect::<Vec<_>>());
            },
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn regions_mean_the_same() {
    make_weathers();
    compare_records::<Region>(&[b"RDMP", b"RDAT", b"RPLD"], &[], false, same_region);
    let mut random = Random::new(1);
    for _ in 0..4000 {
        let mut data = Vec::new();
        for _ in 0..random.below(3) {
            data.extend(field(Tag(*b"RPLI"), &random.below(9).to_le_bytes()));
            // Few places, so that borders often cross or touch.
            let corners = (0..random.below(7) * 2).map(|_| random.below(12) as f32 * 0.7);
            data.extend(field(Tag(*b"RPLD"), &corners.flat_map(f32::to_le_bytes).collect::<Vec<_>>()));
        }
        for _ in 0..random.below(4) {
            let kind = 2 + random.below(6);
            let head = [kind as u8, 0, 0, 0, random.below(3) as u8, random.below(120) as u8, 1, 2];
            data.extend(field(Tag(*b"RDAT"), &head));
            for _ in 0..random.below(3) {
                let number = random.below(500);
                let weather = [WEATHERS + random.below(300), random.below(4), WEATHERS + 256 + random.below(300)];
                data.extend(match random.below(4) {
                    0 => field(Tag(*b"RDMO"), &number.to_le_bytes()),
                    1 => field(Tag(*b"RDSA"), &[number, 1, 2, 3, number, 4].map(u32::to_le_bytes).concat()),
                    2 => field(Tag(*b"RDWT"), &weather.map(u32::to_le_bytes).concat()),
                    _ => field(Tag(*b"ICON"), b"Ground.dds\0"),
                });
            }
        }
        for tag in [b"WNAM", b"RLDM", b"ANAM", b"RCLR"] {
            if random.below(2) == 0 {
                data.extend(field(Tag(*tag), &random.below(100).to_le_bytes()));
            }
        }
        compare_one(131, &data, same_region);
    }
}
