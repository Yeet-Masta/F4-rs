//! Sounds and voices of the owner's `Data` folder, decoded.

use std::{
    collections::BTreeMap,
    env,
    io::{Read, Write},
    process::{Command, Stdio},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use f4_audio::{Samples, stated_length};
use f4_formats::{
    archive::{Archive, Entry},
    sound::{Coding, Sound},
    voice::Voice,
};
use f4_oracle::data::{check_archived, each, folder, path_of};

/// Archives that together have every [`Kind`] of sound that the game has.
const SAMPLED: [&str; 4] =
    ["Fallout4 - Sounds.ba2", "Fallout4 - Startup.ba2", "Fallout4 - Voices.ba2", "DLCNukaWorld - Voices_en.ba2"];

/// What makes sounds take another path through a decoder: how many bits the samples have if they are not
/// packed, channels, rate, and bytes per second.
type Kind = (Option<u16>, u16, u32, u32);

fn kind(sound: &Sound) -> Kind {
    let bits = match sound.coding {
        Coding::Plain(bits) => Some(bits),
        Coding::Packed(_) => None,
    };
    (bits, sound.channels, sound.rate, sound.bytes_per_second)
}

/// The sound in a file: all of it, or the second part of a spoken line.
fn sound_in<'a>(path: &str, contents: &'a [u8]) -> Result<&'a [u8], String> {
    if path.to_ascii_lowercase().ends_with(".fuz") {
        Ok(Voice::read(contents).map_err(|error| error.to_string())?.sound)
    } else {
        Ok(contents)
    }
}

/// Calls `check` with up to `count` sounds of each kind, spread over the sampled archives. Returns how many
/// there were of each.
fn sample(count: usize, check: impl Fn(&[u8]) -> Result<(), String> + Sync) -> BTreeMap<Kind, usize> {
    let archives = SAMPLED.map(|name| Archive::open(folder().join(name)).unwrap());
    let is_sound = |entry: &&Entry| {
        let path = path_of(entry).to_ascii_lowercase();
        [".xwm", ".wav", ".fuz"].iter().any(|end| path.ends_with(end))
    };
    let all: Vec<_> = archives
        .iter()
        .flat_map(|archive| archive.entries().iter().filter(is_sound).map(move |entry| (archive, entry)))
        .enumerate()
        .collect();
    let kinds: Mutex<BTreeMap<Kind, Vec<_>>> = Mutex::default();
    each(&all, |&(place, (archive, entry))| {
        let contents = archive.read(entry).map_err(|error| error.to_string())?;
        let sound = Sound::read(sound_in(path_of(entry), &contents)?).map_err(|error| error.to_string())?;
        kinds.lock().unwrap().entry(kind(&sound)).or_default().push((place, (archive, entry)));
        Ok(())
    });
    let mut chosen = Vec::new();
    let mut counts = BTreeMap::new();
    for (kind, mut files) in kinds.into_inner().unwrap() {
        // The threads are not always as fast as each other, and the same files have to be chosen each time.
        files.sort_by_key(|(place, _)| *place);
        let all = files.len();
        let some = (0..count.min(all)).map(|index| files[index * all / count.min(all)].1);
        counts.insert(kind, some.len());
        chosen.extend(some);
    }
    each(&chosen, |(archive, entry)| {
        let path = path_of(entry);
        let contents = archive.read(entry).map_err(|error| error.to_string())?;
        check(sound_in(path, &contents)?).map_err(|error| format!("{path}: {error}"))
    });
    counts
}

/// Decodes a sound with `ffmpeg`, which has to be installed. Gives the samples of all channels in turn.
fn with_ffmpeg(file: &[u8]) -> Vec<f32> {
    let mut ffmpeg = Command::new("ffmpeg")
        .args(["-loglevel", "quiet", "-i", "pipe:0", "-f", "f32le", "pipe:1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("this test compares with ffmpeg");
    let mut input = ffmpeg.stdin.take().unwrap();
    let mut output = Vec::new();
    thread::scope(|scope| {
        // It can stop reading before the end, as it does not need the parts behind the samples.
        scope.spawn(move || _ = input.write_all(file));
        ffmpeg.stdout.take().unwrap().read_to_end(&mut output).unwrap();
    });
    assert!(ffmpeg.wait().unwrap().success());
    output.as_chunks().0.iter().map(|&bytes| f32::from_le_bytes(bytes)).collect()
}

/// Whether a sound is among those that are decoded: one of 50, or all if `F4_ALL_SOUNDS` is set. There are more than
/// 170 hours of sound, which take many minutes.
fn is_chosen(path: &str) -> bool {
    const ONE_OF: u32 = 50;
    env::var_os("F4_ALL_SOUNDS").is_some() || path.bytes().map(u32::from).sum::<u32>().is_multiple_of(ONE_OF)
}

#[test]
#[ignore = "needs the game's files"]
fn every_sound_has_the_length_that_its_file_says() {
    for (extension, least) in [(".wav", 1_900), (".xwm", 6_900), (".fuz", 158_065)] {
        let count = check_archived(extension, |entry, contents| {
            if !is_chosen(path_of(entry)) {
                return Ok(());
            }
            let sound = Sound::read(sound_in(path_of(entry), &contents)?).map_err(|error| error.to_string())?;
            let samples = Samples::decode(&sound).map_err(|error| format!("{error:?}"))?;
            let lengths: Vec<_> = samples.channels().iter().map(Vec::len).collect();
            if lengths != vec![stated_length(&sound); sound.channels.into()] || samples.is_empty() {
                return Err(format!("{lengths:?} samples, not {}", stated_length(&sound)));
            }
            Ok(())
        });
        assert!(count >= least, "only {count} {extension}");
    }
}

/// Packs a sound again, so that `ffmpeg` decodes all its frames. Also says how many samples to compare.
///
/// `ffmpeg` decodes the last frame of a packet when it gets the next one, so that it never decodes the very last.
/// It also forgets that frame if no other starts in the next packet, which then only has the frame's end.
/// Here such a packet pretends that one starts in it, for which `ffmpeg` takes the unused bits, and a packet of
/// silence follows. More sound is left out, as it would come a frame late. `unpacked` has how many bytes of
/// 16-bit samples are ready after each packet.
fn for_ffmpeg(sound: &Sound, unpacked: &[u32]) -> (Vec<u8>, usize) {
    /// The first byte of a packet has its number, which `ffmpeg` ignores, and how many frames start in it.
    const FRAMES: u8 = 0xf;

    let block = usize::from(sound.block);
    let without_start = sound.data.chunks(block).position(|packet| packet[0] & FRAMES == 0);
    let last = without_start.unwrap_or(unpacked.len() - 1);
    let end = (last + 1) * block;
    let mut packets = sound.data[..end].to_vec();
    if let Some(index) = without_start {
        packets[index * block] |= 1;
    }
    // Two frames of zeros, which have no sound in any channel.
    packets.push(2);
    packets.resize(end + block, 0);

    let part = |name: &[u8; 4], content: &[u8]| [name, &(content.len() as u32).to_le_bytes(), content].concat();
    let format = [
        &0x161_u16.to_le_bytes()[..],
        &sound.channels.to_le_bytes(),
        &sound.rate.to_le_bytes(),
        &sound.bytes_per_second.to_le_bytes(),
        &sound.block.to_le_bytes(),
        &16_u16.to_le_bytes(),
        &0_u16.to_le_bytes(),
    ]
    .concat();
    let file = part(b"RIFF", &[b"XWMA", &*part(b"fmt ", &format), &part(b"data", &packets)].concat());
    (file, unpacked[last] as usize / 2 / usize::from(sound.channels))
}

/// Finds the largest difference between our samples and those of `ffmpeg`, which has all channels in turn.
fn largest_difference(ours: &Samples, theirs: &[f32]) -> (f32, usize) {
    let channels = ours.channels().len();
    let differences = ours.channels().iter().enumerate().flat_map(|(number, channel)| {
        let theirs = theirs.iter().skip(number).step_by(channels);
        channel.iter().zip(theirs).enumerate().map(|(index, (ours, theirs))| ((ours - theirs).abs(), index))
    });
    differences.max_by(|(one, _), (other, _)| one.total_cmp(other)).unwrap_or_default()
}

#[test]
#[ignore = "needs the game's files and ffmpeg"]
fn samples_are_equal_to_those_of_ffmpeg() {
    /// The loudest sample is 1. Numbers of 16 bits have steps of 3e-5.
    const TOLERANCE: f32 = 1e-5;

    let cut = AtomicUsize::new(0);
    let counts = sample(500, |file| {
        let sound = Sound::read(file).map_err(|error| error.to_string())?;
        let ours = Samples::decode(&sound).map_err(|error| format!("{error:?}"))?;
        if ours.len() != stated_length(&sound) {
            return Err(format!("{} samples, not {}", ours.len(), stated_length(&sound)));
        }
        let (theirs, length) = match &sound.coding {
            Coding::Plain(_) => (with_ffmpeg(file), ours.len()),
            Coding::Packed(unpacked) => {
                let (file, length) = for_ffmpeg(&sound, unpacked);
                (with_ffmpeg(&file), length)
            }
        };
        let theirs = theirs
            .get(..length * ours.channels().len())
            .ok_or_else(|| format!("{length} samples, but ffmpeg has {} in all channels", theirs.len()))?;
        if length < ours.len() {
            cut.fetch_add(1, Ordering::Relaxed);
        }
        match largest_difference(&ours, theirs) {
            (difference, index) if difference > TOLERANCE => {
                Err(format!("{difference:e} at sample {index} of {}", ours.len()))
            }
            _ => Ok(()),
        }
    });
    let (all, cut) = (counts.values().sum::<usize>(), cut.into_inner());
    println!("{all} sounds, {cut} of them only in part: {counts:?}");
    assert!(all >= 3_000 && cut * 100 < all, "{all} sounds, {cut} of them only in part");
}

#[test]
#[ignore = "needs the game's files"]
fn broken_sounds_are_errors_or_noise_but_never_stop_the_program() {
    /// The parts that say what the sound is are before this.
    const SAMPLES: usize = 64;

    sample(10, |file| {
        for (place, change) in [(0.1, 0xff), (0.3, 0x10), (0.5, 0x01), (0.9, 0x80)] {
            let mut broken = file.to_vec();
            let place = SAMPLES + ((file.len() - SAMPLES) as f64 * place) as usize;
            broken[place] ^= change;
            if let Ok(sound) = Sound::read(&broken)
                && let Ok(samples) = Samples::decode(&sound)
                && samples.channels().iter().flatten().any(|sample| !sample.is_finite())
            {
                return Err(format!("byte {place} gives samples that are no numbers"));
            }
        }
        Ok(())
    });
}
