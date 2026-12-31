//! The ground of a square of land.
//!
//! [`Forms`](crate::store::Forms) does not have it, because all of it together would need much memory. The original also
//! only loads what is near.

use f4_formats::plugin::Tag;

use crate::{FormType, Link, landscape::GroundTexture, record::Field};

/// The ground of a square of land.
///
/// It has [`WIDTH`](Self::WIDTH) by [`WIDTH`](Self::WIDTH) points, row after row from south to north, and each row from
/// west to east.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Land {
    /// Bits such as [`HAS_HEIGHTS`](Self::HAS_HEIGHTS).
    pub flags: u32,
    /// How high it is, or nothing if it is as high as its world says.
    pub heights: Option<Heights>,
    /// Which way it faces at each point, where 127 is a length of 1, or nothing if that is up.
    pub normals: Option<Vec<[i8; 3]>>,
    /// Red, green and blue for each point, or nothing if it is white.
    pub colors: Option<Vec<[u8; 3]>>,
    /// What its south-west, south-east, north-west and north-east quarters are made of.
    pub quarters: [Quarter; 4],
    /// Shapes for collisions, in the format of the physics engine.
    pub collision: Vec<Vec<u8>>,
    /// The quarter and the layer that the next amounts are for.
    next_layer: Option<[usize; 2]>,
}

/// How high a [`Land`] is.
#[derive(Clone, Debug, PartialEq)]
pub struct Heights {
    /// The height of each point.
    pub points: Vec<f32>,
    /// The height from which the original counts all others, in the middle between the lowest and the highest.
    pub base: f32,
}

/// What a quarter of a [`Land`] is made of.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Quarter {
    /// The ground below all layers, or nothing for the default one.
    pub texture: Option<Link<GroundTexture>>,
    /// More ground on top of it.
    pub layers: [Option<Layer>; Self::LAYERS],
}

/// Ground on top of other ground.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// The ground, or nothing for the default one.
    pub texture: Option<Link<GroundTexture>>,
    /// How much of it each point of the quarter has, up to 255.
    pub amounts: Box<[u8; Quarter::POINTS]>,
}

impl Quarter {
    /// How many layers it can have.
    pub const LAYERS: usize = 12;
    /// How many points are in a row. Quarters share the points between them.
    pub const WIDTH: usize = 17;
    /// How many points it has.
    pub const POINTS: usize = Self::WIDTH * Self::WIDTH;
}

impl Land {
    /// It has heights and says which way it faces.
    pub const HAS_HEIGHTS: u32 = 1;
    /// It has colors.
    pub const HAS_COLORS: u32 = 2;
    /// Bits that the game itself changes when it loads land.
    const NOT_IN_RECORDS: u32 = 0x408;
    /// How many points are in a row.
    pub const WIDTH: usize = 33;
    /// How many points it has.
    pub const POINTS: usize = Self::WIDTH * Self::WIDTH;

    /// Which point of the land a point of one of its quarters is.
    pub fn point(quarter: usize, point: usize) -> usize {
        let [row, column] = [point / Quarter::WIDTH, point % Quarter::WIDTH];
        let [first_row, first_column] = [quarter / 2, quarter % 2].map(|place| place * (Quarter::WIDTH - 1));
        (first_row + row) * Self::WIDTH + first_column + column
    }

    /// Reads which quarter and which layer the next field is about, and the ground for it.
    fn read_ground(field: &mut Field<'_>) -> (Option<Link<GroundTexture>>, usize, usize) {
        let texture = field.link();
        // The second byte has no use.
        let [quarter, _] = field.number().unwrap_or([0_u8; 2]);
        let layer = field.number::<u16>().unwrap_or(0);
        (texture, quarter.into(), layer.into())
    }
}

impl Heights {
    /// Reads how much higher each point is than the one to the west of it. The first one of a row counts from the first
    /// one of the row before.
    fn read(field: &mut Field<'_>) -> Self {
        const STEP: f32 = 8.0;
        let mut first = field.number().unwrap_or(0.0);
        let mut points = Vec::with_capacity(Land::POINTS);
        let [mut lowest, mut highest] = [f32::MAX, f32::MIN];
        for _ in 0..Land::WIDTH {
            let mut height: f32 = first;
            for column in 0..Land::WIDTH {
                height += f32::from(field.number::<i8>().unwrap_or(0));
                if column == 0 {
                    first = height;
                }
                let point = height.trunc() * STEP;
                // The original does not look whether the first point is the highest one.
                if point < lowest {
                    lowest = point;
                } else if point > highest {
                    highest = point;
                }
                points.push(point);
            }
        }
        // Three bytes without a use.
        field.skip();
        Self { points, base: (highest + lowest) * 0.5 }
    }
}

impl Layer {
    fn read_amounts(&mut self, field: &mut Field<'_>) {
        while let (Some(point), Some(_), Some(amount)) =
            (field.number::<u16>(), field.number::<u16>(), field.number::<f32>())
        {
            // Some are in percent.
            let amount = if amount > 1.0 { amount * 0.01 } else { amount };
            if let Some(place) = self.amounts.get_mut(usize::from(point)) {
                // Numbers beyond that become 0 in the original.
                const LIMIT: f32 = i64::MAX as f32;
                let amount = amount * 255.0;
                *place = if amount > 0.0 && amount < LIMIT { amount as i64 as u8 } else { 0 };
            }
        }
    }
}

impl FormType for Land {
    const TAG: Tag = Tag(*b"LAND");

    fn again(&self) -> Self {
        Self { flags: self.flags, ..Self::default() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"DATA" => {
                field.set(&mut self.flags);
                self.flags &= !Self::NOT_IN_RECORDS;
            }
            b"VHGT" if self.flags & Self::HAS_HEIGHTS != 0 => self.heights = Some(Heights::read(field)),
            b"VNML" if self.flags & Self::HAS_HEIGHTS != 0 => {
                self.normals = Some((0..Self::POINTS).map(|_| field.number().unwrap_or([0; 3])).collect());
            }
            b"VCLR" if self.flags & Self::HAS_COLORS != 0 => {
                self.colors = Some((0..Self::POINTS).map(|_| field.number().unwrap_or([0; 3])).collect());
            }
            b"BTXT" => {
                let (texture, quarter, _) = Self::read_ground(field);
                if let Some(quarter) = self.quarters.get_mut(quarter) {
                    quarter.texture = texture;
                }
            }
            b"ATXT" => {
                let (texture, quarter, layer) = Self::read_ground(field);
                let layer = layer.min(Quarter::LAYERS - 1);
                self.next_layer = Some([quarter, layer]).filter(|&[quarter, _]| quarter < self.quarters.len());
                if let Some([quarter, layer]) = self.next_layer {
                    let layer = &mut self.quarters[quarter].layers[layer];
                    let amounts = layer.take().map_or_else(|| Box::new([0; Quarter::POINTS]), |old| old.amounts);
                    *layer = Some(Layer { texture, amounts });
                }
            }
            b"VTXT" => {
                if let Some([quarter, layer]) = self.next_layer.take()
                    && field.left().is_multiple_of(8)
                    && let Some(layer) = &mut self.quarters[quarter].layers[layer]
                {
                    layer.read_amounts(field);
                }
            }
            b"MPCD" => self.collision.push(field.rest().to_vec()),
            _ => {}
        }
    }

    fn finish(&mut self, _: u32) {
        self.next_layer = None;
    }
}
