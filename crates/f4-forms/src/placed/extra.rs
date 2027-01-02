//! What is needed of a thing to draw it from far away.

use f4_formats::{
    Result,
    plugin::{Fields, Record},
};
use glam::Vec3;

use crate::{
    Any, Link,
    record::{Field, Origin},
};

/// A thing in the distance, as the program that made such views kept it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FarThing {
    /// What it is one of.
    pub base: Link<Any>,
    /// Where it is, in whole game units.
    pub position: Vec3,
    /// How it is turned around each axis, in radians.
    pub angle: Vec3,
    /// How large it is, in whole hundredths.
    pub scale: f32,
    /// Where the land below it looks, with each side from 0 to [`MOST`](Self::MOST) instead of from -1 to 1.
    pub normal: Vec3,
}

impl FarThing {
    /// The greatest part of a whole number that is surely kept in a large one.
    pub const MOST: f32 = 0.97;

    /// Reads it from the record of something that was placed. Nothing if the record does not say what it is.
    ///
    /// What comes after the place does not count, as in the original.
    ///
    /// # Errors
    ///
    /// If the record cannot be unpacked, or its fields are broken.
    pub fn read(record: &Record<'_>, origin: Origin<'_>) -> Result<Option<Self>> {
        let (mut base, mut scale) = (None, 1.0_f32);
        let mut place = [[0.0; 3]; 2];
        let mut normal = [0.0, 0.0, Self::MOST];
        for field in Fields::new(&record.data()?) {
            let field = field?;
            let mut field = Field::new(field.tag, field.data, record.version, origin);
            match &field.tag.0 {
                b"NAME" => base = field.link(),
                b"XLOD" => field.set_all(&mut normal),
                b"XSCL" => field.set(&mut scale),
                b"DATA" => {
                    field.set_all(place.as_flattened_mut());
                    break;
                }
                _ => {}
            }
        }
        let [position, angle] = place.map(Vec3::from_array);
        Ok(base.map(|base| Self {
            base,
            position: position.trunc(),
            angle,
            scale: (scale * 100.0).floor(),
            normal: Vec3::from(normal.map(|side| ((side + 1.0) * 0.5).min(Self::MOST))),
        }))
    }

    /// The place and the size as the graphics card gets them: the parts behind the point are the direction of the land,
    /// and how strong the color is, which is always the same.
    pub fn packed(&self) -> [f32; 4] {
        let Vec3 { x, y, z } = self.position + self.normal;
        [x, y, z, self.scale + Self::MOST]
    }
}
