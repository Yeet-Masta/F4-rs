//! The drops or flakes themselves: small squares in a box, each with a picture of its texture.

use f4_core::{maths::Sphere, random::Random};
use f4_formats::nif::shape::{VertexLayout, VertexPart};
use glam::{Mat2, Vec2, Vec3};
use half::f16;
use wgpu::Device;

use crate::mesh::Mesh;

/// How many copies of the same box there can be, each shifted in another way.
pub const COPIES: usize = 40;

/// What all drops or flakes of a kind have in common.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// Half the width and half the height of one. They are parts of the picture at a distance of 1.
    pub half_size: Vec2,
    /// The least and the greatest distance of its middle from the point around which it turns.
    pub middle: [f32; 2],
    /// From how large an angle its first turn is chosen, in degrees.
    pub start_turn: f32,
    /// How many pictures the texture has side by side, and one below the other.
    pub pictures: [u32; 2],
    /// How long each side of the box is.
    pub box_size: f32,
}

/// Drops or flakes in a box. The same box is drawn several times, and repeats in all directions.
#[derive(Clone, Debug, PartialEq)]
pub struct Cards {
    /// The corners, as [`Self::LAYOUT`] has them.
    pub corners: Vec<u8>,
    /// Which corners belong together.
    pub triangles: Vec<[u16; 3]>,
    /// How far each copy is shifted.
    pub shifts: [Vec3; COPIES],
}

impl Cards {
    /// How many there are along each side of the box.
    const SIDE: u16 = 10;

    /// The parts of a corner, all as 16-bit floats: its place in the box, that in the texture, and then how far the corner
    /// and the middle of its square are from that place on the picture.
    pub const LAYOUT: VertexLayout = {
        const WORDS: u64 = 5;
        /// Each part with the word at which it starts.
        const PARTS: [(VertexPart, u64); 3] =
            [(VertexPart::Position, 0), (VertexPart::Texture, 2), (VertexPart::SecondTexture, 3)];
        let mut bits = WORDS;
        let mut index = 0;
        while index < PARTS.len() {
            let (part, word) = PARTS[index];
            let part = part as u64;
            bits |= word << (4 + part * 4) | 1 << (44 + part);
            index += 1;
        }
        VertexLayout { bits }
    };

    /// Puts them anywhere in the box, but so that no part of it is empty.
    pub fn new(shape: &Shape, random: &mut Random) -> Self {
        let places =
            (0..Self::SIDE).flat_map(|x| (0..Self::SIDE).flat_map(move |y| (0..Self::SIDE).map(move |z| [x, y, z])));
        let corners = places.flat_map(|place| corners(shape, place, random)).flat_map(f16::to_le_bytes).collect();
        let triangles = (0..Self::SIDE.pow(3))
            .flat_map(|card| [[1, 0, 2], [2, 0, 3]].map(|triangle: [u16; 3]| triangle.map(|corner| card * 4 + corner)));
        Self {
            corners,
            triangles: triangles.collect(),
            shifts: std::array::from_fn(|_| {
                let [z, y, x] = std::array::from_fn(|_| random.unit() * shape.box_size);
                Vec3::new(x, y, z)
            }),
        }
    }

    /// Puts them on the graphics card.
    pub fn mesh(&self, device: &Device) -> Mesh {
        // They are around the camera wherever it is.
        let everywhere = Sphere { center: Vec3::ZERO, radius: f32::INFINITY };
        Mesh::from_corners(device, &self.corners, &self.triangles, Self::LAYOUT, everywhere)
    }
}

/// The numbers of the four corners of a drop or flake. `place` says which of the small boxes in the box it is in.
fn corners(shape: &Shape, place: [u16; 3], random: &mut Random) -> impl Iterator<Item = f16> + use<> {
    /// The corners of a square, from its upper right one on.
    const SQUARE: [Vec2; 4] = [Vec2::new(1.0, 1.0), Vec2::new(1.0, -1.0), Vec2::new(-1.0, -1.0), Vec2::new(-1.0, 1.0)];
    const LAST: u16 = Cards::SIDE - 1;
    let &Shape { half_size, middle: [near, far], start_turn, pictures, box_size } = shape;
    // A shape without pictures has one.
    let [columns, rows] = pictures.map(|count| count.max(1));
    let step = box_size * (1.0 / f32::from(LAST));
    let mut position = place.map(|place| f32::from(place) * step + box_size);
    for part in &mut position {
        *part += random.signed_unit() * (step * 0.5);
    }
    // What is over the edge comes in again on the other side.
    if place.iter().any(|&place| place == 0 || place == LAST) {
        position = position.map(|part| part % box_size + box_size);
    }
    let angle = ((random.unit() - 0.5) * start_turn).to_radians();
    let turn = Mat2::from_angle(-angle);
    let middle = turn * (Vec2::X * (random.unit() * (far - near)));
    let picture = random.index_between(0, columns.wrapping_mul(rows));
    let size = Vec2::new(1.0 / columns as f32, 1.0 / rows as f32);
    let start = Vec2::new((picture % columns) as f32, (picture / columns) as f32) * size;
    let corners = SQUARE.map(|corner| {
        let texture = start + (corner + 1.0) * 0.5 * size;
        let Vec2 { x: right, y: up } = turn * (corner * half_size);
        let [x, y, z] = position;
        [x, y, z, 0.0, texture.x, texture.y, right, up, middle.x, middle.y].map(f16::from_f32)
    });
    corners.into_iter().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPE: Shape = Shape {
        half_size: Vec2::new(0.5, 4.0),
        middle: [2.0, 10.0],
        start_turn: 0.0,
        pictures: [4, 2],
        box_size: 900.0,
    };

    /// The numbers of the corners, ten for each.
    fn numbers(cards: &Cards) -> Vec<[f32; 10]> {
        let bytes = cards.corners.as_chunks::<2>().0.iter();
        let numbers: Vec<_> = bytes.map(|&bytes| f16::from_le_bytes(bytes).to_f32()).collect();
        numbers.as_chunks().0.to_vec()
    }

    #[test]
    fn a_thousand_fill_the_box() {
        let cards = Cards::new(&SHAPE, &mut Random::new(1));
        let corners = numbers(&cards);
        assert_eq!((corners.len(), cards.triangles.len()), (4000, 2000));
        assert_eq!(cards.triangles[2..4], [[5, 4, 6], [6, 4, 7]]);
        // Each half of the box has about as many as the other. Places have few digits.
        for axis in 0..3 {
            assert!(corners.iter().all(|corner| (899.0..=1800.0).contains(&corner[axis])));
            let lower = corners.iter().filter(|corner| corner[axis] < 1350.0).count();
            assert!((1800..=2200).contains(&lower), "{lower} along {axis}");
        }
        assert!(
            cards.shifts.iter().all(|shift| shift.cmpge(Vec3::ZERO).all() && shift.cmplt(Vec3::splat(900.0)).all())
        );
    }

    #[test]
    fn strange_numbers_of_pictures_do_no_harm() {
        for pictures in [[0, 0], [0, 3], [1 << 16, 1 << 16], [u32::MAX, 2]] {
            let cards = Cards::new(&Shape { pictures, ..SHAPE }, &mut Random::new(7));
            assert!(numbers(&cards).iter().flatten().all(|number| number.is_finite()), "{pictures:?}");
        }
    }

    #[test]
    fn corners_are_around_their_middle() {
        let cards = Cards::new(&SHAPE, &mut Random::new(7));
        for card in numbers(&cards).as_chunks::<4>().0 {
            let sides = card.map(|corner| [corner[6], corner[7]]);
            assert_eq!(sides, [[0.5, 4.0], [0.5, -4.0], [-0.5, -4.0], [-0.5, 4.0]]);
            assert!((0.0..8.0).contains(&card[0][8]) && card[0][9] == 0.0);
            // One of the eight pictures, with its right and lower edge at the first corner.
            let [right, lower] = [card[0][4], card[0][5]];
            assert_eq!([card[2][4], card[2][5]], [right - 0.25, lower - 0.5]);
            assert!([0.25, 0.5, 0.75, 1.0].contains(&right) && [0.5, 1.0].contains(&lower));
        }
    }
}
