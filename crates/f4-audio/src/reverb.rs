//! The echo of a place.
//!
//! The original gives its numbers to an effect of Windows. [`Echo`] has the numbers as the original works them out, and
//! [`Reverb`] makes an echo with them in a way of its own.

use std::{f32::consts::TAU, time::Duration};

use f4_forms::acoustics;

use crate::{
    RATE,
    effect::Frame,
    fade::between,
    loudness::{SILENCE, volume_of_decibels},
};

/// How a place echoes, from a record. Any two can be mixed, for the way from one place to another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// In hundredths of a decibel: how loud the echo is, how much quieter high frequencies are, and how loud the first
    /// echoes and the later ones are.
    levels: [f32; 4],
    /// How long it takes until the later echoes are 60 decibels quieter, in seconds.
    decay_time: f32,
    /// The part of that time that high frequencies take.
    high_decay: f32,
    /// After how long the first echoes come, and then the later ones, in seconds.
    delays: [f32; 2],
    /// How many echoes there are and how dense they are, in percent.
    diffusion: f32,
    density: f32,
    /// Where high frequencies begin, in hertz.
    high_frequency: f32,
}

impl From<&acoustics::Reverb> for Room {
    fn from(record: &acoustics::Reverb) -> Self {
        const MILLI: f32 = 0.001;
        /// So that the largest number means a little more than 300 milliseconds, the most that there can be.
        const REFLECTION_DELAY: f32 = 0.0012;
        const PERCENT: f32 = 0.01;
        Self {
            levels: [record.filter, record.high_filter, record.reflections, record.reverb]
                .map(|decibels| f32::from(decibels) * 100.0),
            decay_time: f32::from(record.decay_time) * MILLI,
            high_decay: f32::from(record.high_decay) * PERCENT,
            delays: [f32::from(record.reflection_delay) * REFLECTION_DELAY, f32::from(record.reverb_delay) * MILLI],
            diffusion: record.diffusion.into(),
            density: record.density.into(),
            high_frequency: record.high_frequency.into(),
        }
    }
}

impl Room {
    /// What is between this one and another.
    #[must_use]
    pub fn towards(&self, other: &Self, share: f32) -> Self {
        let mix = |from, to| between(from, to, share);
        Self {
            levels: std::array::from_fn(|index| mix(self.levels[index], other.levels[index])),
            decay_time: mix(self.decay_time, other.decay_time),
            high_decay: mix(self.high_decay, other.high_decay),
            delays: std::array::from_fn(|index| mix(self.delays[index], other.delays[index])),
            diffusion: mix(self.diffusion, other.diffusion),
            density: mix(self.density, other.density),
            high_frequency: mix(self.high_frequency, other.high_frequency),
        }
    }
}

/// The numbers that an echo is made with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Echo {
    /// How loud it is, in decibels.
    pub level: f32,
    /// How much louder frequencies above `high_frequency` are, in decibels.
    pub high_level: f32,
    /// Where high frequencies begin, in hertz.
    pub high_frequency: f32,
    /// After how many milliseconds the first echoes come.
    pub reflection_delay: u32,
    /// After how many more the later ones come.
    pub reverb_delay: u8,
    /// How loud the first echoes are, in decibels.
    pub reflections: f32,
    /// How loud the later echoes are, in decibels.
    pub reverb: f32,
    /// How long it takes until the later echoes are 60 decibels quieter, in seconds.
    pub decay_time: f32,
    /// How long low frequencies take, in [steps](Self::SAME_DECAY).
    pub low_decay: u8,
    /// How long high frequencies take, in [steps](Self::SAME_DECAY).
    pub high_decay: u8,
    /// How many echoes there are, from 0 to 15.
    pub diffusion: u8,
    /// How dense the echoes are, in percent.
    pub density: f32,
}

impl Echo {
    /// The step of frequencies that take `decay_time`. Four steps less are a tenth of that.
    pub const SAME_DECAY: u8 = 8;
}

impl From<&Room> for Echo {
    fn from(room: &Room) -> Self {
        /// How long the delays can be, in milliseconds.
        const LONGEST: [f32; 2] = [300.0, 85.0];

        let [level, high_level, reflections, reverb] = room.levels.map(|level| level.trunc() / 100.0);
        let [reflection_delay, reverb_delay] = room.delays.map(|seconds| seconds * 1000.0);
        let is_bright = room.high_decay >= 1.0;
        let shorter = ((room.high_decay.log10().abs() * -4.0) as i32).max(-i32::from(Self::SAME_DECAY));
        let shorter = (i32::from(Self::SAME_DECAY) + shorter) as u8;
        Self {
            level,
            high_level,
            high_frequency: room.high_frequency,
            reflection_delay: if reflection_delay >= LONGEST[0] { 299 } else { reflection_delay.max(1.0) as u32 },
            reverb_delay: if reverb_delay >= LONGEST[1] { 84 } else { reverb_delay as u8 },
            reflections,
            reverb,
            decay_time: if is_bright { room.decay_time * room.high_decay } else { room.decay_time },
            low_decay: if is_bright { shorter } else { Self::SAME_DECAY },
            high_decay: if is_bright { Self::SAME_DECAY } else { shorter },
            diffusion: (15.0 * room.diffusion / 100.0) as u8,
            density: room.density,
        }
    }
}

/// How many lines the later echoes go around in.
const LINES: usize = 8;

/// Makes the echo of all sounds of a place together.
#[derive(Clone, Debug)]
pub struct Reverb {
    from: Room,
    to: Room,
    duration: Duration,
    elapsed: Duration,
    tone: Shelf,
    /// What was heard, for the echoes that come first.
    past: Line,
    spread: [Line; 2],
    lines: [Line; LINES],
    /// What is left of each frequency at the end of each line.
    decays: [Decay; LINES],
    echo: Echo,
}

impl Reverb {
    /// How long the lines are in seconds, for echoes that are as dense as they can be. None is a multiple of another,
    /// so that the echoes do not fall together.
    const LENGTHS: [f32; LINES] = [0.0297, 0.0331, 0.0371, 0.0411, 0.0437, 0.0479, 0.0523, 0.0571];
    /// How much longer the lines are for echoes that are not dense at all.
    const SPARSE: f32 = 2.0;
    /// When the first echoes come after the first of them, in seconds, and how loud they are, for the left and for the
    /// right.
    const REFLECTIONS: [[(f32, f32); 5]; 2] = [
        [(0.0, 0.69), (0.0043, 0.49), (0.0117, 0.39), (0.0173, 0.29), (0.0249, 0.22)],
        [(0.0009, 0.69), (0.0061, 0.49), (0.0101, 0.39), (0.0197, 0.29), (0.0233, 0.22)],
    ];
    /// How loud the later echoes are with a level of 0 decibels, so that a second of them has the energy that it has
    /// in `FAudio`.
    const LATE: f32 = 0.35;

    /// An echo of a place.
    pub fn new(room: &acoustics::Reverb) -> Self {
        let room = Room::from(room);
        let longest = Duration::from_millis(300 + 85 + 50);
        let mut reverb = Self {
            from: room,
            to: room,
            duration: Duration::ZERO,
            elapsed: Duration::ZERO,
            tone: Shelf::default(),
            past: Line::new(samples(longest.as_secs_f32()) + 1),
            spread: [0.0051, 0.0127].map(|seconds| Line::new(samples(seconds))),
            lines: Self::LENGTHS.map(|seconds| Line::new(samples(seconds * Self::SPARSE) + 1)),
            decays: [Decay::default(); LINES],
            echo: Echo::from(&room),
        };
        reverb.prepare();
        reverb
    }

    /// Goes over to another place.
    pub fn change_to(&mut self, room: &acoustics::Reverb, duration: Duration) {
        self.from = self.room();
        self.to = room.into();
        self.duration = duration;
        self.elapsed = Duration::ZERO;
        self.prepare();
    }

    fn room(&self) -> Room {
        if self.elapsed >= self.duration {
            self.to
        } else {
            self.from.towards(&self.to, self.elapsed.as_secs_f32() / self.duration.as_secs_f32())
        }
    }

    /// Lets time go by, for the way to another place.
    pub(crate) fn advance(&mut self, time: Duration) {
        if self.elapsed < self.duration {
            self.elapsed += time;
            self.prepare();
        }
    }

    /// Works out everything that depends on the place.
    fn prepare(&mut self) {
        /// Where low frequencies end and high ones begin for how long they take, in hertz.
        const BORDERS: [f32; 2] = [250.0, 4000.0];

        self.echo = Echo::from(&self.room());
        let echo = &self.echo;
        self.tone.set(echo.high_frequency, volume_of_decibels(echo.high_level));
        let times = [echo.low_decay, Echo::SAME_DECAY, echo.high_decay].map(|step| {
            let steps = f32::from(step) - f32::from(Echo::SAME_DECAY);
            echo.decay_time.max(0.1) * 10_f32.powf(steps / 4.0)
        });
        let sparse = between(Self::SPARSE, 1.0, (echo.density / 100.0).clamp(0.0, 1.0));
        for ((line, decay), length) in self.lines.iter_mut().zip(&mut self.decays).zip(Self::LENGTHS) {
            let length = samples(length * sparse);
            line.length = length;
            let seconds = length as f32 / RATE as f32;
            decay.set(BORDERS, times.map(|time| volume_of_decibels(-60.0 * seconds / time)));
        }
    }

    /// Makes the echo of some samples, and adds it to `echoes`.
    pub fn add(&mut self, sounds: &[Frame], echoes: &mut [Frame]) {
        let echo = self.echo;
        let level = volume_of_decibels(echo.level);
        let early = volume_of_decibels(echo.reflections);
        let late = volume_of_decibels(echo.reverb) * Self::LATE;
        let first = echo.reflection_delay as usize * RATE as usize / 1000;
        let second = first + usize::from(echo.reverb_delay) * RATE as usize / 1000;
        let taps = Self::REFLECTIONS.map(|side| side.map(|(after, volume)| (first + samples(after), volume)));
        let diffusion = f32::from(echo.diffusion) / 15.0 * 0.65;

        for ([left, right], heard) in sounds.iter().zip(echoes) {
            self.past.push(self.tone.change((left + right) * 0.5) * level);
            for (sample, taps) in heard.iter_mut().zip(&taps) {
                *sample += taps.iter().map(|&(after, volume)| self.past.back(after) * volume).sum::<f32>() * early;
            }

            let mut fed = self.past.back(second);
            for line in &mut self.spread {
                fed = line.spread(fed, diffusion);
            }
            let ends: [f32; LINES] = std::array::from_fn(|index| self.decays[index].change(self.lines[index].last()));
            // Each line goes on in all of them, without a loss.
            let shared = ends.iter().sum::<f32>() * (2.0 / LINES as f32);
            for (index, (line, end)) in self.lines.iter_mut().zip(ends).enumerate() {
                line.push(end - shared + if index % 4 < 2 { fed } else { -fed });
                heard[index % 2] += if index < LINES / 2 { end } else { -end } * late;
            }
        }
    }

    /// Whether nothing of the echo can be heard any more.
    pub(crate) fn is_silent(&self) -> bool {
        let is_silent = |line: &Line| line.samples.iter().all(|sample| sample.abs() < SILENCE);
        is_silent(&self.past) && self.lines.iter().all(is_silent)
    }
}

fn samples(seconds: f32) -> usize {
    (seconds * RATE as f32) as usize
}

/// The last samples of a sound.
#[derive(Clone, Debug)]
struct Line {
    samples: Vec<f32>,
    place: usize,
    length: usize,
}

impl Line {
    fn new(length: usize) -> Self {
        Self { samples: vec![0.0; length + 1], place: 0, length }
    }

    fn push(&mut self, sample: f32) {
        self.place = (self.place + 1) % self.samples.len();
        self.samples[self.place] = sample;
    }

    /// The sample that came in this many before the last one.
    fn back(&self, count: usize) -> f32 {
        let size = self.samples.len();
        self.samples[(self.place + size - count.min(size - 1)) % size]
    }

    /// The sample that leaves the line next.
    fn last(&self) -> f32 {
        self.back(self.length - 1)
    }

    /// Spreads a sample over time without a change of any frequency.
    fn spread(&mut self, sample: f32, strength: f32) -> f32 {
        let old = self.last();
        let new = sample - old * strength;
        self.push(new);
        new * strength + old
    }
}

/// Changes how loud high frequencies are.
#[derive(Clone, Copy, Debug, Default)]
struct Shelf {
    speed: f32,
    volume: f32,
    low: f32,
}

impl Shelf {
    fn set(&mut self, frequency: f32, volume: f32) {
        self.speed = 1.0 - (-TAU * frequency / RATE as f32).exp();
        self.volume = volume;
    }

    fn change(&mut self, sample: f32) -> f32 {
        self.low += (sample - self.low) * self.speed;
        self.low + (sample - self.low) * self.volume
    }
}

/// Makes low, middle and high frequencies quieter, each by its own factor.
#[derive(Clone, Copy, Debug, Default)]
struct Decay {
    low: Shelf,
    high: Shelf,
    volume: f32,
}

impl Decay {
    fn set(&mut self, [low, high]: [f32; 2], [quiet_low, middle, quiet_high]: [f32; 3]) {
        self.low.set(low, middle / quiet_low);
        self.high.set(high, quiet_high / middle);
        self.volume = quiet_low;
    }

    fn change(&mut self, sample: f32) -> f32 {
        self.high.change(self.low.change(sample)) * self.volume
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room() -> acoustics::Reverb {
        acoustics::Reverb {
            decay_time: 1000,
            high_frequency: 5000,
            filter: 0,
            high_filter: 0,
            reflections: 0,
            reverb: 0,
            high_decay: 100,
            reflection_delay: 20,
            reverb_delay: 30,
            diffusion: 100,
            density: 100,
            kind: 0,
        }
    }

    /// The energy of the echo of a single loud sample, for each of the next hundredths of a second.
    fn energies(room: &acoustics::Reverb) -> Vec<f32> {
        let mut reverb = Reverb::new(room);
        let mut sounds = vec![[0.0; 2]; 480 * 400];
        sounds[0] = [1.0; 2];
        let mut echoes = vec![[0.0; 2]; sounds.len()];
        reverb.add(&sounds, &mut echoes);
        echoes.chunks(480).map(|part| part.iter().map(|[left, _]| left * left).sum()).collect()
    }

    fn decibels(energy: f32) -> f32 {
        energy.log10() * 10.0
    }

    #[test]
    fn echoes_come_when_the_place_says() {
        let only_first = energies(&acoustics::Reverb { reverb: -128, ..room() });
        assert_eq!(only_first[..2], [0.0; 2]);
        assert!(only_first[2] > 0.1 && only_first[8..].iter().sum::<f32>() < 1e-6, "{only_first:?}");
        assert!(decibels(only_first.iter().sum()).abs() < 0.5);
        let only_later = energies(&acoustics::Reverb { reflections: -128, ..room() });
        assert!(only_later[..7].iter().sum::<f32>() < 1e-9 && only_later[10] > 1e-4, "{:?}", &only_later[..11]);
    }

    /// From 5 to 35 decibels below the start, twice.
    #[test]
    fn echoes_are_gone_after_the_time_of_the_place() {
        let time = |decay_time| {
            let energies = energies(&acoustics::Reverb { reflections: -128, decay_time, ..room() });
            let all: f32 = energies.iter().sum();
            let mut left = all;
            let mut times = [0, 0];
            for (index, energy) in energies.iter().enumerate() {
                left -= energy;
                for (time, loss) in times.iter_mut().zip([-5.0, -35.0]) {
                    if decibels(left.max(0.0) / all) > loss {
                        *time = index;
                    }
                }
            }
            (times[1] - times[0]) as f32 * 2.0 * 0.01
        };
        for decay_time in [500, 1000, 2000] {
            let wanted = f32::from(decay_time) * 0.001;
            let measured = time(decay_time);
            assert!((measured / wanted - 1.0).abs() < 0.1, "{measured} s, not {wanted}");
        }
        // High frequencies are gone sooner, and most of a single sample is high.
        let energy =
            |high_decay| energies(&acoustics::Reverb { reflections: -128, high_decay, ..room() }).iter().sum::<f32>();
        assert!(energy(30) < energy(100) * 0.9, "{}, {}", energy(30), energy(100));
    }

    #[test]
    fn a_change_of_place_is_heard_in_steps() {
        let quiet = acoustics::Reverb { filter: -50, ..room() };
        let mut reverb = Reverb::new(&room());
        reverb.change_to(&quiet, Duration::from_millis(100));
        assert_eq!(reverb.echo.level, 0.0);
        reverb.advance(Duration::from_millis(50));
        assert_eq!(reverb.echo.level, -25.0);
        reverb.advance(Duration::from_millis(50));
        assert_eq!(reverb.echo.level, -50.0);
    }

    #[test]
    fn silence_stays_silent() {
        let mut reverb = Reverb::new(&room());
        assert!(reverb.is_silent());
        let mut echoes = vec![[0.0; 2]; 480];
        reverb.add(&[[0.0; 2]; 480], &mut echoes);
        assert!(reverb.is_silent() && echoes.iter().all(|frame| *frame == [0.0; 2]));
        reverb.add(&[[1.0; 2]; 480], &mut echoes);
        assert!(!reverb.is_silent());
    }
}
