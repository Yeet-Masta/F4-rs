//! What files say about shapes, read without the reader that is tested.

use std::{collections::BTreeMap, sync::Arc};

use f4_formats::hkx::{Object, Packfile, Value};
use f4_physics::{
    Shape, System,
    engine::contact::PieceKey,
    shape::{Corners, Seams},
};

use crate::{sides, triangles};

/// A shape in a file: the place of its body, and that of its part if the body is a compound.
pub type Place = (usize, Option<u32>);

pub fn object(value: Value<'_>) -> Object<'_> {
    value.as_object().unwrap()
}

pub fn integer(object: Object, name: &str) -> i64 {
    object.get(name).unwrap().as_integer().unwrap()
}

/// Goes through the shapes of the bodies of a file, and the parts of compounds after these.
fn each_shape(data: &[u8], mut action: impl FnMut(Place, Object)) {
    let file = Packfile::read(data).unwrap();
    let system = file.objects().find(|object| object.is_a("hknpPhysicsSystemData")).unwrap();
    for (at, body) in system.get("bodyCinfos").unwrap().as_list().unwrap().iter().enumerate() {
        let shape = object(object(body).get("shape").unwrap());
        action((at, None), shape);
        if shape.is_a("hknpCompoundShape") {
            let elements = object(shape.get("instances").unwrap()).get("elements").unwrap();
            for (part, element) in (0..).zip(elements.as_list().unwrap().iter()) {
                action((at, Some(part)), object(object(element).get("shape").unwrap()));
            }
        }
    }
}

/// What a file says about the shapes of its bodies.
#[derive(Debug, Default)]
pub struct Known {
    /// Of a solid that is made from another one in another size, those of that one.
    corners: BTreeMap<Place, Vec<Corners>>,
    /// The shapes that are made from another one in another size, and whether that is the same along all axes.
    stretched: BTreeMap<Place, bool>,
    seams: BTreeMap<Place, Seams>,
    /// Whether each mesh has no bits for pairs of triangles, and for triangles inside.
    without_bits: BTreeMap<Place, [bool; 2]>,
    /// The numbers of the pieces of meshes.
    pieces: BTreeMap<Place, triangles::Numbers>,
    /// How many bits of a number each shape uses.
    bits: BTreeMap<Place, u32>,
}

impl Known {
    pub fn read(data: &[u8]) -> Self {
        let mut known = Self::default();
        each_shape(data, |place, shape| {
            known.bits.insert(place, integer(shape, "numShapeKeyBits") as u32);
            match shape.class_name() {
                "hknpConvexPolytopeShape" => {
                    known.corners.insert(place, sides::known(shape).sides);
                }
                "hknpScaledConvexShape" => {
                    // Havok keeps a flag in the lower bits of the fourth number.
                    let size = shape.get("scale").unwrap().as_vector().unwrap();
                    known.stretched.insert(place, size.w.to_bits() & 0xff_ffff != 0);
                    let inner = object(shape.get("coreShape").unwrap());
                    if inner.class_name() == "hknpConvexPolytopeShape" {
                        known.corners.insert(place, sides::known(inner).sides);
                    }
                }
                "hknpCompressedMeshShape" => {
                    let (seams, numbers) = triangles::of_mesh(shape);
                    known.seams.insert(place, seams);
                    known.without_bits.insert(place, triangles::has_no_bits(shape));
                    known.pieces.insert(place, numbers);
                }
                _ => {}
            }
        });
        known
    }

    pub fn corners(&self) -> &BTreeMap<Place, Vec<Corners>> {
        &self.corners
    }

    /// Whether a shape that is made from another one in another size is so by the same along all axes, or nothing if it is
    /// none.
    pub fn is_stretched_evenly(&self, place: Place) -> Option<bool> {
        self.stretched.get(&place).copied()
    }

    /// Whether there is any such shape.
    pub fn has_stretched(&self) -> bool {
        !self.stretched.is_empty()
    }

    pub fn without_bits(&self, place: Place) -> [bool; 2] {
        self.without_bits[&place]
    }

    pub fn seams(&self) -> &BTreeMap<Place, Seams> {
        &self.seams
    }

    pub fn bits(&self) -> &BTreeMap<Place, u32> {
        &self.bits
    }

    /// The number that the game has for a piece of a body.
    pub fn number(&self, body: usize, piece: PieceKey) -> u32 {
        let place = (body, piece.part);
        let bits = self.bits[&(body, None)];
        let own = self.pieces.get(&place).map_or(0, |numbers| numbers.of(piece.piece));
        let (part, part_bits) = match piece.part {
            Some(part) => {
                let most = self.bits.range((body, Some(0))..=(body, Some(u32::MAX))).map(|(_, bits)| *bits).max();
                (part, bits - most.unwrap())
            }
            None => (0, 0),
        };
        let inner = self.bits[&place];
        // What is not used of the 32 bits is 1.
        let all = u64::from(part) << 32 | u64::from(own) << (32 - if piece.part.is_some() { inner } else { bits });
        let (used, number) = match piece.part {
            Some(_) => (part_bits + inner, all >> part_bits),
            None => (bits, all),
        };
        (number | ((1_u64 << (32 - used)) - 1)) as u32
    }
}

/// The shape of a body, or of a part of it.
pub fn shape(system: &System, (body, part): Place) -> &Arc<Shape> {
    let shape = &system.bodies[body].shape;
    match (&**shape, part) {
        (Shape::Compound(parts), Some(part)) => &parts[part as usize].shape,
        _ => shape,
    }
}
