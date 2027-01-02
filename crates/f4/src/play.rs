//! `f4 play`: plays a sound of the game.

use std::{f32::consts::TAU, fs, io::Write, path::Path, sync::Arc, sync::mpsc, time::Duration};

use anyhow::{Context, Result, bail};
use f4_audio::{Categories, Clip, Mixer, Output, Place, RATE, Route, SoundKey, Start, Surroundings, output};
use f4_formats::{archive::Archive, sound::Sound, voice::Voice};
use f4_forms::{
    acoustics::{EffectChain, Reverb, SoundEffect},
    sound::{DistanceCurve, SoundOutput},
};
use glam::Vec3;

/// How a sound is played, to hear what the mixer does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// As it is in the file.
    Plain,
    /// It goes around the listener.
    Around,
    /// It goes far away and comes back.
    Away,
    /// It is in a large hall.
    Echo,
    /// It comes from an old radio.
    Radio,
}

impl Way {
    /// The way with a name.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "around" => Self::Around,
            "away" => Self::Away,
            "echo" => Self::Echo,
            "radio" => Self::Radio,
            _ => return None,
        })
    }

    /// Where the sound is after a time in seconds.
    fn place(self, time: f32) -> Option<Place> {
        /// How long a turn, and the way there and back, take in seconds.
        const TURN: f32 = 8.0;
        const TRIP: f32 = 16.0;
        /// How far away the sound is, in game units.
        const DISTANCE: f32 = 500.0;

        match self {
            Self::Around => {
                let (east, north) = (time / TURN * TAU).sin_cos();
                Some(Place::Point(Vec3::new(east, north, 0.0) * DISTANCE))
            }
            Self::Away => {
                let share = 1.0 - ((time / TRIP).fract() * 2.0 - 1.0).abs();
                Some(Place::Point(Vec3::new(0.25, 1.0, 0.0) * share * REACH))
            }
            Self::Plain | Self::Echo | Self::Radio => None,
        }
    }

    fn route(self) -> Route {
        let output = SoundOutput {
            flags: SoundOutput::DEPENDS_ON_DISTANCE | SoundOutput::HAS_DOPPLER,
            reverb: if self == Self::Echo { 100 } else { 0 },
            distance: Some(DistanceCurve {
                fade_in: [0.0; 2],
                fade_out: [0.0, REACH],
                fade_in_curve: [100; 4],
                fade_out_curve: [50, 20, 5, 0],
            }),
            ..SoundOutput::default()
        };
        let mut effects = EffectChain::default();
        if self == Self::Radio {
            effects.effects = vec![
                SoundEffect::Filter { frequency: 700.0, sharpness: 2.5, mode: 0 },
                SoundEffect::Overdrive { gain_before: 1.0, gain_after: 0.5, low_threshold: 0.2, high_threshold: 0.7 },
                SoundEffect::Filter { frequency: 3000.0, sharpness: 2.5, mode: 1 },
            ];
        }
        Route::new(&output, Some(&effects))
    }
}

/// How far one hears a sound that goes away, in game units.
const REACH: f32 = 6000.0;

/// The echo of a large hall.
fn hall() -> Reverb {
    Reverb {
        decay_time: 3500,
        high_frequency: 5000,
        filter: -6,
        high_filter: -6,
        reflections: -6,
        reverb: 0,
        high_decay: 60,
        reflection_delay: 25,
        reverb_delay: 30,
        ..Reverb::default()
    }
}

/// Plays a file on disk.
pub fn file(out: &mut impl Write, path: &Path, way: Way) -> Result<()> {
    let data = fs::read(path).with_context(|| path.display().to_string())?;
    contents(out, &data, way).with_context(|| path.display().to_string())
}

/// Plays a file in an archive.
pub fn archived(out: &mut impl Write, archive: &Path, path: &str, way: Way) -> Result<()> {
    let archive = Archive::open(archive).with_context(|| archive.display().to_string())?;
    let entry = archive.find(path).with_context(|| format!("the archive has no {path}"))?;
    contents(out, &archive.read(entry)?, way).with_context(|| path.to_owned())
}

/// Plays a sound or a spoken line.
fn contents(out: &mut impl Write, data: &[u8], way: Way) -> Result<()> {
    let sound = match Sound::read(data) {
        Ok(sound) => sound,
        Err(error) => Sound::read(Voice::read(data).map_err(|_| error)?.sound)?,
    };
    let clip = Clip::new(&sound)?;
    let mut device = output::open()?;
    writeln!(out, "{:.1} seconds on {} loudspeakers", clip.seconds(), device.speakers().count())?;
    out.flush()?;
    play(&mut *device, clip, way)
}

/// Plays a sound, and waits until it is over.
fn play(device: &mut dyn Output, clip: Arc<Clip>, way: Way) -> Result<()> {
    /// How long an echo may go on behind the sound.
    const AFTER: f32 = 4.0;

    let most = Duration::from_secs_f32(clip.seconds() * 2.0 + AFTER + 5.0);
    let mut mixer = Mixer::new(device.speakers(), Categories::default());
    mixer.set_echo(Surroundings::Around, &hall(), Duration::ZERO);
    let start = Start { route: Some(Arc::new(way.route())), place: way.place(0.0), ..Start::default() };
    let key: SoundKey = mixer.play(clip, start);

    let (sender, is_over) = mpsc::channel();
    let after = if way == Way::Echo { AFTER } else { 0.0 };
    let (mut time, mut silence) = (0.0, 0.0);
    device.play(Box::new(move |samples| {
        mixer.render(samples);
        let seconds = samples.len() as f32 / (mixer.speakers().count() as u32 * RATE) as f32;
        time += seconds;
        match (mixer.sound_mut(key), way.place(time)) {
            (Some(sound), Some(place)) => sound.set_place(place),
            (Some(_), None) => {}
            (None, _) => silence += seconds,
        }
        if silence > after {
            // Nobody waits any more if this is not the first time.
            let _ = sender.send(mixer.take_errors());
        }
    }))?;
    let errors = is_over.recv_timeout(most).context("the system does not ask for samples any more")?;
    // What was sent last still has to be heard.
    std::thread::sleep(Duration::from_millis(200));
    match errors.into_iter().next() {
        Some(error) => bail!(error),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use f4_audio::{Samples, Speakers, output::Source};
    use f4_formats::sound::Coding;

    use super::*;

    /// Takes all samples at once, and counts those that are not silent.
    #[derive(Default)]
    struct Counter {
        heard: [usize; 2],
    }

    impl Output for Counter {
        fn speakers(&self) -> Speakers {
            Speakers::Stereo
        }

        fn play(&mut self, mut source: Source) -> f4_audio::Result<()> {
            for _ in 0..600 {
                let mut samples = [0.0; 960];
                source(&mut samples);
                for frame in samples.as_chunks::<2>().0 {
                    for (count, sample) in self.heard.iter_mut().zip(frame) {
                        *count += usize::from(sample.abs() > 1e-4);
                    }
                }
            }
            Ok(())
        }
    }

    fn heard(way: Way) -> [usize; 2] {
        let data = [0, 0x40].repeat(48_000);
        let sound = Sound {
            coding: Coding::Plain(16),
            channels: 1,
            rate: 48_000,
            bytes_per_second: 96_000,
            block: 2,
            repeat: None,
            marks: Vec::new(),
            data: &data,
        };
        let clip = Clip::from_samples(Samples::decode(&sound).unwrap(), Vec::new()).unwrap();
        let mut counter = Counter::default();
        play(&mut counter, clip, way).unwrap();
        counter.heard
    }

    #[test]
    fn a_sound_is_played_to_its_end() {
        assert_eq!(heard(Way::Plain), [48_000; 2]);
        let [left, right] = heard(Way::Echo);
        assert!(left > 60_000 && right > 60_000);
    }

    /// An eighth of a turn leads from the front to the right.
    #[test]
    fn a_sound_goes_around_to_the_right() {
        let Some(Place::Point(place)) = Way::Around.place(2.0) else { panic!("it has a place") };
        assert!((place - Vec3::X * 500.0).length() < 1e-2);
        assert!(Way::named("around") == Some(Way::Around) && Way::named("plain").is_none());
    }
}
