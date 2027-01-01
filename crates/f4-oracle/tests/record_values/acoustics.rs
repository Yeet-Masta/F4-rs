//! How places sound: echoes, effects and snapshots.

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Form,
    acoustics::{AcousticSpace, EffectChain, Reverb, SoundEffect, SoundSnapshot},
};
use f4_oracle::records::GameForm;

use crate::{Special, compare, compare_one, field, map_entries, raw};

pub const SPECIAL: Special = Special { least, ..Special::NONE };

fn least(tag: Tag) -> Vec<u8> {
    match &tag.0 {
        // It refuses to read an echo without its numbers.
        b"REVB" => field(Tag(*b"DATA"), &[0; 14]),
        _ => Vec::new(),
    }
}

fn same_snapshot(ours: &Form<SoundSnapshot>, theirs: &GameForm) {
    // SAFETY: the places and types are those of the original's classes.
    let (mut volumes, priority): (Vec<(u64, u32)>, u8) = unsafe {
        let entries = map_entries(theirs.address + 0x20, 0x10);
        (entries.iter().map(|entry| (entry.get(0), entry.get(8))).collect(), theirs.get(0x50))
    };
    volumes.sort_unstable();
    let ours_with_bits = ours.data.volumes.iter().map(|&(category, volume)| (raw(category), volume.to_bits()));
    let mut our_volumes: Vec<_> = ours_with_bits.collect();
    our_volumes.sort_unstable();
    assert_eq!((our_volumes, ours.data.priority), (volumes, priority));
}

fn same_reverb(ours: &Form<Reverb>, theirs: &GameForm) {
    let ours = &ours.data;
    let loudness = [ours.filter, ours.high_filter, ours.reflections, ours.reverb];
    let others = [ours.high_decay, ours.reflection_delay, ours.reverb_delay, ours.diffusion, ours.density];
    // SAFETY: the places and types are those of `BGSReverbParameters`.
    unsafe {
        assert_eq!(([ours.decay_time, ours.high_frequency], ours.kind), (theirs.get(0x28), theirs.get(0x38)));
        assert_eq!((loudness, others), (theirs.get(0x2c), theirs.get(0x30)));
    }
}

fn same_effects(ours: &Form<EffectChain>, theirs: &GameForm) {
    // SAFETY: the places and types are those of the original's classes. All effects take as much memory.
    let theirs: Vec<(usize, [u32; 4])> = unsafe {
        let effects = theirs.array::<usize>(0x28).into_iter().map(|address| GameForm { address });
        effects.map(|effect| (effect.get(0), effect.get(8))).collect()
    };
    assert_eq!(ours.data.effects.len(), theirs.len());
    for (ours, (class, numbers)) in ours.data.effects.iter().zip(theirs) {
        // The addresses are those of the classes' virtual functions.
        match *ours {
            SoundEffect::Overdrive { gain_before, gain_after, low_threshold, high_threshold } => {
                let ours = [gain_before, gain_after, low_threshold, high_threshold];
                assert_eq!((0x1_42e0_93d8, ours.map(f32::to_bits)), (class, numbers));
            }
            SoundEffect::Filter { frequency, sharpness, mode } => {
                let ours = [frequency.to_bits(), sharpness.to_bits(), mode];
                assert_eq!((0x1_42e0_9428, &ours[..]), (class, &numbers[..3]));
            }
            SoundEffect::Delay { wet, feedback, delay } => {
                assert_eq!((0x1_42e0_9478, &[wet.to_bits(), feedback.to_bits(), delay][..]), (class, &numbers[..3]));
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn acoustics_mean_the_same() {
    // For a field that is too short, the original takes what is behind it in memory.
    compare::<SoundSnapshot>(&[], &[], false, same_snapshot);
    compare::<Reverb>(&[], &[], false, same_reverb);
    compare::<AcousticSpace>(&[], &[], true, |ours, theirs| {
        let AcousticSpace { sound, region, reverb, weather_attenuation, is_interior } = &ours.data;
        // SAFETY: the places and types are those of `BGSAcousticSpace`.
        unsafe {
            assert_eq!([raw(*sound), raw(*region), raw(*reverb)], theirs.get::<[u64; 3]>(0x68));
            assert_eq!((*weather_attenuation, *is_interior), (theirs.get(0x80), theirs.get::<u8>(0x82) != 0));
        }
    });
    compare::<EffectChain>(&[b"KNAM"], &[], false, same_effects);

    let mut random = Random::new(1);
    for _ in 0..2000 {
        let mut data = Vec::new();
        for _ in 0..random.below(6) {
            let kinds = [0x8648_04be_u32, 0xef57_5f7f, 0x1883_7b4f, 5];
            if random.below(5) > 0 {
                data.extend(field(Tag(*b"KNAM"), &kinds[random.below(4) as usize].to_le_bytes()));
            }
            let size = [16, 20, 12, 24][random.below(4) as usize % (1 + random.below(4) as usize)];
            let mut value: Vec<u8> = (0..size / 4).flat_map(|_| random.number().to_le_bytes()).collect();
            value[..4].copy_from_slice(&u32::from(random.below(8) > 0).to_le_bytes());
            data.extend(field(Tag(*b"DNAM"), &value));
        }
        compare_one(131, &data, same_effects);

        // The same categories more than once, and numbers at the borders.
        let mut data = Vec::new();
        for _ in 0..random.below(6) {
            let number = random.number();
            data.extend(field(Tag(*b"CNAM"), &[random.below(4).to_le_bytes(), number.to_le_bytes()].concat()));
        }
        compare_one(131, &data, same_snapshot);
        let times = [0_u16, 19, 20, 21, 99, 100, 101, 19_999, 20_000, 20_001, 65_535];
        let mut data: Vec<u8> = (0..14).map(|_| random.below(256) as u8).collect();
        for place in [0, 2] {
            data[place..place + 2].copy_from_slice(&times[random.below(11) as usize].to_le_bytes());
        }
        let data = field(Tag(*b"DATA"), &data);
        compare_one(131, &data, same_reverb);
    }
}
