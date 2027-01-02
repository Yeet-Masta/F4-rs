//! Joins copies of shapes, so that one call draws them all.
//!
//! The copies need the same look: the same material, and the same parts of a corner. What differs between them becomes
//! part of their corners: where they are, and which line of a palette they have.

use f4_core::maths::{Sphere, Transform};
use f4_formats::nif::shape::{VertexLayout, VertexPart};
use glam::{Vec3, Vec4};
use half::f16;
use wgpu::Device;

use crate::mesh::Mesh;

/// A copy of a shape.
#[derive(Clone, Copy, Debug)]
pub struct ShapeCopy<'a> {
    /// The corners of the shape.
    pub corners: &'a [u8],
    /// Its triangles.
    pub triangles: &'a [[u16; 3]],
    /// Where the copy is in the world.
    pub place: Transform,
    /// The sphere around the copy in the world.
    pub bound: Sphere,
    /// The line in the texture with the colors of a palette, if it has one.
    pub palette_line: Option<f32>,
}

/// Copies of shapes that are one shape now.
#[derive(Clone, Debug, PartialEq)]
pub struct Joined {
    /// What a corner consists of.
    pub layout: VertexLayout,
    /// The corners. Their places count from the middle of [`Self::bound`].
    pub corners: Vec<u8>,
    /// The triangles.
    pub triangles: Vec<[u16; 3]>,
    /// The sphere around it in the world.
    pub bound: Sphere,
}

/// The most corners that the indices of triangles can name.
const MOST_CORNERS: usize = 1 << 16;
/// The size of a place with four 32-bit floats.
const WIDE: usize = 16;
/// The size of a place with four 16-bit floats.
const NARROW: usize = 8;

/// Joins copies in their order, whose corners all have the same `layout`. There is more than one result if one cannot
/// have that many corners.
///
/// Places get 32 bits for each number, as 16 are not enough for what is as wide as a cell. If there are lines of a
/// palette, colors get them as a factor, and the look needs 1 as its line.
///
/// Gives nothing if the corners do not fit the layout, or the triangles do not fit the corners. Corners that bones move
/// cannot be joined either.
pub fn join(layout: VertexLayout, copies: &[ShapeCopy<'_>]) -> Option<Vec<Joined>> {
    let size = layout.size();
    let is_whole = |copy: &ShapeCopy<'_>| {
        let count = copy.corners.len().checked_div(size).unwrap_or(0);
        let highest = copy.triangles.as_flattened().iter().max();
        copy.corners.len() == count * size
            && count <= MOST_CORNERS
            && highest.is_none_or(|&highest| usize::from(highest) < count)
    };
    if !is_complete(layout) || layout.offset(VertexPart::Bones).is_some() || !copies.iter().all(is_whole) {
        return None;
    }
    let has_palette = copies.iter().any(|copy| copy.palette_line.is_some());
    let format = Format::new(layout, has_palette)?;
    let mut all = Vec::new();
    let mut rest = copies;
    while !rest.is_empty() {
        let mut corners = 0;
        let fitting = rest.iter().take_while(|copy| {
            corners += copy.corners.len() / size;
            corners <= MOST_CORNERS
        });
        let (now, later) = rest.split_at(fitting.count());
        all.push(format.join(now));
        rest = later;
    }
    Some(all)
}

/// Joins what was joined before. Gives nothing if it does not all have the same layout.
pub fn join_again(pieces: &[Joined]) -> Option<Vec<Joined>> {
    let Some(&Joined { layout, .. }) = pieces.first() else { return Some(Vec::new()) };
    let copies = pieces.iter().map(|piece| ShapeCopy {
        corners: &piece.corners,
        triangles: &piece.triangles,
        place: piece.place(),
        bound: piece.bound,
        palette_line: None,
    });
    if pieces.iter().all(|piece| piece.layout == layout) { join(layout, &copies.collect::<Vec<_>>()) } else { None }
}

impl Joined {
    /// Puts it on the graphics card.
    pub fn mesh(&self, device: &Device) -> Mesh {
        let around_middle = Sphere { center: Vec3::ZERO, ..self.bound };
        Mesh::from_corners(device, &self.corners, &self.triangles, self.layout, around_middle)
    }

    /// Where it is in the world.
    pub fn place(&self) -> Transform {
        Transform { translation: self.bound.center, ..Transform::IDENTITY }
    }
}

/// What corners consist of before and after they are joined.
struct Format {
    from: VertexLayout,
    to: VertexLayout,
}

impl Format {
    /// Gives nothing if corners would become larger than a layout can say.
    fn new(from: VertexLayout, has_palette: bool) -> Option<Self> {
        let to = if from.has_full_precision() { from } else { widened(from)? };
        let needs_color = has_palette && from.offset(VertexPart::Color).is_none();
        Some(Self { from, to: if needs_color { with_color(to)? } else { to } })
    }

    fn join(&self, copies: &[ShapeCopy<'_>]) -> Joined {
        let bound = copies.iter().map(|copy| copy.bound).reduce(Sphere::merge).unwrap_or_default();
        let size = self.from.size();
        let count: usize = copies.iter().map(|copy| copy.corners.len() / size).sum();
        let mut corners = Vec::with_capacity(count * self.to.size());
        let mut triangles = Vec::with_capacity(copies.iter().map(|copy| copy.triangles.len()).sum());
        for copy in copies {
            // `join` made sure that there are never too many.
            let first = (corners.len() / self.to.size()) as u16;
            triangles.extend(copy.triangles.iter().map(|triangle| triangle.map(|corner| first + corner)));
            for corner in copy.corners.chunks_exact(size) {
                self.add(&mut corners, corner, copy, bound.center);
            }
        }
        Joined { layout: self.to, corners, triangles, bound }
    }

    /// Adds a corner of a copy, whose place counts from `middle`.
    fn add(&self, corners: &mut Vec<u8>, corner: &[u8], copy: &ShapeCopy<'_>, middle: Vec3) {
        let start = corners.len();
        let is_wide = self.from.has_full_precision();
        let rest = if is_wide { WIDE } else { NARROW };
        corners.extend([0; WIDE]);
        corners.extend(&corner[rest..]);
        corners.resize(start + self.to.size(), u8::MAX);
        let new = &mut corners[start..];

        let place = if is_wide { wide_place(corner) } else { narrow_place(corner) };
        let turn = |direction: Vec3| copy.place.rotation * direction;
        // The place, the normal and the tangent each have a part of a third direction.
        let directions = [VertexPart::Normal, VertexPart::Tangent].map(|part| self.to.offset(part));
        let [normal, tangent] = directions.map(|at| at.map(|at| direction(&new[at..])));
        let third = |part: Option<Vec4>| part.map_or(0.0, |part| part.w);
        let bitangent = turn(Vec3::new(place.w, third(normal), third(tangent)));
        let position = copy.place.point(place.truncate()) - middle;
        for (bytes, number) in new.as_chunks_mut().0.iter_mut().zip(position.extend(bitangent.x).to_array()) {
            *bytes = number.to_le_bytes();
        }
        for (at, old, third) in [(directions[0], normal, bitangent.y), (directions[1], tangent, bitangent.z)] {
            if let (Some(at), Some(old)) = (at, old) {
                let turned = turn(old.truncate()).extend(third);
                new[at..at + 4].copy_from_slice(&turned.to_array().map(direction_byte));
            }
        }
        if let (Some(line), Some(at)) = (copy.palette_line, self.to.offset(VertexPart::Color)) {
            for color in &mut new[at..at + 3] {
                *color = color_byte(f32::from(*color) * (1.0 / 255.0) * line);
            }
        }
    }
}

/// The place in 32-bit floats at the start of a corner.
fn wide_place(corner: &[u8]) -> Vec4 {
    let numbers = corner.as_chunks().0;
    Vec4::from_array([0, 1, 2, 3].map(|number| f32::from_le_bytes(numbers[number])))
}

/// The place in 16-bit floats at the start of a corner.
fn narrow_place(corner: &[u8]) -> Vec4 {
    let numbers = corner.as_chunks().0;
    Vec4::from_array([0, 1, 2, 3].map(|number| f16::from_le_bytes(numbers[number]).to_f32()))
}

/// How many steps of a byte there are for a part of a direction that is longer by 1.
const STEPS: f32 = 127.5;

/// A direction, and a part of another one behind it. Each byte is for a number from -1 to 1.
fn direction(bytes: &[u8]) -> Vec4 {
    Vec4::from_array([0, 1, 2, 3].map(|part| f32::from(bytes[part]) * (1.0 / STEPS) - 1.0))
}

/// The nearest step. The original takes the one below, which makes surfaces face a bit to the side.
fn direction_byte(part: f32) -> u8 {
    ((part + 1.0) * STEPS).round() as u8
}

fn color_byte(part: f32) -> u8 {
    (part * 255.0).round() as u8
}

/// The bits of a [`VertexLayout`]: the size of a corner, then where each part is, both in units of four bytes, and then
/// which parts there are.
mod bits {
    pub const SIZE: u64 = 0xf;
    pub const WIDTH: u32 = 4;
    pub const PARTS: u32 = 10;
    pub const FIRST_PART: u32 = 44;
    pub const HAS_FULL_PRECISION: u64 = 1 << 54;
}

/// Whether corners begin with their place, and are large enough for all parts that they have.
fn is_complete(layout: VertexLayout) -> bool {
    let size = (layout.bits & bits::SIZE) as usize;
    let place = if layout.has_full_precision() { WIDE } else { NARROW };
    let mut parts = (1..bits::PARTS).filter(|part| layout.bits >> (bits::FIRST_PART + part) & 1 != 0);
    layout.offset(VertexPart::Position) == Some(0)
        && size * 4 >= place
        && parts.all(|part| (layout.bits >> (bits::WIDTH * (part + 1)) & bits::SIZE) < size as u64)
}

/// The layout with larger places at the start of a corner.
fn widened(layout: VertexLayout) -> Option<VertexLayout> {
    const MORE: u64 = ((WIDE - NARROW) / 4) as u64;
    let others = (1..bits::PARTS).filter(|part| layout.bits >> (bits::FIRST_PART + part) & 1 != 0);
    // No part is behind the end of a corner, so there is room if there is for the size.
    let moved = others.map(|part| MORE << (bits::WIDTH * (part + 1))).sum::<u64>() + MORE;
    let has_room = (layout.bits & bits::SIZE) + MORE <= bits::SIZE;
    has_room.then(|| VertexLayout { bits: (layout.bits + moved) | bits::HAS_FULL_PRECISION })
}

/// The layout with a color at the end of a corner.
fn with_color(layout: VertexLayout) -> Option<VertexLayout> {
    const COLOR: u32 = VertexPart::Color as u32;
    let size = layout.bits & bits::SIZE;
    let place = bits::WIDTH * (COLOR + 1);
    let others = layout.bits & !(bits::SIZE << place);
    (size < bits::SIZE).then(|| VertexLayout { bits: (others | size << place | 1 << (bits::FIRST_PART + COLOR)) + 1 })
}

#[cfg(test)]
mod tests;
