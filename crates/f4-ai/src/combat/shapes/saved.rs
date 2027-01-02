//! Shapes in a save.
//!
//! The game writes its memory as it is, so there are gaps in between, and the kind of a shape stands there again for what
//! is inside of it. The game does not look at either when it loads, nor does this.

use f4_core::{crc::crc32, maths::Plane, maths::Sphere};
use f4_formats::{
    Result,
    reader::{self, Number},
};
use f4_save::{Reader, Writer};
use glam::Vec3;

use super::{AlignedBox, Capsule, Cone, Group, HalfSpace, Member, OrientedBox, Segment, Shape, Solid, Sweep};

/// The kinds of solids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Point,
    Ball,
    Capsule,
    Cone,
    AlignedBox,
    Box,
    HalfSpace,
}

/// How often a solid is swept, and how the names of such shapes begin.
const SWEEPS: [&str; 3] = ["", "Swept ", "Swept2x "];

/// Stands where no shape is.
const NO_SHAPE: u32 = u32::MAX;

/// Flags of a shape.
const IS_FORBIDDEN: u8 = 1;
const IS_MOVING: u8 = 2;

impl Kind {
    const ALL: [Self; 7] =
        [Self::Point, Self::Ball, Self::Capsule, Self::Cone, Self::AlignedBox, Self::Box, Self::HalfSpace];

    fn of(solid: &Solid) -> Self {
        match solid {
            Solid::Point(_) => Self::Point,
            Solid::Ball(_) => Self::Ball,
            Solid::Capsule(_) => Self::Capsule,
            Solid::Cone(_) => Self::Cone,
            Solid::AlignedBox(_) => Self::AlignedBox,
            Solid::Box(_) => Self::Box,
            Solid::HalfSpace(_) => Self::HalfSpace,
        }
    }

    /// The name that the game gives it.
    fn name(self) -> &'static str {
        match self {
            Self::Point => "Point",
            Self::Ball => "Sphere",
            Self::Capsule => "Capsule",
            Self::Cone => "Cone",
            Self::AlignedBox => "AABB",
            Self::Box => "Box",
            Self::HalfSpace => "HalfSpace",
        }
    }

    /// The number of a shape in a save, which is the checksum of its name.
    fn saved_number(self, sweeps: usize) -> u32 {
        crc32(0, SWEEPS[sweeps].bytes().chain(self.name().bytes()))
    }

    /// The number that a shape has while the game runs: on its own, and swept once. Saves have it only for what is inside
    /// of a swept shape.
    fn numbers_in_memory(self) -> [u8; 2] {
        match self {
            Self::Point => [0, 11],
            Self::Ball => [1, 3],
            Self::Capsule => [2, 9],
            Self::Cone => [4, 5],
            Self::AlignedBox => [6, 12],
            Self::Box => [7, 10],
            Self::HalfSpace => [8, 13],
        }
    }

    /// Where its data has to begin and end: at a multiple of this.
    fn alignment(self) -> usize {
        match self {
            Self::Box => 16,
            Self::Point | Self::Ball | Self::Capsule | Self::Cone | Self::AlignedBox | Self::HalfSpace => 4,
        }
    }
}

impl Sweep {
    fn count(self) -> usize {
        match self {
            Self::None => 0,
            Self::Once(_) => 1,
            Self::Twice(..) => 2,
        }
    }
}

impl Group {
    /// Writes all members.
    pub fn save(&self, writer: &mut Writer<'_>) {
        save_count(self.members.len(), writer);
        for member in &self.members {
            member.save(writer);
        }
    }

    /// Reads what [`Self::save`] wrote.
    ///
    /// # Errors
    ///
    /// If there is not enough data, or it has a shape that is not known.
    pub fn load(reader: &mut Reader<'_>) -> Result<Self> {
        let mut members = Vec::new();
        for _ in 0..load_count(reader)? {
            members.extend(Member::load(reader)?);
        }
        Ok(Self { members })
    }
}

/// The lowest two bits of a count say how long it is: 0 for one byte, 1 for two and 2 for four.
fn save_count(count: usize, writer: &mut Writer<'_>) {
    match count << 2 {
        short @ 0..=0xff => writer.bytes([short as u8]),
        middle @ 0x100..=0xffff => writer.bytes((middle as u16 | 1).to_le_bytes()),
        long => writer.bytes((long as u32 | 2).to_le_bytes()),
    }
}

/// Reads what [`save_count`] wrote. The game never writes the length 3.
fn load_count(reader: &mut Reader<'_>) -> Result<u32> {
    let first: u8 = reader.read()?;
    let mut bytes = [first, 0, 0, 0];
    match first & 3 {
        0 => {}
        1 => bytes[1] = reader.read()?,
        2 => bytes[1..].copy_from_slice(reader.bytes(3)?),
        _ => return Err(reader::Reader::new(&[first]).invalid("no count is this long")),
    }
    Ok(u32::from_le_bytes(bytes) >> 2)
}

impl Member {
    /// Writes the shape with its number. A shape that is in no group is written like this too, with the number 0.
    pub fn save(&self, writer: &mut Writer<'_>) {
        let Self { id, shape: Shape { solid, sweep, is_moving }, is_forbidden } = *self;
        let flags = if is_forbidden { IS_FORBIDDEN } else { 0 } | if is_moving { IS_MOVING } else { 0 };
        writer.bytes(Kind::of(&solid).saved_number(sweep.count()).to_le_bytes());
        writer.bytes(id.to_le_bytes());
        writer.bytes([flags]);

        // The game leaves out the beginning, as that is what was just written.
        let mut memory = Memory(vec![0; Memory::HEAD]);
        memory.shape(&solid, sweep);
        writer.bytes(&memory.0[Memory::HEAD..]);
    }

    /// Reads what [`Self::save`] wrote. Where the game had no shape, there is none here either.
    ///
    /// # Errors
    ///
    /// If there is not enough data, or the shape is not known.
    pub fn load(reader: &mut Reader<'_>) -> Result<Option<Self>> {
        let mut number = reader::Reader::new(reader.bytes(size_of::<u32>())?);
        let saved: u32 = number.read()?;
        if saved == NO_SHAPE {
            return Ok(None);
        }
        let mut shapes = Kind::ALL.into_iter().flat_map(|kind| (0..SWEEPS.len()).map(move |sweeps| (kind, sweeps)));
        let Some((kind, sweeps)) = shapes.find(|(kind, sweeps)| kind.saved_number(*sweeps) == saved) else {
            return Err(number.invalid(format!("no kind of shape has the number {saved:08x}")));
        };
        let id = reader.read()?;
        let flags: u8 = reader.read()?;
        let (solid, sweep) = Fields { reader, position: Memory::HEAD }.shape(kind, sweeps)?;
        let shape = Shape { solid, sweep, is_moving: flags & IS_MOVING != 0 };
        Ok(Some(Self { id, shape, is_forbidden: flags & IS_FORBIDDEN != 0 }))
    }
}

/// A shape as the game has it in memory.
struct Memory(Vec<u8>);

impl Memory {
    /// Each shape begins with its number in a group, its kind and its flags.
    const HEAD: usize = 4;

    fn align(&mut self, kind: Kind) {
        self.0.resize(self.0.len().next_multiple_of(kind.alignment()), 0);
    }

    fn numbers<const N: usize>(&mut self, numbers: impl Into<[f32; N]>) {
        self.0.extend(numbers.into().into_iter().flat_map(f32::to_le_bytes));
    }

    /// Writes what follows the beginning of a shape.
    fn shape(&mut self, solid: &Solid, sweep: Sweep) {
        let kind = Kind::of(solid);
        let [alone, swept] = kind.numbers_in_memory();
        self.align(kind);
        match sweep {
            Sweep::None => self.solid(solid),
            Sweep::Once(path) => self.swept(solid, Sweep::None, alone, path),
            Sweep::Twice(first, path) => self.swept(solid, Sweep::Once(first), swept, path),
        }
        self.align(kind);
    }

    /// Writes a shape that is swept along one more line.
    fn swept(&mut self, solid: &Solid, before: Sweep, number: u8, path: Vec3) {
        // What is inside is in no group and does not move by itself.
        self.0.extend([0, 0, number, 0]);
        self.shape(solid, before);
        self.numbers(path);
    }

    fn solid(&mut self, solid: &Solid) {
        match solid {
            Solid::Point(point) => self.numbers(*point),
            Solid::Ball(ball) => {
                self.numbers(ball.center);
                self.numbers([ball.radius]);
            }
            Solid::Capsule(capsule) => {
                self.segment(&capsule.segment);
                self.numbers([capsule.radius]);
            }
            Solid::Cone(cone) => {
                self.segment(&cone.segment);
                self.numbers([cone.start_radius, cone.end_radius]);
            }
            Solid::AlignedBox(solid) => {
                self.numbers(solid.min);
                self.numbers(solid.max);
            }
            Solid::Box(solid) => {
                for axis in solid.axes {
                    self.numbers(axis.extend(0.0));
                }
                self.numbers(solid.center);
                self.numbers(solid.half_size);
            }
            Solid::HalfSpace(solid) => {
                self.numbers(solid.plane.normal.extend(solid.plane.distance));
                self.numbers(solid.point);
            }
        }
    }

    fn segment(&mut self, segment: &Segment) {
        self.numbers(segment.start);
        self.numbers(segment.vector);
        self.numbers([segment.length_squared]);
    }
}

/// Reads what [`Memory`] has, from `position` on.
struct Fields<'r, 'a> {
    reader: &'r mut Reader<'a>,
    position: usize,
}

impl Fields<'_, '_> {
    fn skip(&mut self, count: usize) -> Result<()> {
        self.position += count;
        self.reader.bytes(count).map(drop)
    }

    fn align(&mut self, kind: Kind) -> Result<()> {
        self.skip(self.position.next_multiple_of(kind.alignment()) - self.position)
    }

    fn read<T: Number>(&mut self) -> Result<T> {
        self.position += size_of::<T>();
        self.reader.read()
    }

    fn vector(&mut self) -> Result<Vec3> {
        self.read().map(Vec3::from_array)
    }

    /// Reads a shape, whose own beginning was read before.
    fn shape(&mut self, kind: Kind, sweeps: usize) -> Result<(Solid, Sweep)> {
        self.align(kind)?;
        let shape = if sweeps == 0 {
            (self.solid(kind)?, Sweep::None)
        } else {
            self.skip(Memory::HEAD)?;
            let (solid, before) = self.shape(kind, sweeps - 1)?;
            let path = self.vector()?;
            (solid, if let Sweep::Once(first) = before { Sweep::Twice(first, path) } else { Sweep::Once(path) })
        };
        self.align(kind)?;
        Ok(shape)
    }

    fn solid(&mut self, kind: Kind) -> Result<Solid> {
        Ok(match kind {
            Kind::Point => Solid::Point(self.vector()?),
            Kind::Ball => Solid::Ball(Sphere { center: self.vector()?, radius: self.read()? }),
            Kind::Capsule => Solid::Capsule(Capsule { segment: self.segment()?, radius: self.read()? }),
            Kind::Cone => {
                Solid::Cone(Cone { segment: self.segment()?, start_radius: self.read()?, end_radius: self.read()? })
            }
            Kind::AlignedBox => Solid::AlignedBox(AlignedBox { min: self.vector()?, max: self.vector()? }),
            Kind::Box => {
                let mut axes = [Vec3::ZERO; 3];
                for axis in &mut axes {
                    *axis = self.vector()?;
                    self.skip(size_of::<f32>())?;
                }
                Solid::Box(OrientedBox { axes, center: self.vector()?, half_size: self.vector()? })
            }
            Kind::HalfSpace => {
                let plane = Plane { normal: self.vector()?, distance: self.read()? };
                Solid::HalfSpace(HalfSpace { plane, point: self.vector()? })
            }
        })
    }

    fn segment(&mut self) -> Result<Segment> {
        Ok(Segment { start: self.vector()?, vector: self.vector()?, length_squared: self.read()? })
    }
}

#[cfg(test)]
mod tests {
    use f4_core::maths::Sphere;
    use f4_save::{FormNumbers, Reader, Writer};
    use glam::Vec3;

    use super::{load_count, save_count};
    use crate::combat::shapes::{Group, Member, Shape, Solid, Sweep};

    fn saved(group: &Group) -> Vec<u8> {
        let mut forms = FormNumbers::default();
        let mut writer = Writer::new(&mut forms);
        group.save(&mut writer);
        writer.finish()
    }

    #[test]
    fn shapes_are_saved_as_the_game_has_them() {
        let ball = Solid::Ball(Sphere { center: Vec3::new(1.0, 2.0, -2.0), radius: 0.5 });
        let twice = Shape { sweep: Sweep::Twice(Vec3::X, Vec3::Y), is_moving: true, ..Solid::Point(Vec3::Z).into() };
        let group = Group {
            members: vec![
                Member { id: 0x1234, shape: ball.into(), is_forbidden: true },
                Member { id: 0, shape: twice, is_forbidden: false },
            ],
        };
        // Worked out by hand, but for the checksums of "Sphere" and "Swept2x Point", which are from another program.
        #[rustfmt::skip]
        let expected = [
            2 << 2,
            0x12, 0xc2, 0x97, 0xe3, 0x34, 0x12, 1, 0, 0, 0x80, 0x3f, 0, 0, 0, 0x40, 0, 0, 0, 0xc0, 0, 0, 0, 0x3f,
            0xb8, 0xfa, 0x92, 0x31, 0, 0, 2, 0, 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x80, 0x3f,
            0, 0, 0x80, 0x3f, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x80, 0x3f, 0, 0, 0, 0,
        ];
        assert_eq!(saved(&group), expected);
        let forms = FormNumbers::default();
        let mut reader = Reader::new(&expected, &forms, 0);
        assert_eq!(Group::load(&mut reader).unwrap(), group);
        reader.finish().unwrap();
    }

    #[test]
    fn places_without_a_shape_are_left_out() {
        let forms = FormNumbers::default();
        assert_eq!(Group::load(&mut Reader::new(&[4, 0xff, 0xff, 0xff, 0xff], &forms, 0)).unwrap(), Group::default());
    }

    #[test]
    fn broken_data_is_an_error() {
        let forms = FormNumbers::default();
        for broken in [&[][..], &[1], &[3], &[4], &[4, 1, 2, 3, 4], &[4, 0x12, 0xc2, 0x97, 0xe3, 0, 0, 0, 0]] {
            assert!(Group::load(&mut Reader::new(broken, &forms, 0)).is_err(), "{broken:?}");
        }
    }

    #[test]
    fn counts_take_as_few_bytes_as_they_can() {
        let cases: [(usize, &[u8]); 5] = [
            (63, &[0xfc]),
            (64, &[1, 1]),
            (0x3fff, &[0xfd, 0xff]),
            (0x4000, &[2, 0, 1, 0]),
            (0x3fff_ffff, &[0xfe, 0xff, 0xff, 0xff]),
        ];
        for (count, bytes) in cases {
            let mut forms = FormNumbers::default();
            let mut writer = Writer::new(&mut forms);
            save_count(count, &mut writer);
            assert_eq!(writer.finish(), bytes, "{count}");
            assert_eq!(load_count(&mut Reader::new(bytes, &forms, 0)).unwrap() as usize, count);
        }
    }
}
