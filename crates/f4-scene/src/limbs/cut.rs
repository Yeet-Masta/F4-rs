//! Limbs that are cut anywhere between two joints.
//!
//! [`find`] says where a limb can be cut next to the place of the hit, [`Cut::plane`] where that is, and [`sides`] what
//! becomes of each part of the segment. Dividing the triangles at the plane and closing the holes is the work of a
//! shader of the game (`DismemberCS`), which needs just that. [`pieces`] are the shapes that it makes.

use std::ops::Range;

use f4_core::{maths::Transform, name::Name};
use f4_formats::body::SegmentBones;
use f4_forms::body::{BodyPart, BodyPartNumbers};
use glam::Vec3;

use super::segments::ShownSegments;

/// A shape that a limb is cut off, such as skin or armor.
#[derive(Clone, Copy, Debug)]
pub struct Shape<'a> {
    /// Its segments.
    pub segments: &'a ShownSegments,
    /// The bone of each part, from the file (`.ssf`) that the mesh names. Without it, the shape cannot be cut.
    pub bones: Option<&'a SegmentBones>,
}

/// Where a limb is cut off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    /// The bone that is cut.
    pub bone: Name,
    /// How far along the bone, in game units.
    pub offset: f32,
}

/// A plane that divides a limb from the body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    /// A place in it.
    pub place: Vec3,
    /// Its direction, which points to the body.
    pub to_body: Vec3,
}

/// What becomes of a part of a segment that is cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Its triangles are divided at the plane.
    Divided,
    /// Each triangle stays whole, and goes to the side where it is.
    Sorted,
    /// It stays with the body.
    Body,
    /// It goes with the limb.
    Limb,
}

/// A shape that appears where a limb was cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    /// The limb.
    Limb,
    /// The flesh at the end of the limb.
    LimbEnd,
    /// The torn skin around the end of the limb.
    LimbCuff,
    /// The flesh where the limb was.
    BodyEnd,
    /// The torn skin where the limb was.
    BodyCuff,
}

/// What the flesh at the end of a limb looks like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flesh {
    /// How far it reaches, in game units.
    pub radius: f32,
    /// How finely its triangles are divided.
    pub tessellation: f32,
}

/// Where a limb should be cut if something hits its bone this far from the joint, in game units.
///
/// A body part can have limits for that.
pub fn wanted_offset(part: &BodyPartNumbers, hit: f32) -> f32 {
    let [least, most, _] = part.gore_position;
    if most == 0.0 {
        hit
    } else if hit > most {
        most
    } else if hit < least {
        least
    } else {
        hit
    }
}

/// Finds the place for a cut that is next to the wanted one, and that the shapes allow.
///
/// `bones` are those that may be cut, and the first one with such a place is. The original tries those below the one
/// that was hit if there is to be a mess. Each shape has its own places, and the last of the shapes decides for all.
pub fn find(shapes: &[Shape<'_>], segment: usize, bones: impl IntoIterator<Item = Name>, wanted: f32) -> Option<Cut> {
    bones.into_iter().find_map(|bone| {
        let offset = shapes.iter().rev().find_map(|shape| shape.closest_cut(segment, bone, wanted))?;
        Some(Cut { bone, offset })
    })
}

/// The triangles of each part of a segment, and what becomes of them if a bone is cut. All of a segment without parts
/// is sorted.
///
/// Parts are in order from the body to the end of the limb. Those without triangles are left out.
pub fn sides(shape: &Shape<'_>, segment: usize, bone: Name) -> Vec<(Range<usize>, Side)> {
    /// The shader has no room for more.
    const MOST_PARTS: usize = 11;

    let count = shape.segments.slots(segment).len();
    if count == 0 {
        return vec![(shape.segments.triangles(segment), Side::Sorted)];
    }
    let cut: Vec<_> = shape.parts_of(segment, bone).collect();
    let side = |part: usize| match (cut.first(), cut.last()) {
        _ if cut.contains(&part) => Side::Divided,
        (Some(&first), _) if part < first => Side::Body,
        (_, Some(&last)) if part > last => Side::Limb,
        _ => Side::Sorted,
    };
    let parts = (0..count.min(MOST_PARTS)).map(|part| (shape.segments.triangles_of_part(segment, part), side(part)));
    parts.filter(|(triangles, _)| !triangles.is_empty()).collect()
}

/// The new shapes when a limb is cut off, beside the one that is cut. Nothing is left of limbs that burst, and no end
/// where it was if the body is gone. In that case, all of the segment is hidden.
pub fn pieces(bursts: bool, without_body: bool) -> impl Iterator<Item = Piece> {
    let limb = [Piece::Limb, Piece::LimbEnd, Piece::LimbCuff].into_iter().filter(move |_| !bursts);
    limb.chain([Piece::BodyEnd, Piece::BodyCuff].into_iter().filter(move |_| !without_body))
}

impl Cut {
    /// The plane of the cut, if the bone is at this place. The original takes the place from the skeleton at rest, as
    /// the shader divides the shape as it is in its file.
    ///
    /// It never lies before the joint.
    pub fn plane(&self, bone: &Transform) -> Plane {
        let along = Vec3::X * if self.offset > 0.0 { self.offset } else { 0.0 };
        Plane { place: bone.point(along), to_body: bone.rotation * Vec3::NEG_X }
    }
}

impl Flesh {
    /// How a body part wants it. Numbers that it leaves out have a usual value.
    pub fn of(part: &BodyPart) -> Self {
        const USUAL_RADIUS: f32 = 3.0;
        const USUAL_TESSELLATION: f32 = 16.0;
        const MOST_TESSELLATION: f32 = 32.0;

        let [_, _, radius] = part.numbers.gore_position;
        let [_, _, tessellation] = part.numbers.gore_angles;
        Self {
            radius: if radius == 0.0 { USUAL_RADIUS } else { radius },
            tessellation: if tessellation > 0.0 { tessellation } else { USUAL_TESSELLATION }
                .clamp(1.0, MOST_TESSELLATION),
        }
    }
}

impl Shape<'_> {
    /// The place for a cut of a bone that is next to the wanted one.
    pub fn closest_cut(&self, segment: usize, bone: Name, wanted: f32) -> Option<f32> {
        let places = self.parts_of(segment, bone).flat_map(|part| self.segments.cuts(segment, part)).copied();
        // The original has this number where a list has no more places.
        places.filter(|&place| place != f32::MAX).min_by(|a, b| (a - wanted).abs().total_cmp(&(b - wanted).abs()))
    }

    /// The parts of a segment that belong to a bone, in order. Generic ones belong to every bone.
    fn parts_of(&self, segment: usize, bone: Name) -> impl Iterator<Item = usize> {
        let generic = Name::new(SegmentBones::GENERIC);
        (0..self.segments.slots(segment).len()).filter(move |&part| {
            let own = self.bones.map(|bones| bones.of(number_in_file(segment, part)));
            own.is_some_and(|own| own == bone || own == generic)
        })
    }
}

/// The number that a part of a segment has in an `.ssf` file.
fn number_in_file(segment: usize, part: usize) -> u32 {
    (segment as u32 & 0xff) << 16 | (part as u32 & 0xff) << 8
}
