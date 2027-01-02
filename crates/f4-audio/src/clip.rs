//! Sounds that are ready to be played.

use std::{
    ops::{Range, RangeInclusive},
    sync::Arc,
};

use f4_formats::sound::{Coding, Sound};

use crate::{
    Error, Result, Samples,
    effect::Frame,
    packed::{self, Decoder},
    stated_length,
};

/// A sound that is ready to be played, by any number of players at once.
#[derive(Debug)]
pub struct Clip {
    rate: u32,
    channels: usize,
    length: usize,
    repeat: Range<usize>,
    /// Places from which the sound can go on behind the part that repeats. In order.
    marks: Vec<usize>,
    content: Content,
}

#[derive(Debug)]
enum Content {
    Decoded(Samples),
    /// The packets, and what the file says about them.
    Packed(Sound<'static>, Box<[u8]>),
}

impl Clip {
    /// Packed sounds that are longer than this are decoded while they play, in seconds.
    ///
    /// This is about 4 MB of decoded stereo. The rest is music and a few long noises and lines.
    const SHORT: u64 = 10;

    /// How many samples in a second `XAudio2` takes.
    const RATES: RangeInclusive<u32> = 1000..=200_000;

    /// Prepares a sound. A short one is decoded at once, which can take a tenth of a second, and a long packed one while
    /// it plays.
    ///
    /// # Errors
    ///
    /// As for [`Samples::decode`] and [`Self::from_samples`]. Broken packets of a long sound are only found while it plays, and end it.
    pub fn new(sound: &Sound<'_>) -> Result<Arc<Self>> {
        let is_long = stated_length(sound) as u64 > Self::SHORT * u64::from(sound.rate);
        if is_long && matches!(sound.coding, Coding::Packed(_)) { Self::packed(sound) } else { Self::decoded(sound) }
    }

    /// Decodes all of a sound.
    fn decoded(sound: &Sound<'_>) -> Result<Arc<Self>> {
        let samples = Samples::decode(sound)?;
        let marks = sound.marks.iter().map(|&mark| mark as usize).collect();
        Self::from_samples(samples, marks)
    }

    /// Takes samples that were decoded or made.
    ///
    /// # Errors
    ///
    /// - [`Error::Channels`] if there are more than two channels.
    /// - [`Error::Rate`] if there are less than 1,000 samples in a second or more than 200,000.
    pub fn from_samples(samples: Samples, marks: Vec<usize>) -> Result<Arc<Self>> {
        check_rate(samples.rate())?;
        let channels = match samples.channels().len() {
            count @ 1..=2 => count,
            count => return Err(Error::Channels(count as u16)),
        };
        Ok(Arc::new(Self {
            rate: samples.rate(),
            channels,
            length: samples.len(),
            repeat: samples.repeat(),
            marks,
            content: Content::Decoded(samples),
        }))
    }

    /// Keeps a sound packed.
    fn packed(sound: &Sound<'_>) -> Result<Arc<Self>> {
        check_rate(sound.rate)?;
        let length = packed::length(sound)?;
        let &Sound { channels, rate, bytes_per_second, block, .. } = sound;
        let header = Sound {
            coding: Coding::Packed(Vec::new()),
            channels,
            rate,
            bytes_per_second,
            block,
            repeat: None,
            marks: Vec::new(),
            data: &[],
        };
        Ok(Arc::new(Self {
            rate,
            channels: channels.into(),
            length,
            repeat: 0..length,
            marks: Vec::new(),
            content: Content::Packed(header, sound.data.into()),
        }))
    }

    /// How many samples of each channel there are in a second.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// One or two.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// How many samples each channel has.
    pub fn len(&self) -> usize {
        self.length
    }

    /// Whether there are no samples.
    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// Whether it is decoded while it plays.
    pub fn is_packed(&self) -> bool {
        matches!(self.content, Content::Packed(..))
    }

    /// How long it takes, in seconds.
    pub fn seconds(&self) -> f32 {
        self.length as f32 / self.rate as f32
    }

    /// Where a sound that repeats goes on when it is to end, if it is at `sample` now.
    ///
    /// It has as many samples behind the part that repeats as there are between the last mark and where it is. So the
    /// end can have a beginning for each place in the noise of a motor.
    fn ending(&self, sample: usize) -> usize {
        let mark = self.marks.iter().copied().take_while(|&mark| mark <= sample).last();
        let mark = match mark {
            Some(mark) => mark,
            None if self.marks.is_empty() => return self.repeat.end,
            None => self.repeat.start,
        };
        let ending = self.repeat.end + sample.saturating_sub(mark);
        if ending > self.length { self.repeat.end } else { ending }
    }
}

fn check_rate(rate: u32) -> Result<()> {
    if Clip::RATES.contains(&rate) { Ok(()) } else { Err(Error::Rate(rate)) }
}

/// A place in a [`Clip`] from which samples are read.
#[derive(Debug)]
pub(crate) struct Tape {
    clip: Arc<Clip>,
    place: usize,
    repeats: bool,
    stream: Option<Stream>,
}

/// The part of a packed sound that was decoded last.
struct Stream {
    decoder: Decoder,
    part: Vec<Vec<f32>>,
    /// Where the part begins.
    start: usize,
}

// The decoder cannot show what is in it.
impl std::fmt::Debug for Stream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stream").field("start", &self.start).finish_non_exhaustive()
    }
}

impl Tape {
    pub fn new(clip: Arc<Clip>, repeats: bool) -> Self {
        // A part without length would repeat for ever at one moment.
        let repeats = repeats && !clip.repeat.is_empty();
        Self { clip, place: 0, repeats, stream: None }
    }

    pub fn clip(&self) -> &Clip {
        &self.clip
    }

    pub fn place(&self) -> usize {
        self.place
    }

    pub fn repeats(&self) -> bool {
        self.repeats
    }

    pub fn is_at_end(&self) -> bool {
        self.place >= self.clip.length
    }

    pub fn go_to(&mut self, sample: usize) {
        self.place = sample.min(self.clip.length);
    }

    /// Lets the part that repeats go on into what is behind it.
    pub fn stop_repeating(&mut self) {
        self.repeats = false;
    }

    /// Goes to what is behind the part that repeats at once, from a sample that is heard now.
    pub fn go_to_ending(&mut self, heard: usize) {
        self.repeats = false;
        self.place = self.clip.ending(heard);
    }

    /// Goes on without reading.
    pub fn skip(&mut self, count: usize) {
        self.place += count;
        let repeat = &self.clip.repeat;
        if self.repeats && self.place >= repeat.end {
            self.place = repeat.start + (self.place - repeat.end) % repeat.len();
        }
        self.place = self.place.min(self.clip.length);
    }

    /// Reads up to `count` samples of each channel. There are fewer only at the end.
    pub fn read(&mut self, count: usize, frames: &mut Vec<Frame>) -> Result<()> {
        let mut left = count;
        while left > 0 && !self.is_at_end() {
            let end =
                if self.repeats && self.place < self.clip.repeat.end { self.clip.repeat.end } else { self.clip.length };
            let wanted = self.place..end.min(self.place + left);
            let found = match &self.clip.content {
                Content::Decoded(samples) => {
                    extend(frames, samples.channels(), wanted.clone());
                    wanted.len()
                }
                Content::Packed(header, data) => match &mut self.stream {
                    Some(stream) => stream.read(data, wanted, frames)?,
                    None => {
                        let mut decoder = Decoder::new(header)?;
                        if self.place > 0 {
                            decoder.seek(self.place, data)?;
                        }
                        self.stream = Some(Stream { decoder, part: vec![Vec::new()], start: self.place });
                        continue;
                    }
                },
            };
            if found == 0 {
                // The packets have less than they said.
                self.place = self.clip.length;
                break;
            }
            left -= found;
            self.place += found;
            if self.repeats && self.place == self.clip.repeat.end {
                self.place = self.clip.repeat.start;
            }
        }
        Ok(())
    }
}

impl Stream {
    /// Reads some of the samples that are wanted, or none if the sound ends before them.
    fn read(&mut self, data: &[u8], wanted: Range<usize>, frames: &mut Vec<Frame>) -> Result<usize> {
        /// Samples up to this far away are decoded rather than looked for, which would take about as long.
        const NEAR: usize = 8192;

        let end = self.start + self.part[0].len();
        if wanted.start < self.start || wanted.start > end + NEAR {
            self.decoder.seek(wanted.start, data)?;
            self.start = wanted.start;
            self.part = vec![Vec::new()];
        }
        while wanted.start >= self.start + self.part[0].len() {
            self.start += self.part[0].len();
            match self.decoder.next_part(data)? {
                Some(part) => self.part = part,
                None => {
                    self.part = vec![Vec::new()];
                    return Ok(0);
                }
            }
        }
        let first = wanted.start - self.start;
        let last = (wanted.end - self.start).min(self.part[0].len());
        extend(frames, &self.part, first..last);
        Ok(last - first)
    }
}

fn extend(frames: &mut Vec<Frame>, channels: &[Vec<f32>], range: Range<usize>) {
    match channels {
        [left, right] => {
            frames.extend(left[range.clone()].iter().zip(&right[range]).map(|(&left, &right)| [left, right]));
        }
        [one, ..] => frames.extend(one[range].iter().map(|&sample| [sample, 0.0])),
        [] => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Samples that count from 0, of which 2 to 5 repeat.
    fn counting(marks: &[usize]) -> Arc<Clip> {
        let data: Vec<u8> = (0..10_i16).flat_map(|index| (index * 1024).to_le_bytes()).collect();
        let sound = Sound {
            coding: Coding::Plain(16),
            channels: 1,
            rate: 48_000,
            bytes_per_second: 96_000,
            block: 2,
            repeat: Some([2, 6]),
            marks: Vec::new(),
            data: &data,
        };
        Clip::from_samples(Samples::decode(&sound).unwrap(), marks.to_vec()).unwrap()
    }

    fn read(tape: &mut Tape, count: usize) -> Vec<u32> {
        let mut frames = Vec::new();
        tape.read(count, &mut frames).unwrap();
        frames.iter().map(|[sample, _]| (sample * 32.0) as u32).collect()
    }

    #[test]
    fn a_part_repeats_until_it_is_to_end() {
        let mut tape = Tape::new(counting(&[]), true);
        assert_eq!(read(&mut tape, 11), [0, 1, 2, 3, 4, 5, 2, 3, 4, 5, 2]);
        tape.skip(6);
        assert_eq!(read(&mut tape, 1), [5]);
        tape.stop_repeating();
        assert_eq!(read(&mut tape, 99), [2, 3, 4, 5, 6, 7, 8, 9]);
        assert!(tape.is_at_end());
        let mut once = Tape::new(counting(&[]), false);
        assert_eq!(read(&mut once, 99).len(), 10);
    }

    #[test]
    fn a_rate_without_sense_is_an_error() {
        for rate in [0, 999, 200_001, u32::MAX] {
            let sound = Sound {
                coding: Coding::Plain(16),
                channels: 1,
                rate,
                bytes_per_second: 0,
                block: 2,
                repeat: None,
                marks: Vec::new(),
                data: &[0; 4],
            };
            assert!(matches!(Clip::new(&sound), Err(Error::Rate(found)) if found == rate));
        }
    }

    #[test]
    fn the_ending_begins_as_far_behind_as_the_last_mark() {
        let ending = |marks, heard| counting(marks).ending(heard);
        assert_eq!(ending(&[], 4), 6);
        assert_eq!(ending(&[3], 5), 8);
        assert_eq!(ending(&[3, 5], 5), 6);
        // Before the first mark, the start of the part that repeats is one.
        assert_eq!(ending(&[5], 4), 8);
        // There is no such place.
        assert_eq!(ending(&[3], 8), 6);
        assert_eq!(ending(&[3], 7), 10);
        let mut tape = Tape::new(counting(&[3]), true);
        tape.go_to_ending(4);
        assert_eq!(read(&mut tape, 9), [7, 8, 9]);
    }
}
