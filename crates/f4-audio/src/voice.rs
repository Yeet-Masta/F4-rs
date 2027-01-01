//! One sound on its way from its samples to the loudspeakers.

use std::f32::consts::FRAC_PI_6;

use crate::{
    Result,
    clip::Tape,
    effect::{Effect, Filter, Frame},
    matrix::mix,
    speakers::{MAX_SPEAKERS, Matrix},
};

/// How loud a sound is, and from where, at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Loudness {
    /// From each loudspeaker.
    pub direct: Matrix,
    /// What goes into the echo.
    pub echo: f32,
}

impl Loudness {
    pub fn is_silent(&self) -> bool {
        *self == Self::default()
    }

    /// The loudest that any channel is anywhere.
    pub fn greatest(&self) -> f32 {
        self.direct.as_flattened().iter().copied().fold(self.echo, f32::max)
    }
}

/// How bright a sound is. Far away, high frequencies are weaker.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Brightness(f32);

impl Brightness {
    /// That of a sound that nothing changes.
    pub const FULL: Self = Self(1.0);

    /// That of a sound at a share of the distance at which it is not heard any more.
    pub fn at(share: f32) -> Self {
        /// What is left of it there.
        const FARTHEST: f32 = 0.75;
        Self(2.0 * (FRAC_PI_6 * (1.0 + (FARTHEST - 1.0) * share)).sin())
    }

    /// The number that the original gives to the filter.
    pub fn filter_speed(self) -> f32 {
        self.0
    }
}

/// Where a sound goes: the samples of all loudspeakers, which follow each other, and the echo.
pub(crate) struct Mixed<'a> {
    pub speakers: usize,
    pub direct: &'a mut [f32],
    pub echo: &'a mut [Frame],
}

/// What a sound needs while it is heard.
#[derive(Debug)]
pub(crate) struct Voice {
    tape: Tape,
    effects: Vec<Effect>,
    /// The sample before the one that is heard, that one, and those that come next.
    window: Vec<Frame>,
    /// How many at the end of `window` are behind the end of the sound.
    padding: usize,
    /// How far it is from the sample that is heard to the next.
    phase: f64,
    muffler: [Filter; 2],
    /// How loud it was at the end of the last samples. Nothing before the first ones, which begin at full volume.
    loudness: Option<Loudness>,
}

impl Voice {
    pub fn new(tape: Tape) -> Self {
        Self {
            tape,
            effects: Vec::new(),
            window: vec![[0.0; 2]],
            padding: 0,
            phase: 0.0,
            muffler: [Filter::with_speed(Brightness::FULL.filter_speed(), 1.0); 2],
            loudness: None,
        }
    }

    pub fn set_effects(&mut self, effects: Vec<Effect>) {
        self.effects = effects;
    }

    pub fn tape(&self) -> &Tape {
        &self.tape
    }

    /// Whether nothing is heard of it since the last samples.
    pub fn is_silent(&self) -> bool {
        self.loudness.is_none_or(|loudness| loudness.is_silent())
    }

    pub fn is_finished(&self) -> bool {
        self.tape.is_at_end() && self.window.len() - self.padding <= 1
    }

    /// The sample that is heard now.
    pub fn place(&self) -> usize {
        self.tape.place().saturating_sub(self.window.len() - 1 - self.padding)
    }

    /// Goes on from another sample.
    pub fn go_to(&mut self, sample: usize) {
        self.forget();
        self.tape.go_to(sample);
    }

    /// Ends the part that repeats: at its next end, or at once.
    pub fn stop_repeating(&mut self, at_once: bool) {
        if at_once {
            let heard = self.place();
            self.forget();
            self.tape.go_to_ending(heard);
        } else {
            self.tape.stop_repeating();
        }
    }

    fn forget(&mut self) {
        self.window.truncate(1);
        self.window[0] = [0.0; 2];
        self.padding = 0;
    }

    /// Lets time go by without a sound: as long as `count` samples of the mixer take, of which each is `step` samples of
    /// the sound.
    pub fn pass(&mut self, count: usize, step: f64) {
        let (whole, phase) = split(self.phase + step * count as f64);
        self.phase = phase;
        let ready = self.window.len() - 1 - self.padding;
        if whole < ready {
            self.window.drain(..whole);
        } else {
            self.forget();
            self.tape.skip(whole - ready);
        }
        self.loudness = Some(Loudness::default());
    }

    /// Adds its next samples to what is heard, as many as there is room for. The volume goes evenly to the new one.
    pub fn add(&mut self, step: f64, to: Loudness, brightness: Brightness, mixed: Mixed<'_>) -> Result<()> {
        let mut frames = vec![[0.0; 2]; mixed.echo.len()];
        let result = self.resample(step, &mut frames);
        for effect in &mut self.effects {
            effect.apply(&mut frames);
        }
        let from = self.loudness.replace(to).unwrap_or(to);

        if from.echo > 0.0 || to.echo > 0.0 {
            let echo = |volume| {
                let mut matrix = Matrix::default();
                // All channels go to both sides.
                matrix.iter_mut().for_each(|channel| channel[..2].fill(volume));
                matrix
            };
            mix(&frames, &echo(from.echo), &echo(to.echo), 2, mixed.echo.as_flattened_mut());
        }
        for (channel, filter) in self.muffler.iter_mut().enumerate() {
            filter.set_speed(brightness.filter_speed());
            for frame in &mut frames {
                frame[channel] = filter.split(frame[channel]).low;
            }
        }
        debug_assert!(mixed.speakers <= MAX_SPEAKERS);
        mix(&frames, &from.direct, &to.direct, mixed.speakers, mixed.direct);
        result
    }

    /// Reads samples at another rate. Between two of them, it follows a curve through four.
    fn resample(&mut self, step: f64, frames: &mut [Frame]) -> Result<()> {
        /// How many samples a curve needs.
        const AROUND: usize = 4;

        let (end, phase) = split(self.phase + step * frames.len() as f64);
        let wanted = end + AROUND;
        let missing = wanted.saturating_sub(self.window.len());
        let result = self.tape.read(missing, &mut self.window);
        if result.is_err() {
            self.tape.go_to(usize::MAX);
        }
        if wanted > self.window.len() {
            self.padding += wanted - self.window.len();
            self.window.resize(wanted, [0.0; 2]);
        }
        for (index, frame) in frames.iter_mut().enumerate() {
            let (first, share) = split(self.phase + step * index as f64);
            if let Some(around) = self.window[first..].first_chunk() {
                *frame = curve(around, share as f32);
            }
        }
        self.window.drain(..end);
        self.padding = self.padding.min(self.window.len());
        self.phase = phase;
        result
    }
}

/// The value at a share of the way from the second to the third of four samples, on a curve that goes through both and
/// has no corners.
fn curve(samples: &[Frame; 4], share: f32) -> Frame {
    std::array::from_fn(|channel| {
        let [before, from, to, after] = samples.map(|frame| frame[channel]);
        let first = (to - before) * 0.5;
        let second = before - from * 2.5 + to * 2.0 - after * 0.5;
        let third = (after - before) * 0.5 + (from - to) * 1.5;
        ((third * share + second) * share + first) * share + from
    })
}

/// The whole part of a positive number, and the rest.
fn split(number: f64) -> (usize, f64) {
    (number as usize, number.fract())
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use f4_formats::sound::{Coding, Sound};

    use super::*;
    use crate::{Clip, Samples};

    fn tone(frequency: f32, rate: u32, length: usize) -> Voice {
        let sample = |index: usize| ((index as f32 * frequency * TAU / rate as f32).sin() * 16_384.0) as i16;
        let data: Vec<u8> = (0..length).flat_map(|index| sample(index).to_le_bytes()).collect();
        let sound = Sound {
            coding: Coding::Plain(16),
            channels: 1,
            rate,
            bytes_per_second: rate * 2,
            block: 2,
            repeat: None,
            marks: Vec::new(),
            data: &data,
        };
        let clip = Clip::from_samples(Samples::decode(&sound).unwrap(), Vec::new()).unwrap();
        Voice::new(Tape::new(clip, false))
    }

    #[test]
    fn a_tone_keeps_its_height_at_another_rate() {
        let mut voice = tone(1000.0, 44_100, 44_100);
        for block in 0..40 {
            let mut frames = [[0.0; 2]; 480];
            voice.resample(44_100.0 / 48_000.0, &mut frames).unwrap();
            // The curve at the very first sample goes through the silence before it.
            for (index, [sample, _]) in frames.iter().enumerate().skip(if block == 0 { 2 } else { 0 }) {
                let time = (block * 480 + index) as f32 / 48_000.0;
                let expected = (time * 1000.0 * TAU).sin() * 0.5;
                assert!((sample - expected).abs() < 1e-3, "{sample} at {time} s, not {expected}");
            }
        }
    }

    #[test]
    fn a_sound_is_finished_when_all_of_it_was_heard() {
        let mut voice = tone(1000.0, 48_000, 1000);
        let mut count = 0;
        while !voice.is_finished() {
            voice.resample(1.0, &mut [[0.0; 2]; 100]).unwrap();
            count += 1;
        }
        assert_eq!(count, 10);
        let mut voice = tone(1000.0, 48_000, 1000);
        voice.resample(1.0, &mut [[0.0; 2]; 100]).unwrap();
        voice.pass(800, 1.0);
        assert_eq!(voice.place(), 900);
        voice.pass(100, 1.0);
        assert!(voice.is_finished());
    }
}
