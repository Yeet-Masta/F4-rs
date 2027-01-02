//! Music.

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Form,
    music::{MusicFile, MusicTrack, MusicTrackKind, MusicType},
};
use f4_oracle::records::GameForm;
use f4_platform::files::in_folder;

use crate::{
    Special, compare, compare_one,
    conditions::{conditions, same_conditions},
    field, linked, raw, raw_all,
    sounds::hash,
};

pub const SPECIAL: Special = Special::NONE;

fn same_music_track(ours: &Form<MusicTrack>, theirs: &GameForm) {
    let ours = &ours.data;
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let theirs = GameForm { address: theirs.get(0x30) };
        if ours.kind == MusicTrackKind::None {
            return assert_eq!(theirs.address, 0);
        }
        let list = GameForm { address: theirs.get(0x10) };
        let found = if list.address == 0 { Vec::new() } else { conditions(&list, 0) };
        same_conditions(&ours.conditions.list, &found);
        match &ours.kind {
            MusicTrackKind::None => unreachable!(),
            MusicTrackKind::File(MusicFile { file, finale, cues, repeated }) => {
                let hashes =
                    [file, finale].map(|file| file.as_ref().map_or([0; 3], |file| hash(&in_folder(file, "music\\"))));
                assert_eq!(hashes, theirs.get::<[[u32; 3]; 2]>(0x18));
                assert_eq!(*cues, theirs.array::<f32>(0x30));
                let part = GameForm { address: theirs.get(0x58) };
                assert_eq!(repeated.is_some(), part.address != 0);
                if let Some(ours) = repeated {
                    assert_eq!([ours.begin.to_bits(), ours.end.to_bits(), ours.count], part.get::<[u32; 3]>(0));
                }
            }
            MusicTrackKind::Palette { layers, duration, fade_out } => {
                for (place, layer) in layers.iter().enumerate() {
                    let layer: Vec<_> = layer.iter().map(|track| raw(Some(*track))).collect();
                    // The original takes any other form for music, too.
                    let mut theirs = theirs.array::<u64>(0x18 + place * 0x18);
                    theirs.retain(|&track| !linked::is_linked() || track <= u32::MAX.into());
                    assert_eq!(layer, theirs);
                }
                assert_eq!([duration.to_bits(), fade_out.to_bits()], theirs.get::<[u32; 2]>(0x6c));
            }
            MusicTrackKind::Silence(duration) => assert_eq!(duration.to_bits(), theirs.get::<u32>(0x18)),
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn music_means_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    compare::<MusicType>(&[], &[], true, |ours, theirs| unsafe {
        let MusicType { flags, priority, ducking, fade, tracks } = &ours.data;
        assert_eq!((*flags, *priority), (theirs.get(0x28), theirs.get(0x2c)));
        assert_eq!((*ducking, fade.to_bits()), (theirs.get(0x2e), theirs.get(0x30)));
        assert_eq!(raw_all(tracks), theirs.array::<u64>(0x50));
    });
    let texts = [b"CNAM", b"ANAM", b"BNAM", b"CITC", b"CTDA", b"CIS1", b"CIS2", b"SNAM", b"FNAM"];
    compare::<MusicTrack>(&texts, &[], false, same_music_track);
    let conditions = |count: u32, values: &[u8]| {
        let conditions = values.iter().flat_map(|value| {
            let mut condition = [0; 32];
            condition[4] = *value;
            field(Tag(*b"CTDA"), &condition)
        });
        [field(Tag(*b"CITC"), &count.to_le_bytes()), conditions.collect()].concat()
    };
    let kind = field(Tag(*b"CNAM"), &0xa1a9_c4d5_u32.to_le_bytes());
    for lists in [
        conditions(2, &[1, 2]),
        // More than it says.
        conditions(1, &[1, 2]),
        conditions(0, &[1]),
        // Only the last list counts.
        [conditions(2, &[1, 2]), conditions(1, &[3])].concat(),
        conditions(1, &[1])[10..].to_vec(),
    ] {
        compare_one(131, &[kind.clone(), lists].concat(), same_music_track);
    }
    let mut random = Random::new(1);
    for _ in 0..3000 {
        let mut data = Vec::new();
        let kinds = [0x6ed7_e048_u32, 0x23f6_78c3, 0xa1a9_c4d5];
        data.extend(field(Tag(*b"CNAM"), &kinds[random.below(3) as usize].to_le_bytes()));
        for _ in 0..random.below(6) {
            let numbers: Vec<u8> = (0..random.below(6)).flat_map(|_| random.below(5).to_le_bytes()).collect();
            data.extend(match random.below(5) {
                // At most two borders between layers.
                0 => {
                    let layers: Vec<_> = (0..=random.below(3))
                        .map(|_| (0..random.below(3)).map(|_| 1 + random.below(9)).collect::<Vec<_>>())
                        .collect();
                    let tracks = layers.join(&0);
                    field(Tag(*b"SNAM"), &tracks.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>())
                }
                1 => field(Tag(*b"FNAM"), &numbers),
                2 => field(Tag(*b"LNAM"), &[random.below(9), 5, random.below(9)].map(u32::to_le_bytes).concat()),
                3 => field(Tag(*b"FLTV"), &random.below(9).to_le_bytes()),
                _ => field(Tag(*b"DNAM"), &random.below(9).to_le_bytes()),
            });
        }
        compare_one(131, &data, same_music_track);
    }
}
