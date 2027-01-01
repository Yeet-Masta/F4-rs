//! Animations whose frames are stored as they are, but for what does not change.

use f4_formats::Result;
use glam::{Quat, Vec3};

use super::{Counts, Moment};
use crate::{members::Members, pose::Placement};

/// The tracks of a `hkaLosslessCompressedAnimation`.
#[derive(Clone, Debug)]
pub struct Lossless {
    /// How many frames there are.
    frames: usize,
    tracks: Box<[Track]>,
    translations: Frames<f32>,
    rotations: Frames<Quat>,
    scales: Frames<f32>,
    numbers: Frames<f32>,
}

/// Where the parts of a placement come from.
#[derive(Clone, Copy, Debug)]
struct Track {
    translation: [Source<f32>; 3],
    rotation: Source<Quat>,
    scale: [Source<f32>; 3],
}

/// A value that stays, or one that is stored for each frame.
#[derive(Clone, Copy, Debug)]
enum Source<T> {
    Fixed(T),
    /// At this place in each frame.
    Moving(usize),
}

/// Values that are stored for each frame, one frame after the other.
#[derive(Clone, Debug)]
struct Frames<T> {
    values: Box<[T]>,
    /// How many there are in a frame.
    width: usize,
}

impl<T: Copy> Frames<T> {
    fn new(values: Vec<T>, frames: usize) -> Self {
        Self { width: values.len() / frames, values: values.into() }
    }

    fn get(&self, frame: usize, source: Source<T>) -> T {
        match source {
            Source::Fixed(value) => value,
            Source::Moving(place) => self.values[frame * self.width + place],
        }
    }

    /// The source that 16 bits of a file stand for.
    fn source(&self, bits: u16, fixed: &[T], rest: T) -> Option<Source<T>> {
        let place = usize::from(bits >> 2);
        match bits & 3 {
            1 => fixed.get(place).copied().map(Source::Fixed),
            2 => (place < self.width).then_some(Source::Moving(place)),
            _ => Some(Source::Fixed(rest)),
        }
    }
}

impl Lossless {
    /// Reads the tracks of an animation.
    pub fn read(members: Members, counts: Counts) -> Result<Self> {
        let frames = counts.frames;
        let translations = Frames::new(members.reals("dynamicTranslations")?, frames);
        let rotations = Frames::new(members.rotations("dynamicRotations")?, frames);
        let scales = Frames::new(members.reals("dynamicScales")?, frames);
        let numbers = Frames::new(members.reals("floats")?, frames);

        let fixed_translations = members.reals("staticTranslations")?;
        let fixed_rotations = members.rotations("staticRotations")?;
        let fixed_scales = members.reals("staticScales")?;
        let translation_bits = members.list("translationTypeAndOffsets")?;
        let rotation_bits = members.list("rotationTypeAndOffsets")?;
        let scale_bits = members.list("scaleTypeAndOffsets")?;
        let lengths = [translation_bits.len(), rotation_bits.len(), scale_bits.len()];
        if lengths != [counts.transforms; 3] || numbers.width != counts.numbers {
            return Err(members.invalid("the lists of an animation do not fit its tracks"));
        }

        let tracks = translation_bits.bytes().as_chunks::<8>().0.iter();
        let tracks = tracks.zip(rotation_bits.bytes().as_chunks::<2>().0).zip(scale_bits.bytes().as_chunks::<8>().0);
        let tracks = tracks.map(|((translation, rotation), scale)| {
            Some(Track {
                translation: axes(translation, |bits| translations.source(bits, &fixed_translations, 0.0))?,
                rotation: rotations.source(u16::from_le_bytes(*rotation), &fixed_rotations, Quat::IDENTITY)?,
                scale: axes(scale, |bits| scales.source(bits, &fixed_scales, 1.0))?,
            })
        });
        let tracks = tracks.collect::<Option<_>>();
        let tracks = tracks.ok_or_else(|| members.invalid("a track uses a value that is not there"))?;
        Ok(Self { frames, tracks, translations, rotations, scales, numbers })
    }

    /// The placement of each track.
    pub fn transforms(&self, Moment { frame, part }: Moment) -> Vec<Placement> {
        let next = self.after(frame);
        self.tracks.iter().map(|track| self.stored(track, frame).blend(&self.stored(track, next), part)).collect()
    }

    /// The value of each track of numbers.
    pub fn numbers(&self, Moment { frame, part }: Moment) -> Vec<f32> {
        let get = |frame, place| self.numbers.get(frame, Source::Moving(place));
        let next = self.after(frame);
        (0..self.numbers.width).map(|place| get(frame, place) * (1.0 - part) + get(next, place) * part).collect()
    }

    /// The frame after another one. A single frame is followed by itself.
    fn after(&self, frame: usize) -> usize {
        (frame + 1).min(self.frames - 1)
    }

    /// What a track has in a frame.
    fn stored(&self, track: &Track, frame: usize) -> Placement {
        Placement {
            translation: Vec3::from_array(track.translation.map(|axis| self.translations.get(frame, axis))),
            rotation: self.rotations.get(frame, track.rotation),
            scale: Vec3::from_array(track.scale.map(|axis| self.scales.get(frame, axis))),
        }
    }
}

/// The sources for x, y and z, which have 16 bits each.
fn axes(bits: &[u8; 8], source: impl Fn(u16) -> Option<Source<f32>>) -> Option<[Source<f32>; 3]> {
    let &[x0, x1, y0, y1, z0, z1, _, _] = bits;
    let axis = |bytes| source(u16::from_le_bytes(bytes));
    Some([axis([x0, x1])?, axis([y0, y1])?, axis([z0, z1])?])
}
