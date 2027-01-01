//! Sounds, their categories and outputs, placed sounds and mappings of sounds.

use f4_core::crc::crc32;
use f4_formats::{archive::PathHash, plugin::Tag};
use f4_forms::{
    Form, FormType,
    dialogue::DialogueBranch,
    sound::{AutomaticSound, PlacedSound, Sound, SoundCategory, SoundKind, SoundMapping, SoundOutput, SoundTags},
};
use f4_oracle::{game::game, records::GameForm};
use f4_platform::files::in_folder;

use crate::{
    Special, compare,
    conditions::{conditions, same_conditions},
    field, map_entries, raw, raw_all, read, shown, sorted, text,
};

pub const SPECIAL: Special = Special { size_in_version, ..Special::NONE };

fn size_in_version(record: Tag, field: Tag, version: u16, _: usize) -> Option<usize> {
    let has = |since, size| if version >= since { size } else { 0 };
    match (&record.0, &field.0) {
        (b"SOUN", b"REPT") => Some(8 + has(113, 1)),
        _ => None,
    }
}

/// Numbers that mean nothing count like that for silence.
pub fn sound_level(number: u32) -> u32 {
    if number < 5 { number } else { 2 }
}

/// The address of a file as the original keeps it.
pub fn hash(path: &str) -> [u32; 3] {
    let PathHash { file, extension, folder } = PathHash::new(path);
    [file, extension, folder]
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn sounds_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    let same_sound = |ours: &Form<Sound>, theirs: &GameForm| unsafe {
        let Sound { category, alternates, kind } = &ours.data;
        let theirs = GameForm { address: theirs.get(0x28) };
        if *kind == SoundKind::None {
            assert_eq!(theirs.address, 0);
            return;
        }
        assert_eq!((raw(*category), *alternates), (theirs.get(8), theirs.get(0x10)));
        match kind {
            SoundKind::None => unreachable!(),
            SoundKind::Files(ours) => {
                let files: Vec<_> = ours.files.iter().map(|file| hash(&in_folder(file, "sound\\"))).collect();
                assert_eq!(files, theirs.array::<[u32; 3]>(0x18));
                let playback = (ours.pitch, ours.pitch_variance, ours.priority, ours.attenuation_variance);
                assert_eq!(playback, (theirs.get(0x38), theirs.get(0x39), theirs.get(0x3a), theirs.get(0x3b)));
                assert_eq!((ours.attenuation, ours.flags), (theirs.get(0x3c), theirs.get(0x50)));
                assert_eq!(raw(ours.output), theirs.get::<u64>(0x48));
                let list = GameForm { address: theirs.get(0x40) };
                let theirs = if list.address == 0 { Vec::new() } else { conditions(&list, 0) };
                same_conditions(&ours.conditions, &theirs);
            }
            SoundKind::Together(ours) => {
                let mut ours: Vec<_> = ours.iter().map(|&sound| raw(Some(sound))).collect();
                ours.sort();
                let entries = GameForm { address: theirs.get(0x18 + 0x28) };
                let count = if entries.address == 0 { 0 } else { theirs.get::<u32>(0x18 + 0xc) as usize };
                let entries = (0..count).map(|entry| entries.get::<[u64; 2]>(entry * 16));
                let mut theirs: Vec<_> = entries.filter(|entry| entry[1] != 0).map(|entry| entry[0]).collect();
                theirs.sort();
                // The original also takes the number 0 for a sound.
                theirs.retain(|&sound| sound != 0);
                assert_eq!(ours, theirs);
            }
            SoundKind::Automatic(AutomaticSound { shot, rates, .. }) => {
                assert_eq!(raw(*shot), theirs.get::<u64>(0x18));
                let ours: Vec<_> =
                    rates.iter().map(|(rate, file)| (*rate, hash(&in_folder(file, "sound\\")))).collect();
                let theirs = theirs.array::<[u32; 4]>(0x20);
                let theirs: Vec<_> = theirs.iter().map(|&[rate, a, b, c]| (rate, [a, b, c])).collect();
                assert_eq!(ours, theirs);
            }
        }
    };
    // The kind stays.
    // The game makes room for as many events as `ITMC` says, however many that are.
    let texts = [b"CNAM", b"ANAM", b"FNAM", b"CTDA", b"CIS1", b"CIS2", b"ITMC"];
    compare(&texts, &[], false, same_sound);
    let kind = |name: &str| field(Tag(*b"CNAM"), &crc32(0, name.bytes()).to_le_bytes());
    let files = kind("BGSStandardSoundDef");
    // The original refuses to read a sound of another kind.
    let mut cases = vec![field(Tag(*b"GNAM"), &[1; 4])];
    // What each kind is without more fields, and with those of another.
    for name in ["BGSStandardSoundDef", "BGSCompoundSoundDef", "BGSAutoWeaponSoundDef"] {
        cases.push(kind(name));
        cases.push([kind(name), field(Tag(*b"SNAM"), &[7; 4]), field(Tag(*b"DNAM"), &[3; 4]), files.clone()].concat());
        cases.push([field(Tag(*b"GNAM"), &[9; 4]), kind(name), kind("Other")].concat());
    }
    // Each bit of the older field.
    cases.extend((0..32).map(|bit| [files.clone(), field(Tag(*b"FNAM"), &(1_u32 << bit | 3).to_le_bytes())].concat()));
    // The same sound twice, and none.
    let part = |number: u8| field(Tag(*b"DNAM"), &[number, 0, 0, 0]);
    cases.push([kind("BGSCompoundSoundDef"), part(3), part(5), part(3), part(0)].concat());
    // Rates without a file or a number, and fields that are not between their start and end.
    let rate = |number: u8| field(Tag(*b"INTV"), &[number, 0, 0, 0]);
    let [start, end] = [b"ITMS", b"ITME"].map(|tag| field(Tag(*tag), &[]));
    let file = |name: &[u8]| field(Tag(*b"FNAM"), name);
    let base = field(Tag(*b"BNAM"), &[6, 0, 0, 0]);
    cases.push(
        [
            [kind("BGSAutoWeaponSoundDef"), file(b"a.wav\0"), rate(1), base.clone()].concat(),
            [&start[..], &rate(2), &end].concat(),
            [&start[..], &file(b"b.wav\0"), &end].concat(),
            [&start[..], &file(b"c.wav\0"), &rate(3), &end, &rate(4), &file(b"d.wav\0")].concat(),
            [&start[..], &rate(0), &file(b"e.wav\0"), &end].concat(),
            [&start[..], &rate(5), &field(Tag(*b"BNAM"), &[8, 0, 0, 0]), &file(b"Data\\Sound\\f.wav\0"), &end].concat(),
        ]
        .concat(),
    );
    for data in &cases {
        let theirs = game().load_form(Sound::TAG, 131, data);
        same_sound(&read(131, data, None), &theirs);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn sound_categories_and_outputs_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    compare::<SoundCategory>(&[b"FULL"], &[b"CNAM", b"UNAM", b"SNAM"], true, |ours, theirs| unsafe {
        let data = &ours.data;
        assert_eq!(shown(&data.title), text(theirs, 0x28));
        assert_eq!([raw(data.parent), raw(data.slider)], theirs.get::<[u64; 2]>(0x38));
        assert_eq!(
            [data.compressed_volume.to_bits(), data.least_speed.to_bits()],
            [theirs.get::<u32>(0x54), theirs.get(0x5c)]
        );
        assert_eq!(data.flags, theirs.get::<u32>(0x60));
        assert_eq!([data.volume, data.default_slider], theirs.get::<[u16; 2]>(0x72));
    });

    compare::<SoundOutput>(&[], &[b"FNAM"], false, |ours, theirs| unsafe {
        let data = &ours.data;
        assert_eq!(data.flags | u32::from(data.reverb) << 24, theirs.get::<u32>(0x40));
        assert_eq!((data.mode, data.attenuation), (theirs.get(0x44), theirs.get(0x48)));
        assert_eq!(raw(data.effects), theirs.get::<u64>(0x38));
        let [distance, speakers] = theirs.get::<[usize; 2]>(0x28).map(|address| GameForm { address });
        assert_eq!((data.distance.is_none(), data.speakers.is_none()), (distance.address == 0, speakers.address == 0));
        if let Some(ours) = &data.distance {
            let numbers = [ours.fade_in, ours.fade_out].map(|two| two.map(f32::to_bits));
            assert_eq!(numbers, distance.get::<[[u32; 2]; 2]>(8));
            assert_eq!([ours.fade_in_curve, ours.fade_out_curve], distance.get::<[[u8; 4]; 2]>(0x18));
        }
        if let Some(ours) = data.speakers {
            assert_eq!(ours, speakers.get::<[[u8; 8]; 3]>(0));
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn placed_sounds_and_mappings_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    let same_placed = |ours: &Form<PlacedSound>, theirs: &GameForm| unsafe {
        let PlacedSound { sound, delays, can_overlap } = &ours.data;
        assert_eq!(raw(*sound), theirs.get::<u64>(0x68));
        assert_eq!((delays.map(f32::to_bits), *can_overlap), (theirs.get(0x70), theirs.get::<u8>(0x78) != 0));
    };
    compare::<PlacedSound>(&[], &[], true, same_placed);
    // Right before and after a change, with fields of the same length.
    for version in [112, 113] {
        let data = field(Tag(*b"REPT"), &[0, 0, 0x80, 0x3f, 0, 0, 0, 0x40, 1]);
        let theirs = game().load_form(PlacedSound::TAG, version, &data);
        same_placed(&read(version, &data, None), &theirs);
    }
    let same_mapping = |ours: &Form<SoundMapping>, theirs: &GameForm| unsafe {
        let data = &ours.data;
        let mut keywords: Vec<u64> =
            map_entries(theirs.address + 0x20, 8).into_iter().map(|entry| entry.get(0)).collect();
        keywords.sort_unstable();
        let mut our_keywords = raw_all(&data.keywords);
        our_keywords.sort_unstable();
        assert_eq!(our_keywords, keywords);
        let mut tails: Vec<(u32, u64)> =
            map_entries(theirs.address + 0x50, 0x10).into_iter().map(|entry| (entry.get(0), entry.get(8))).collect();
        tails.sort_unstable();
        let mut our_tails: Vec<_> = data.indoor_tails.iter().map(|&(kind, sound)| (kind, raw(sound))).collect();
        our_tails.sort_unstable();
        assert_eq!(our_tails, tails);
        let sounds = [raw(data.sound), raw(data.outdoor_tail), raw(data.vats_sound)];
        assert_eq!((sounds, data.vats_threshold.to_bits()), (theirs.get(0x80), theirs.get(0x98)));
    };
    compare::<SoundMapping>(&[], &[], true, same_mapping);
    let same_tags = |ours: &Form<SoundTags>, theirs: &GameForm| unsafe {
        let entries = map_entries(theirs.address + 0x20, 0x10);
        let theirs = entries.iter().map(|entry| (text(entry, 0), entry.get::<u64>(8)));
        assert_eq!(sorted(ours.data.sounds.iter().map(|(name, sound)| (name.clone(), raw(*sound)))), sorted(theirs));
    };
    compare::<SoundTags>(&[b"TNAM"], &[], false, same_tags);

    // Labels, kinds and names that are there twice.
    let part = |tag: &[u8; 4], numbers: &[u32], text: &[u8]| {
        field(Tag(*tag), &[numbers.iter().flat_map(|number| number.to_le_bytes()).collect(), text.to_vec()].concat())
    };
    let labels = [[5, 1], [6, 2], [5, 3], [0, 0], [6, 0]];
    let data =
        labels.map(|numbers| [part(b"KNAM", &numbers[..1], b""), part(b"RNAM", &numbers, b"")].concat()).concat();
    let theirs = game().load_form(SoundMapping::TAG, 131, &data);
    same_mapping(&read(131, &data, None), &theirs);
    let names =
        [(1, &b"SmallBark\0"[..]), (2, b"small\0"), (3, b"SMALLBARK\0"), (0, b"Small\0"), (4, b"\0"), (5, b"\0")];
    let data = names.map(|(sound, name)| part(b"TNAM", &[sound], name)).concat();
    let theirs = game().load_form(SoundTags::TAG, 131, &data);
    same_tags(&read(131, &data, None), &theirs);
    let branch = read::<DialogueBranch>(131, &part(b"QNAM", &[0x1234], b""), None);
    assert_eq!(raw(branch.data.quest), 0x1234);
}
