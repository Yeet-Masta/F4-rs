//! Shapes in a fight.
//!
//! The original writes its memory as it is. What lies between two numbers there says nothing, and is kept as
//! `unknown_…` only so that the same bytes can be written again.

use crate::{
    Reader, Writer,
    fields::{Field, Kinds, Result, class, fields, kinds},
};

/// A shape, if there is one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape(pub Option<Solid>);

/// Stands where no shape is.
const NO_SHAPE: u32 = u32::MAX;

impl Field for Shape {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self(match Field::read(reader)? {
            NO_SHAPE => None,
            number => {
                SolidForm::check(number, reader)?;
                let (id, flags) = (Field::read(reader)?, Field::read(reader)?);
                Some(Solid { id, flags, form: SolidForm::read_contents(number, reader)? })
            }
        }))
    }

    fn write(&self, writer: &mut Writer<'_>) {
        let Some(Solid { id, flags, form }) = &self.0 else { return NO_SHAPE.write(writer) };
        form.number().write(writer);
        id.write(writer);
        flags.write(writer);
        form.write_contents(writer);
    }
}

/// A shape that is there.
#[derive(Clone, Debug, PartialEq)]
pub struct Solid {
    /// Its number among others.
    pub id: u16,
    /// The bits are those of the original: 1 for a place that nobody may go to, 2 for one that moves.
    pub flags: u8,
    /// What it is.
    pub form: SolidForm,
}

kinds! {
    /// What a shape is. All of them can move along a line, and some along two.
    pub enum SolidForm: u32 {
        /// A point.
        Point([f32; 3]) = class("Point"),
        /// A ball.
        Ball(Ball) = class("Sphere"),
        /// A line with everything that is near it.
        Capsule(Capsule) = class("Capsule"),
        /// A cone.
        Cone(Cone) = class("Cone"),
        /// A box along the axes of the world.
        AlignedBox(AlignedBox) = class("AABB"),
        /// A box.
        Box(OrientedBox) = class("Box"),
        /// Everything on one side of a plane.
        HalfSpace(HalfSpace) = class("HalfSpace"),
        /// A point along a line.
        PointOnce(Swept<[f32; 3]>) = class("Swept Point"),
        /// A ball along a line.
        BallOnce(Swept<Ball>) = class("Swept Sphere"),
        /// A capsule along a line.
        CapsuleOnce(Swept<Capsule>) = class("Swept Capsule"),
        /// A cone along a line.
        ConeOnce(Swept<Cone>) = class("Swept Cone"),
        /// A box along the axes of the world, along a line.
        AlignedBoxOnce(Swept<AlignedBox>) = class("Swept AABB"),
        /// A box along a line.
        BoxOnce(SweptBox<OrientedBox>) = class("Swept Box"),
        /// Everything on one side of a plane, along a line.
        HalfSpaceOnce(Swept<HalfSpace>) = class("Swept HalfSpace"),
        /// A point along two lines.
        PointTwice(Swept<Swept<[f32; 3]>>) = class("Swept2x Point"),
        /// A ball along two lines.
        BallTwice(Swept<Swept<Ball>>) = class("Swept2x Sphere"),
        /// A capsule along two lines.
        CapsuleTwice(Swept<Swept<Capsule>>) = class("Swept2x Capsule"),
        /// A cone along two lines.
        ConeTwice(Swept<Swept<Cone>>) = class("Swept2x Cone"),
        /// A box along the axes of the world, along two lines.
        AlignedBoxTwice(Swept<Swept<AlignedBox>>) = class("Swept2x AABB"),
        /// A box along two lines.
        BoxTwice(SweptBox<SweptBox<OrientedBox>>) = class("Swept2x Box"),
        /// Everything on one side of a plane, along two lines.
        HalfSpaceTwice(Swept<Swept<HalfSpace>>) = class("Swept2x HalfSpace"),
    }
}

fields! {
    /// A ball.
    pub struct Ball {
        /// Its middle.
        pub center: [f32; 3],
        /// Its radius.
        pub radius: f32,
    }

    /// A part of a line.
    pub struct Segment {
        /// Where it begins.
        pub start: [f32; 3],
        /// The way from there to its end.
        pub vector: [f32; 3],
        /// The square of its length.
        pub length_squared: f32,
    }

    /// A line with everything that is near it.
    pub struct Capsule {
        /// The line.
        pub segment: Segment,
        /// How far around it.
        pub radius: f32,
    }

    /// A cone.
    pub struct Cone {
        /// The line in its middle.
        pub segment: Segment,
        /// How far around that it goes at the start.
        pub start_radius: f32,
        /// The same at the end.
        pub end_radius: f32,
    }

    /// A box along the axes of the world.
    pub struct AlignedBox {
        /// Its lowest corner.
        pub min: [f32; 3],
        /// Its highest corner.
        pub max: [f32; 3],
    }

    /// A box.
    pub struct OrientedBox {
        /// What lies in front of it.
        pub unknown_start: [u32; 3],
        /// Its axes. The fourth number of each says nothing.
        pub axes: [[f32; 4]; 3],
        /// Its middle.
        pub center: [f32; 3],
        /// Half of its size along each axis.
        pub half_size: [f32; 3],
        /// What lies behind it.
        pub unknown_end: [u32; 2],
    }

    /// Everything on one side of a plane.
    pub struct HalfSpace {
        /// The direction away from it.
        pub normal: [f32; 3],
        /// Where the plane is along that.
        pub distance: f32,
        /// A point on the plane.
        pub point: [f32; 3],
    }
}

/// Something that moves along a line.
#[derive(Clone, Debug, PartialEq)]
pub struct Swept<T> {
    /// The number, the kind and the flags of what is inside, which say nothing new.
    pub unknown_head: u32,
    /// What moves.
    pub inside: T,
    /// The line.
    pub path: [f32; 3],
}

impl<T: Field> Field for Swept<T> {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { unknown_head: Field::read(reader)?, inside: Field::read(reader)?, path: Field::read(reader)? })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.unknown_head.write(writer);
        self.inside.write(writer);
        self.path.write(writer);
    }
}

/// A box that moves along a line. Boxes begin and end where the address is a multiple of 16.
#[derive(Clone, Debug, PartialEq)]
pub struct SweptBox<T> {
    /// What lies in front of it.
    pub unknown_start: [u32; 3],
    /// The box and its line.
    pub swept: Swept<T>,
    /// What lies behind it.
    pub unknown_end: u32,
}

impl<T: Field> Field for SweptBox<T> {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { unknown_start: Field::read(reader)?, swept: Field::read(reader)?, unknown_end: Field::read(reader)? })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.unknown_start.write(writer);
        self.swept.write(writer);
        self.unknown_end.write(writer);
    }
}
