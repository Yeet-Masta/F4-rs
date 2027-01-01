//! Animations whose tracks are smooth curves through few points.
//!
//! The curves are B-splines of degree 1 to 3. An animation is cut into blocks of up to 255 frames, each with curves of its
//! own. Times along a curve are in frames since the start of its block.

use f4_formats::{Error, Result, reader::Reader};
use glam::{Quat, Vec3};

use super::{Counts, Moment, packed::Packing};
use crate::{members::Members, pose::Placement};

/// The tracks of a `hkaSplineCompressedAnimation`.
#[derive(Clone, Debug)]
pub struct Spline {
    /// The knots and points of all curves, as the file has them. Each [`Curve`] was checked to lie inside.
    data: Box<[u8]>,
    /// How many frames it takes from the start of a block to that of the next.
    frames_in_block: usize,
    /// There is at least one.
    blocks: Box<[Block]>,
}

/// Where a file has the parts of an animation.
#[derive(Clone, Debug)]
struct Layout {
    frames_in_block: usize,
    /// How many bytes each block has before its curves: what kind of curve each track has.
    header: usize,
    /// Where the blocks start.
    blocks: Vec<usize>,
    /// Where the curves of numbers start, counted from the start of each block.
    numbers: Vec<usize>,
}

/// The tracks for some of the time.
#[derive(Clone, Debug)]
struct Block {
    transforms: Box<[Track]>,
    numbers: Box<[VectorTrack]>,
}

/// How a bone moves.
#[derive(Clone, Copy, Debug)]
struct Track {
    translation: VectorTrack,
    rotation: RotationTrack,
    scale: VectorTrack,
}

/// Up to three numbers, some of which move along a curve.
#[derive(Clone, Copy, Debug)]
struct VectorTrack {
    axes: [Axis; 3],
    /// The curve of all axes that move.
    curve: Option<(Curve, Precision)>,
}

/// One number of a [`VectorTrack`].
#[derive(Clone, Copy, Debug, PartialEq)]
enum Axis {
    Fixed(f32),
    /// The points of the curve are parts of the way from `low` to `high`.
    Moving {
        low: f32,
        high: f32,
    },
}

/// A rotation that stays or moves along a curve.
#[derive(Clone, Copy, Debug)]
enum RotationTrack {
    Fixed(Quat),
    Moving(Curve, Packing),
}

/// How exactly the points of a [`VectorTrack`] are stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Precision {
    Bits8,
    Bits16,
}

/// A B-spline.
///
/// There are as many knots as points, and one more than the degree besides. They are frames in ascending order.
#[derive(Clone, Copy, Debug)]
struct Curve {
    /// From 1 to 3.
    degree: u8,
    /// How many points it has: more than the degree.
    count: usize,
    /// Where its knots start in the data, one byte each.
    knots: usize,
    /// Where its points start in the data.
    points: usize,
}

/// Which points of a curve count at a time, and how much.
#[derive(Clone, Copy, Debug)]
struct Weights {
    /// Where the first of these points is in the data.
    first: usize,
    /// How many there are.
    count: usize,
    /// How much each counts. Together they are 1.
    weights: [f32; 4],
}

impl Spline {
    /// Reads the tracks of an animation.
    pub fn read(members: Members, counts: Counts) -> Result<Self> {
        let layout = Layout {
            frames_in_block: members
                .count("maxFramesPerBlock")?
                .checked_sub(1)
                .filter(|frames| (1..=u8::MAX.into()).contains(frames))
                .ok_or_else(|| members.invalid("blocks of an animation must have 2 to 256 frames"))?,
            header: members.count("maskAndQuantizationSize")?,
            blocks: members.counts("blockOffsets")?,
            numbers: members.counts("floatBlockOffsets")?,
        };
        if members.integer("endian")? != 0 {
            return Err(members.invalid("an animation for a console"));
        }
        Self::new(members.list("data")?.bytes().into(), &layout, counts)
    }

    fn new(data: Box<[u8]>, layout: &Layout, counts: Counts) -> Result<Self> {
        let frames_in_block = layout.frames_in_block;
        let needed = (counts.frames - 1).div_ceil(frames_in_block).max(1);
        if layout.blocks.len() < needed || layout.numbers.len() < needed {
            let problem = format!("{} blocks are not enough for {} frames", layout.blocks.len(), counts.frames);
            return Err(Error::Invalid { position: 0, problem });
        }
        let starts = layout.blocks.iter().zip(&layout.numbers).take(needed);
        let blocks = starts.map(|(&start, &numbers)| Block::read(&data, start, layout.header, numbers, counts));
        let blocks = blocks.collect::<Result<_>>()?;
        Ok(Self { data, frames_in_block, blocks })
    }

    /// The block with a moment, and the time in it. The end of the last one belongs to it.
    fn block(&self, Moment { frame, part }: Moment) -> (&Block, f32) {
        let index = (frame / self.frames_in_block).min(self.blocks.len() - 1);
        (&self.blocks[index], (frame - index * self.frames_in_block) as f32 + part)
    }

    /// The placement of each track.
    pub fn transforms(&self, moment: Moment) -> Vec<Placement> {
        let (block, time) = self.block(moment);
        let placement = |track: &Track| Placement {
            translation: track.translation.at(&self.data, time),
            rotation: track.rotation.at(&self.data, time),
            scale: track.scale.at(&self.data, time),
        };
        block.transforms.iter().map(placement).collect()
    }

    /// The value of each track of numbers.
    pub fn numbers(&self, moment: Moment) -> Vec<f32> {
        let (block, time) = self.block(moment);
        block.numbers.iter().map(|track| track.at(&self.data, time).x).collect()
    }
}

impl Block {
    /// Reads the block that starts at a place. `header` and `numbers` are counted from there.
    fn read(data: &[u8], start: usize, header: usize, numbers: usize, counts: Counts) -> Result<Self> {
        let at = |distance: usize| {
            let mut reader = Reader::new(data);
            reader.bytes(start.saturating_add(distance))?;
            Ok::<_, Error>(reader)
        };
        let mut kinds = at(0)?;
        let mut curves = at(header)?;
        // A broken count must not reserve more memory than the data can fill.
        let transforms = (0..counts.transforms).map(|_| Track::read(kinds.read()?, &mut curves));
        let transforms = transforms.collect::<Result<_>>()?;
        let mut curves = at(numbers)?;
        let numbers = (0..counts.numbers).map(|_| {
            /// Two bits of the byte say how exact the points are. The others are as for axes.
            const PRECISION: u8 = 0b110;
            let kind: u8 = kinds.read()?;
            VectorTrack::read(&mut curves, kind >> 1 & 3, kind & !PRECISION, 0.0)
        });
        Ok(Self { transforms, numbers: numbers.collect::<Result<_>>()? })
    }
}

impl Track {
    /// Reads the curves of a track. Of the four bytes, the first says how they are packed, and the others which axes of
    /// translation, rotation and scale are fixed or move.
    fn read([packing, translation, rotation, scale]: [u8; 4], reader: &mut Reader) -> Result<Self> {
        Ok(Self {
            translation: VectorTrack::read(reader, packing & 3, translation, 0.0)?,
            rotation: RotationTrack::read(reader, packing >> 2 & 15, rotation)?,
            scale: VectorTrack::read(reader, packing >> 6, scale, 1.0)?,
        })
    }
}

/// Goes on to the next place that is a multiple of `alignment`.
fn align(reader: &mut Reader, alignment: usize) -> Result<()> {
    let position = reader.position();
    reader.bytes(position.next_multiple_of(alignment) - position).map(drop)
}

/// Whether anything of a track moves, by the byte that says so for each axis.
fn moves(axes: u8) -> bool {
    axes & 0xf0 != 0
}

impl VectorTrack {
    /// Reads a track. The lower four bits of `axes` say which axes are fixed, the upper four which move. Those that do
    /// neither are at `rest`.
    fn read(reader: &mut Reader, precision: u8, axes: u8, rest: f32) -> Result<Self> {
        if axes == 0 {
            return Ok(Self { axes: [Axis::Fixed(rest); 3], curve: None });
        }
        if axes & axes >> 4 & 0b111 != 0 {
            return Err(reader.invalid("an axis cannot be fixed and move"));
        }
        let precision = match precision {
            0 => Precision::Bits8,
            1 => Precision::Bits16,
            _ => return Err(reader.invalid(format!("there is no precision {precision}"))),
        };
        let knots = moves(axes).then(|| Knots::read(reader)).transpose()?;
        align(reader, 4)?;
        let mut track = Self { axes: [Axis::Fixed(rest); 3], curve: None };
        for (index, axis) in track.axes.iter_mut().enumerate() {
            if axes >> index & 1 == 1 {
                *axis = Axis::Fixed(reader.read()?);
            } else if axes >> (index + 4) & 1 == 1 {
                let [low, high] = reader.read()?;
                *axis = Axis::Moving { low, high };
            }
        }
        if let Some(knots) = knots {
            align(reader, 2)?;
            track.curve = Some((knots.with_points(reader, track.moving() * precision.size())?, precision));
        }
        align(reader, 4)?;
        Ok(track)
    }

    /// How many axes move.
    fn moving(&self) -> usize {
        self.axes.iter().filter(|axis| matches!(axis, Axis::Moving { .. })).count()
    }

    fn at(&self, data: &[u8], time: f32) -> Vec3 {
        let mut parts = [0.0; 3];
        if let Some((curve, precision)) = self.curve {
            let moving = self.moving();
            let Weights { first, count, weights } = curve.weights(data, time, moving * precision.size());
            for (point, weight) in weights[..count].iter().enumerate() {
                for (axis, part) in parts[..moving].iter_mut().enumerate() {
                    *part += weight * precision.part(&data[first..], point * moving + axis);
                }
            }
        }
        let mut parts = parts.into_iter();
        Vec3::from_array(self.axes.map(|axis| match axis {
            Axis::Fixed(value) => value,
            Axis::Moving { low, high } => low + parts.next().unwrap_or_default() * (high - low),
        }))
    }
}

impl Precision {
    /// How many bytes a number has.
    fn size(self) -> usize {
        match self {
            Self::Bits8 => 1,
            Self::Bits16 => 2,
        }
    }

    /// The number with this index, from 0 to 1.
    fn part(self, data: &[u8], index: usize) -> f32 {
        match self {
            Self::Bits8 => f32::from(data[index]) / f32::from(u8::MAX),
            Self::Bits16 => f32::from(u16::from_le_bytes([data[index * 2], data[index * 2 + 1]])) / f32::from(u16::MAX),
        }
    }
}

impl RotationTrack {
    /// Reads a track. Bits as for [`VectorTrack::read`], but a rotation is fixed or moves as a whole.
    fn read(reader: &mut Reader, packing: u8, axes: u8) -> Result<Self> {
        let packing = Packing::new(packing)
            .ok_or_else(|| reader.invalid(format!("there is no packing {packing} for rotations")))?;
        let track = if moves(axes) {
            let knots = Knots::read(reader)?;
            align(reader, packing.alignment())?;
            Self::Moving(knots.with_points(reader, packing.size())?, packing)
        } else if axes != 0 {
            align(reader, packing.alignment())?;
            Self::Fixed(packing.unpack(reader.bytes(packing.size())?))
        } else {
            Self::Fixed(Quat::IDENTITY)
        };
        align(reader, 4)?;
        Ok(track)
    }

    /// The rotation at a time. Between two points it is a little shorter than 1, as in the original.
    fn at(&self, data: &[u8], time: f32) -> Quat {
        match *self {
            Self::Fixed(rotation) => rotation,
            Self::Moving(curve, packing) => {
                let size = packing.size();
                let Weights { first, count, weights } = curve.weights(data, time, size);
                let points = data[first..].chunks_exact(size).zip(&weights[..count]);
                points.fold(Quat::from_array([0.0; 4]), |sum, (point, &weight)| sum + packing.unpack(point) * weight)
            }
        }
    }
}

/// The start of a [`Curve`], whose points come later.
#[derive(Clone, Copy, Debug)]
struct Knots {
    degree: u8,
    count: usize,
    place: usize,
}

impl Knots {
    fn read(reader: &mut Reader) -> Result<Self> {
        let count = usize::from(reader.read::<u16>()?) + 1;
        let degree: u8 = reader.read()?;
        let place = reader.position();
        let size = usize::from(degree);
        let knots = reader.bytes(count + size + 1)?;
        // A time lies between two different knots then, and nothing is divided by 0.
        let is_usable = (1..=3).contains(&size)
            && count > size
            && knots.is_sorted()
            && knots[size] < knots[size + 1]
            && knots[count - 1] < knots[count];
        if is_usable { Ok(Self { degree, count, place }) } else { Err(reader.invalid("a curve with unusable knots")) }
    }

    /// The curve with its points, which come next and have this many bytes each.
    fn with_points(self, reader: &mut Reader, size: usize) -> Result<Curve> {
        let points = reader.position();
        reader.bytes(self.count * size)?;
        Ok(Curve { degree: self.degree, count: self.count, knots: self.place, points })
    }
}

impl Curve {
    /// Which points count at a time, if each has `size` bytes. Uses the formula of de Boor.
    fn weights(&self, data: &[u8], time: f32, size: usize) -> Weights {
        let degree = usize::from(self.degree);
        let knots = &data[self.knots..][..self.count + degree + 1];
        let knot = |index: usize| f32::from(knots[index]);
        // The last knot that is not after the time. Before the first span and after the last, these two go on.
        let span = degree + knots[degree + 1..self.count].partition_point(|&knot| f32::from(knot) <= time);

        let mut weights = [1.0, 0.0, 0.0, 0.0];
        for step in 1..=degree {
            let mut carried = 0.0;
            for (index, weight) in weights[..step].iter_mut().enumerate() {
                let (from, to) = (knot(span + 1 + index - step), knot(span + 1 + index));
                let share = *weight / (to - from);
                *weight = carried + (to - time) * share;
                carried = (time - from) * share;
            }
            weights[step] = carried;
        }
        Weights { first: self.points + (span - degree) * size, count: degree + 1, weights }
    }
}

#[cfg(test)]
mod tests {
    use f4_core::random::Random;
    use f4_formats::reader::Reader;
    use glam::{Quat, Vec3};

    use super::{Counts, Layout, Moment, Spline, VectorTrack};

    const LAYOUT: Layout = Layout { frames_in_block: 4, header: 8, blocks: vec![], numbers: vec![] };

    /// One block for five frames, with a track for a bone and one for a number.
    fn block() -> Vec<u8> {
        /// Three points in a straight line each, at the frames 0, 2 and 4.
        const KNOTS: [u8; 8] = [2, 0, 1, 0, 0, 2, 4, 4];
        [
            // Translations of 16 bits, rotations in 5 bytes. X moves and y is fixed, and so on. The number is fixed.
            &[0b0100_0101, 0b0001_0010, 0b1111_0000, 0, 0b0000_0011, 0xaa, 0xaa, 0xaa][..],
            &KNOTS,
            &10_f32.to_le_bytes(),
            &20_f32.to_le_bytes(),
            &5_f32.to_le_bytes(),
            &[0, 0, 0xff, 0xff, 0, 0, 0xaa, 0xaa],
            &KNOTS,
            // No rotation, half a turn about x, and none again.
            &[0xff, 0xf7, 0x7f, 0xff, 0x37],
            &[0xff, 0xf7, 0x7f, 0xff, 0x07],
            &[0xff, 0xf7, 0x7f, 0xff, 0x37],
            &[0xaa],
            &1.5_f32.to_le_bytes(),
        ]
        .concat()
    }

    fn read(data: &[u8], frames: usize, blocks: Vec<usize>) -> f4_formats::Result<Spline> {
        let layout = Layout { numbers: vec![60; blocks.len()], blocks, ..LAYOUT };
        Spline::new(data.into(), &layout, Counts { frames, transforms: 1, numbers: 1 })
    }

    #[test]
    fn placements_follow_their_curves() {
        let data = block();
        assert_eq!(data.len(), 64);
        let animation = read(&data, 5, vec![0]).unwrap();
        for (frame, part, x) in [(0, 0.0, 10.0), (1, 0.0, 15.0), (2, 0.0, 20.0), (3, 0.5, 12.5), (3, 1.0, 10.0)] {
            let [place] = *animation.transforms(Moment { frame, part }) else { panic!("one track") };
            assert_eq!((place.translation, place.scale), (Vec3::new(x, 5.0, 0.0), Vec3::ONE), "{frame} and {part}");
            // The rotation goes along with x. Between two points it is shorter than 1.
            let turned = (x - 10.0) / 10.0;
            assert!(place.rotation.abs_diff_eq(Quat::from_xyzw(turned, 0.0, 0.0, 1.0 - turned), 1e-6), "{place:?}");
        }
        assert_eq!(animation.numbers(Moment { frame: 2, part: 0.5 }), [1.5]);
    }

    #[test]
    fn a_block_ends_where_the_next_begins() {
        let mut second = block();
        second[16..20].copy_from_slice(&0_f32.to_le_bytes());
        let data = [block(), second].concat();
        let animation = read(&data, 9, vec![0, 64]).unwrap();
        let x = |frame, part| animation.transforms(Moment { frame, part })[0].translation.x;
        assert_eq!([x(3, 0.5), x(4, 0.0), x(6, 0.0), x(7, 1.0)], [12.5, 0.0, 20.0, 0.0]);
        // Nine frames do not fit into one block.
        assert!(read(&data, 9, vec![0]).is_err());
        assert!(read(&data, 5, vec![64]).is_ok());
        assert!(read(&data, 5, vec![usize::MAX]).is_err());
    }

    #[test]
    fn curves_of_degree_3_are_smooth() {
        // With four points, this is a curve of Bézier. In the middle its points count 1, 3, 3 and 1 parts of 8.
        let knots = [3, 0, 3, 0, 0, 0, 0, 4, 4, 4, 4, 0xaa];
        let data = [&knots[..], &0_f32.to_le_bytes(), &8_f32.to_le_bytes(), &[0, 255, 0, 255]].concat();
        let track = VectorTrack::read(&mut Reader::new(&data), 0, 0b0100_0000, 1.0).unwrap();
        assert!(track.at(&data, 2.0).abs_diff_eq(Vec3::new(1.0, 1.0, 4.0), 1e-6));
        assert!(track.at(&data, 1.0).abs_diff_eq(Vec3::new(1.0, 1.0, 8.0 * (27.0 + 1.0) / 64.0), 1e-6));
        assert!(track.at(&data, 4.0).abs_diff_eq(Vec3::new(1.0, 1.0, 8.0), 1e-6));
    }

    #[test]
    fn unusable_curves_are_errors() {
        let error = |change: &dyn Fn(&mut Vec<u8>)| {
            let mut data = block();
            change(&mut data);
            read(&data, 5, vec![0]).unwrap_err().to_string()
        };
        assert!(error(&|data| data[10] = 4).contains("knots"), "a degree of 4");
        assert!(error(&|data| data[13] = 9).contains("knots"), "not in order");
        assert!(error(&|data| data[14] = 2).contains("knots"), "no time before the last knot");
        assert!(error(&|data| data[0] |= 3).contains("precision"));
        assert!(error(&|data| data[0] = 0b0001_1101).contains("packing"));
        assert!(error(&|data| data[1] = 0b0001_0001).contains("fixed and move"));
        assert!(error(&|data| data.truncate(50)).contains("left"));
    }

    #[test]
    fn broken_blocks_never_panic() {
        let mut random = Random::new(1);
        let mut sampled = 0;
        for _ in 0..20_000 {
            let mut data = block();
            for _ in 0..=random.below(3) {
                let place = random.below(64) as usize;
                data[place] = random.number() as u8;
            }
            let Ok(animation) = read(&data, 5, vec![0]) else { continue };
            sampled += 1;
            for (frame, part) in [(0, 0.0), (1, 0.7), (3, 1.0)] {
                animation.transforms(Moment { frame, part });
                animation.numbers(Moment { frame, part });
            }
        }
        assert!(sampled > 1_000, "only {sampled} could be read");
    }
}
