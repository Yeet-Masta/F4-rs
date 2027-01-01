//! Moves the corners of a head as the bones of somebody's face would.
//!
//! The game draws heads with few bones. What the many bones of a face change is put into the corners once.

use std::collections::HashMap;

use f4_core::{maths::Transform, name::Name};
use f4_formats::{
    nif::{Block, Link, Nif, shape::TriShape},
    reader::text,
};
use f4_forms::person::Person;
use glam::{Affine3A, Mat3, Mat3A, Vec3, Vec3A};

use crate::mesh;

use super::{
    corners::{Weights, weights},
    regions::{BoneChange, Region},
};

/// Where the bones of a skeleton are, by their names.
pub(super) type Places = HashMap<Name, Transform>;

/// Where the bones of somebody are, whose skeleton has bones for the face.
pub(super) fn places(skeleton: &Nif, person: &Person, regions: &[Region]) -> Places {
    /// What the names of bones of the face begin with in a skeleton. Names of regions do not have the first five letters.
    const FACE_BONE: &str = "skin_bone";
    const FRONT: usize = "skin_".len();
    let mut places = Places::new();
    let mut left: Vec<_> = skeleton.roots.iter().map(|&root| (root, Transform::IDENTITY)).collect();
    while let Some((link, above)) = left.pop() {
        let Some(node) = skeleton.get(link).and_then(Block::node) else { continue };
        let name = node.placed.object.name;
        let is_of_face = name.get(..FACE_BONE.len()).is_some_and(|front| front.eq_ignore_ascii_case(FACE_BONE));
        let change = match name.get(FRONT..) {
            Some(name) if is_of_face => BoneChange::of(person, Name::new(name), regions),
            _ => BoneChange::default(),
        };
        let place = above * change.applied_to(&node.placed.transform);
        places.insert(name, place);
        left.extend(node.children.iter().map(|&child| (child, place)));
    }
    places
}

/// The bones of a shape, and which of them move each corner.
struct Skinning {
    /// The names of the bones, and where they are.
    bones: Vec<(Name, Transform)>,
    /// From the shape to where each bone is.
    ways: Vec<Affine3A>,
    weights: Vec<Weights>,
}

impl Skinning {
    fn new(mesh: &Nif, shape: &TriShape, places: &Places) -> Option<Self> {
        let Some(Block::BSSkinInstance(skin)) = mesh.get(shape.geometry.skin) else { return None };
        let Some(Block::BSSkinBoneData(fitted)) = mesh.get(skin.data) else { return None };
        let own = mesh::places(mesh, &Transform::IDENTITY);
        let (mut bones, mut ways) = (Vec::new(), Vec::new());
        for (&bone, fitted) in skin.bones.iter().zip(&fitted.bones) {
            let name = mesh.get(bone)?.placed()?.object.name;
            // Bones of hair that swings are only in its mesh.
            let place = places.get(&name).copied().or_else(|| *own.get(bone.0?)?).unwrap_or_default();
            bones.push((name, place));
            ways.push(way(place * fitted.transform));
        }
        Some(Self { bones, ways, weights: weights(shape)? })
    }

    /// The few bones of `simple`, which has the same corners as `self`, a shape with bones for the face.
    ///
    /// Most files with such bones say so themselves. Where both shapes have a bone, that of `self` counts.
    fn simplified(&self, mesh: &Nif, shape: &TriShape, simple: Self) -> Option<Self> {
        let mut ways = self.ways.clone();
        let extra = |name: &str| {
            let name = Name::new(name);
            shape.geometry.placed.object.extra_data.iter().find_map(|&link| match mesh.get(link) {
                Some(Block::NiBinaryExtraData(data)) if data.name == name => Some(&*data.data),
                _ => None,
            })
        };
        let Some(known) = extra("CustomizationRemapData") else {
            let numbers: Vec<u8> = simple
                .bones
                .iter()
                .zip(&simple.ways)
                .map(|((name, _), &way)| {
                    let number = self.bones.iter().position(|(other, _)| other == name).unwrap_or_else(|| {
                        ways.push(way);
                        ways.len() - 1
                    });
                    u8::try_from(number).ok()
                })
                .collect::<Option<_>>()?;
            let renumbered = |weights: &Weights| {
                let bone = |bone: u8| numbers.get(usize::from(bone)).copied().unwrap_or(0);
                Weights { bones: weights.bones.map(bone), ..*weights }
            };
            let weights = simple.weights.iter().map(renumbered).collect();
            return Some(Self { bones: simple.bones, ways, weights });
        };
        let weights = known.as_chunks().0.iter().map(Weights::read).collect();
        for bone in extra("CustomizationRemapNewBonesData").unwrap_or_default().as_chunks().0 {
            let (name, fitted) = new_bone(bone);
            let (_, place) = simple.bones.iter().find(|(other, _)| *other == name)?;
            ways.push(way(*place * fitted));
        }
        Some(Self { bones: simple.bones, ways, weights })
    }

    /// The way that a corner takes with its bones.
    fn way_of(&self, corner: usize) -> Option<Affine3A> {
        let weights = self.weights.get(corner)?;
        let mut way = Affine3A { matrix3: Mat3A::ZERO, translation: Vec3A::ZERO };
        for (&bone, &part) in weights.bones.iter().zip(&weights.parts).filter(|(_, part)| **part > 0.0) {
            let bone = self.ways.get(usize::from(bone))?;
            way.matrix3 += bone.matrix3 * part;
            way.translation += bone.translation * part;
        }
        Some(way)
    }
}

/// From the corners of a shape to where the bones of a body have them, for [`mesh::Part::bones`].
///
/// The bones in the mesh of a head have the names of those of the body, but are not in its pose. Those that the body does
/// not have, such as those of hair that swings, stay where the mesh has them.
pub fn bones_in_skeleton(mesh: &Nif, shape: &TriShape, skeleton: &Nif) -> Vec<Transform> {
    let (Some(Block::BSSkinInstance(skin)), body) = (mesh.get(shape.geometry.skin), by_name(skeleton)) else {
        return Vec::new();
    };
    let Some(Block::BSSkinBoneData(fitted)) = mesh.get(skin.data) else { return Vec::new() };
    let own = mesh::places(mesh, &Transform::IDENTITY);
    let place = |bone: &Link| {
        let of_body = mesh.get(*bone).and_then(|bone| body.get(&bone.placed()?.object.name).copied());
        of_body.or_else(|| *own.get(bone.0?)?).unwrap_or_default()
    };
    skin.bones.iter().zip(&fitted.bones).map(|(bone, fitted)| place(bone) * fitted.transform).collect()
}

/// Where the nodes of a skeleton are.
fn by_name(skeleton: &Nif) -> Places {
    let places = mesh::places(skeleton, &Transform::IDENTITY);
    let nodes = skeleton.blocks.iter().zip(places);
    nodes.filter_map(|(block, place)| Some((block.node()?.placed.object.name, place?))).collect()
}

fn way(transform: Transform) -> Affine3A {
    Affine3A { matrix3: Mat3A::from(transform.rotation) * transform.scale, translation: transform.translation.into() }
}

/// The size of a bone in the list of those that a mesh with bones for the face lacks.
const NEW_BONE: usize = 0xd0;

/// The name of such a bone, and the way from the shape to the bone.
fn new_bone(bytes: &[u8; NEW_BONE]) -> (Name, Transform) {
    /// Behind the name and a sphere are three rows of a rotation, each with a number that is not used, then where the bone
    /// is, and its size.
    const NUMBERS: usize = 0x90;
    const NAME: usize = 0x80;
    let name = bytes[..NAME].split(|&byte| byte == 0).next().unwrap_or_default();
    let mut numbers = bytes[NUMBERS..].as_chunks().0.iter().map(|&number| f32::from_le_bytes(number));
    let mut row = || std::array::from_fn(|_| numbers.next().unwrap_or(0.0));
    let [rows @ .., [x, y, z, scale]]: [[f32; 4]; 4] = std::array::from_fn(|_| row());
    let rotation = Mat3::from_cols_array_2d(&rows.map(|[x, y, z, _]| [x, y, z]));
    (Name::new(&text(name)), Transform { rotation, translation: Vec3::new(x, y, z), scale })
}

/// Where the corners of a shape have to be so that its few bones put them where the bones of a face have them.
///
/// `detailed` is the same shape with bones for the face, and `positions` are its corners. Gives nothing if the two do not
/// fit together.
pub(super) fn bake(
    (mesh, shape): (&Nif, &TriShape),
    (detailed_mesh, detailed): (&Nif, &TriShape),
    places: &Places,
    positions: &[Vec3],
) -> Option<Vec<Vec3>> {
    if shape.vertex_count != detailed.vertex_count {
        return None;
    }
    let simple = Skinning::new(mesh, shape, places)?;
    let many = Skinning::new(detailed_mesh, detailed, places)?;
    let few = many.simplified(detailed_mesh, detailed, simple)?;
    let baked = positions.iter().enumerate().map(|(number, &corner)| {
        let there = many.way_of(number)?.transform_point3(corner);
        Some(few.way_of(number)?.inverse().transform_point3(there))
    });
    baked.collect()
}
