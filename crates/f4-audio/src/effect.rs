//! What changes a sound on its way: filters, overdrive and repeats.

use std::f32::consts::PI;

use f4_forms::acoustics::SoundEffect;

use crate::RATE;

/// One moment of a sound with two channels. With one channel, the second is silent.
pub type Frame = [f32; 2];

/// An effect at work on one sound.
#[derive(Clone, Debug)]
pub struct Effect(State);

#[derive(Clone, Debug)]
enum State {
    Overdrive(Overdrive),
    Filter { filters: [Filter; 2], mode: Option<Mode> },
    Echo(Echo),
}

/// What a filter leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    High,
    Low,
    Band,
    AllButBand,
}

impl Effect {
    /// Prepares an effect for a sound with one or two channels at the mixer's [`RATE`].
    pub fn new(effect: &SoundEffect, channels: usize) -> Self {
        Self(match *effect {
            SoundEffect::Overdrive { gain_before, gain_after, low_threshold: low, high_threshold: high } => {
                State::Overdrive(Overdrive { gain_before, gain_after, low, high })
            }
            SoundEffect::Filter { frequency, sharpness, mode } => State::Filter {
                filters: [Filter::new(frequency, sharpness); 2],
                mode: [Mode::High, Mode::Low, Mode::Band, Mode::AllButBand].get(mode as usize).copied(),
            },
            SoundEffect::Delay { wet, feedback, delay } => State::Echo(Echo::new(wet, feedback, delay, channels)),
        })
    }

    /// Changes the next samples of the sound.
    pub fn apply(&mut self, frames: &mut [Frame]) {
        match &mut self.0 {
            State::Overdrive(overdrive) => {
                frames.as_flattened_mut().iter_mut().for_each(|sample| *sample = overdrive.change(*sample));
            }
            State::Filter { filters, mode } => {
                for frame in frames {
                    for (sample, filter) in frame.iter_mut().zip(&mut *filters) {
                        let Parts { high, band, low } = filter.split(*sample);
                        *sample = match mode {
                            Some(Mode::High) => high,
                            Some(Mode::Low) => low,
                            Some(Mode::Band) => band,
                            Some(Mode::AllButBand) => low + high,
                            None => *sample,
                        };
                    }
                }
            }
            State::Echo(echo) => echo.apply(frames),
        }
    }
}

/// Makes loud samples softer at first and then cuts them off, as an amplifier that is too loud.
#[derive(Clone, Copy, Debug)]
struct Overdrive {
    gain_before: f32,
    gain_after: f32,
    low: f32,
    high: f32,
}

impl Overdrive {
    fn change(&self, sample: f32) -> f32 {
        let Self { gain_before, gain_after, low, high } = *self;
        let sample = sample * gain_before;
        let size = sample.abs();
        let changed = if size < low {
            sample * (high / low)
        } else if size > high {
            1_f32.copysign(sample)
        } else {
            let above = size - low;
            let bent = (above * (1.0 / (high - low)) - 2.0) * above - high;
            if sample < 0.0 { bent } else { -bent }
        };
        changed * gain_after
    }
}

/// Repeats a sound a little later, again and again.
#[derive(Clone, Debug)]
struct Echo {
    /// How loud the repeated sound is, as a factor.
    wet: f32,
    feedback: f32,
    channels: usize,
    /// The samples that are repeated next, the channels in turn.
    memory: Vec<f32>,
    place: usize,
}

impl Echo {
    fn new(wet: f32, feedback: f32, milliseconds: u32, channels: usize) -> Self {
        /// Ten times as long as the original has room for.
        const LONGEST: u32 = 1000;
        let frames = milliseconds.min(LONGEST) * RATE / 1000;
        Self { wet, feedback, channels, memory: vec![0.0; frames as usize * channels], place: 0 }
    }

    fn apply(&mut self, frames: &mut [Frame]) {
        // As in the original, only the upper half of a wave is cut off.
        let cut = |sample: f32| if sample >= 1.0 { 1.0 } else { sample };
        if self.memory.is_empty() {
            return;
        }
        for sample in frames.iter_mut().flat_map(|frame| &mut frame[..self.channels]) {
            let repeated = self.memory[self.place];
            self.memory[self.place] = cut(repeated * self.feedback + *sample);
            *sample = cut(repeated * self.wet + *sample);
            self.place = (self.place + 1) % self.memory.len();
        }
    }
}

/// Splits a sound into what is above a frequency, below it and around it, sample by sample.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Filter {
    /// How fast it follows: twice the sine of the part of half a turn that the frequency is of the rate.
    speed: f32,
    damping: f32,
    low: f32,
    band: f32,
}

/// What [`Filter::split`] gives.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Parts {
    pub high: f32,
    pub band: f32,
    pub low: f32,
}

impl Filter {
    fn new(frequency: f32, sharpness: f32) -> Self {
        Self::with_speed((frequency * PI / RATE as f32).sin() * 2.0, 1.0 / sharpness)
    }

    pub fn with_speed(speed: f32, damping: f32) -> Self {
        Self { speed, damping, low: 0.0, band: 0.0 }
    }

    /// Changes the frequency without a break in the sound.
    pub fn set_speed(&mut self, speed: f32) {
        self.speed = speed;
    }

    pub fn split(&mut self, sample: f32) -> Parts {
        let high = sample - self.low - self.band * self.damping;
        self.band += self.speed * high;
        self.low += self.speed * self.band;
        Parts { high, band: self.band, low: self.low }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How loud a tone is behind an effect, compared with before.
    fn gain(effect: &SoundEffect, frequency: f32) -> f32 {
        let wave = |index: usize| (index as f32 * frequency * 2.0 * PI / RATE as f32).sin();
        let mut frames: Vec<Frame> = (0..9600).map(|index| [wave(index), 0.0]).collect();
        Effect::new(effect, 1).apply(&mut frames);
        let energy: f32 = frames[4800..].iter().map(|[sample, _]| sample * sample).sum();
        (energy / 2400.0).sqrt()
    }

    #[test]
    fn filters_leave_what_their_mode_says() {
        let filter = |mode| SoundEffect::Filter { frequency: 1000.0, sharpness: 1.0, mode };
        // Far below, at, and far above the frequency.
        let gains = |mode| [50.0, 1000.0, 15_000.0].map(|frequency| gain(&filter(mode), frequency));
        let is_close = |gains: [f32; 3], expected: [f32; 3]| {
            gains.iter().zip(expected).all(|(gain, expected)| (gain - expected).abs() < 0.15)
        };
        assert!(is_close(gains(0), [0.0, 1.0, 1.0]), "{:?}", gains(0));
        assert!(is_close(gains(1), [1.0, 1.0, 0.0]), "{:?}", gains(1));
        assert!(is_close(gains(2), [0.05, 1.0, 0.1]), "{:?}", gains(2));
        assert!(is_close(gains(3), [1.0, 0.0, 1.0]), "{:?}", gains(3));
        assert!(is_close(gains(4), [1.0; 3]), "{:?}", gains(4));
    }

    #[test]
    fn a_filter_at_full_speed_changes_nothing() {
        let mut filter = Filter::with_speed(1.0, 1.0);
        let samples = [0.5, -0.25, 1.0, 0.125];
        assert_eq!(samples.map(|sample| filter.split(sample).low), samples);
    }

    #[test]
    fn overdrive_bends_and_cuts_off() {
        let overdrive =
            SoundEffect::Overdrive { gain_before: 2.0, gain_after: 0.5, low_threshold: 0.25, high_threshold: 0.75 };
        let mut frames = [[0.05, -0.05], [0.25, -0.25], [0.5, -0.5]];
        Effect::new(&overdrive, 2).apply(&mut frames);
        // 0.1 * 3, then 0.75 + 2 * 0.25 - 0.25 * 0.25 / 0.5, then all of it, each at half the volume.
        let expected = [[0.15, -0.15], [0.5625, -0.5625], [0.5, -0.5]];
        for (sample, expected) in frames.as_flattened().iter().zip(expected.as_flattened()) {
            assert!((sample - expected).abs() < 1e-6, "{sample}, not {expected}");
        }
    }

    #[test]
    fn an_echo_comes_again_and_again() {
        let echo = SoundEffect::Delay { wet: 0.5, feedback: 0.5, delay: 2 };
        for channels in [1, 2] {
            let mut frames = vec![[0.0; 2]; 400];
            frames[0] = [0.5, if channels == 2 { -0.5 } else { 0.0 }];
            Effect::new(&echo, channels).apply(&mut frames);
            let left: Vec<_> = [0, 95, 96, 97, 192, 288].map(|index: usize| frames[index][0]).into();
            assert_eq!(left, [0.5, 0.0, 0.25, 0.0, 0.125, 0.0625]);
            assert_eq!(frames[96][1], if channels == 2 { -0.25 } else { 0.0 });
        }
    }
}
