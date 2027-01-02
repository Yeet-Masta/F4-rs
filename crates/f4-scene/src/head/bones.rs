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
    let mut is_done = vec![false; skeleton.blocks.len()];
    while let Some((link, above)) = left.pop() {
        let Some((number, node)) = link.0.zip(skeleton.get(link).and_then(Block::node)) else { continue };
        // A broken file can have a node below itself.
        if std::mem::replace(&mut is_done[number], true) {
            continue;
        }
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

#[cfg(test)]
mod tests {
    use f4_core::maths::Sphere;
    use f4_formats::nif::{
        object::{BinaryData, Node, Object, Placed},
        shape::{Geometry, Skin, SkinBone, SkinBones, VertexLayout},
    };
    use f4_forms::person::BoneShape;
    use half::f16;

    use super::*;
    use crate::head::{corners, regions::RegionBone};

    const HEAD: &str = "HEAD";
    const CHIN: &str = "skin_bone_C_Chin";
    /// How high the head is, and the chin above it.
    const HEIGHTS: [f32; 2] = [100.0, 5.0];
    /// A corner of the skull, one of the chin, and one between them.
    const CORNERS: [Vec3; 3] = [Vec3::new(1.0, 2.0, 3.0), Vec3::new(0.0, 4.0, 5.0), Vec3::new(-1.0, 0.0, 4.0)];

    fn object(name: &str) -> Object {
        Object { name: Name::new(name), extra_data: Vec::new(), controller: Link::default() }
    }

    fn placed(name: &str, translation: Vec3) -> Placed {
        let transform = Transform { translation, ..Transform::IDENTITY };
        Placed { object: object(name), flags: 0, transform, collision: Link::default() }
    }

    fn node(name: &str, translation: Vec3, children: &[usize]) -> Block {
        let children = children.iter().map(|&child| Link(Some(child))).collect();
        Block::NiNode(Box::new(Node { placed: placed(name, translation), children }))
    }

    /// The skeleton of a body, whose neck is at the place of the head.
    fn skeleton() -> Nif {
        let [head, chin] = HEIGHTS.map(|height| Vec3::Z * height);
        let blocks = vec![
            node("Root", Vec3::ZERO, &[1, 2]),
            node(HEAD, head, &[3]),
            node("Neck", head, &[]),
            node(CHIN, chin, &[]),
        ];
        Nif { blocks, roots: vec![Link(Some(0))] }
    }

    /// From a head, whose origin is that of its bone, to a bone at this height.
    fn fitted(height: f32) -> Transform {
        Transform { translation: Vec3::Z * (HEIGHTS[0] - height), ..Transform::IDENTITY }
    }

    /// The weights of a corner between two bones, as in a file.
    fn corner_weights(bones: [u8; 2], parts: [f32; 2]) -> Vec<u8> {
        let parts = [parts[0], parts[1], 0.0, 0.0].map(|part| f16::from_f32(part).to_le_bytes());
        [parts.as_flattened(), &bones, &[0; 2]].concat()
    }

    /// A mesh that these bones move, with more facts about its shape.
    fn mesh(bones: &[(&str, f32)], weights: &[Vec<u8>], extra: Vec<(&str, Vec<u8>)>) -> Nif {
        /// Five times four bytes: the place, which is there, and the bones behind two times four bytes.
        const LAYOUT: u64 = 5 | 2 << 28 | 1 << 44 | 1 << 50;
        let bound = Sphere { center: Vec3::ZERO, radius: 0.0 };
        let corner = |(corner, weights): (&Vec3, &Vec<u8>)| {
            let place = [corner.x, corner.y, corner.z, 0.0].map(|number| f16::from_f32(number).to_le_bytes());
            [place.as_flattened(), weights].concat()
        };
        let extra: Vec<_> = extra
            .into_iter()
            .map(|(name, data)| Block::NiBinaryExtraData(Box::new(BinaryData { name: Name::new(name), data })))
            .collect();
        let first_bone = 3 + extra.len();
        let links = |range: std::ops::Range<usize>| range.map(|block| Link(Some(block))).collect::<Vec<_>>();
        let mut head = placed("Shape", Vec3::ZERO);
        head.object.extra_data = links(3..first_bone);
        let geometry = Geometry {
            placed: head,
            bound,
            skin: Link(Some(1)),
            shader: Link::default(),
            alpha: Link::default(),
            layout: VertexLayout { bits: LAYOUT },
        };
        let shape = TriShape {
            geometry,
            vertex_count: weights.len() as u16,
            vertices: CORNERS.iter().zip(weights).flat_map(corner).collect(),
            triangles: Vec::new(),
        };
        let skin = Skin {
            skeleton: Link::default(),
            data: Link(Some(2)),
            bones: links(first_bone..first_bone + bones.len()),
            scales: Vec::new(),
        };
        let fitted = bones.iter().map(|&(_, height)| SkinBone { bound, transform: fitted(height) }).collect();
        let mut blocks = vec![
            Block::BSTriShape(Box::new(shape)),
            Block::BSSkinInstance(Box::new(skin)),
            Block::BSSkinBoneData(Box::new(SkinBones { bones: fitted })),
        ];
        blocks.extend(extra);
        blocks.extend(bones.iter().map(|(name, _)| node(name, Vec3::ZERO, &[])));
        let roots = [0].into_iter().chain(first_bone..blocks.len()).map(|block| Link(Some(block))).collect();
        Nif { blocks, roots }
    }

    fn simple() -> Nif {
        mesh(&[(HEAD, HEIGHTS[0])], &[const { [1.0, 0.0] }; 3].map(|parts| corner_weights([0, 0], parts)), Vec::new())
    }

    /// The weights of the corners of a mesh whose second bone is that of the chin.
    fn of_chin() -> [Vec<u8>; 3] {
        [[1.0, 0.0], [0.0, 1.0], [0.5, 0.5]].map(|parts| corner_weights([0, 1], parts))
    }

    /// Bakes the chin of somebody who has it two further to the right than others.
    fn baked(detailed: &Nif) -> Option<Vec<Vec3>> {
        let shape = |x| BoneShape { position: [x, 0.0, 0.0], ..BoneShape::default() };
        let bone = RegionBone { name: Name::new("bone_C_Chin"), least: shape(-4.0), most: shape(4.0) };
        let mut person = Person::default();
        person.looks.face_bones = vec![(1, shape(0.5))];
        person.looks.face_bones_factor = 1.0;
        let places = places(&skeleton(), &person, &[Region { id: 1, bones: vec![bone] }]);
        let simple = simple();
        let shape = |mesh: &Nif| mesh.blocks[0].shape().unwrap().clone();
        bake((&simple, &shape(&simple)), (detailed, &shape(detailed)), &places, &CORNERS)
    }

    const MOVED: [f32; 3] = [0.0, 2.0, 1.0];

    fn expected() -> [Vec3; 3] {
        std::array::from_fn(|number| CORNERS[number] + Vec3::X * MOVED[number])
    }

    #[test]
    fn corners_move_with_the_bones_of_the_face() {
        let chin = HEIGHTS[0] + HEIGHTS[1];
        assert_eq!(baked(&mesh(&[(HEAD, HEIGHTS[0]), (CHIN, chin)], &of_chin(), Vec::new())).unwrap(), expected());
        // The same without the head among the bones, which is then the next one.
        assert_eq!(baked(&mesh(&[("Neck", HEIGHTS[0]), (CHIN, chin)], &of_chin(), Vec::new())).unwrap(), expected());
    }

    #[test]
    fn files_say_which_bones_are_the_few() {
        let chin = HEIGHTS[0] + HEIGHTS[1];
        let known = [corner_weights([2, 0], [1.0, 0.0]).as_slice(); 3].concat();
        let record = |name: &str, scale: f32| {
            let rows = [[1.0, 0.0, 0.0, 9.0], [0.0, 1.0, 0.0, 9.0], [0.0, 0.0, 1.0, 9.0], [0.0, 0.0, 0.0, scale]];
            let mut bytes = name.as_bytes().to_vec();
            bytes.resize(0x90, 0);
            bytes.extend(rows.as_flattened().iter().flat_map(|number: &f32| number.to_le_bytes()));
            bytes
        };
        let detailed = |new_bones| {
            let extra = vec![("CustomizationRemapData", known.clone()), ("CustomizationRemapNewBonesData", new_bones)];
            mesh(&[("Neck", HEIGHTS[0]), (CHIN, chin)], &of_chin(), extra)
        };
        assert_eq!(baked(&detailed(record(HEAD, 1.0))).unwrap(), expected());
        // Twice as large a bone needs corners half as far away.
        assert_eq!(baked(&detailed(record(HEAD, 2.0))).unwrap(), expected().map(|corner| corner / 2.0));
        assert_eq!(baked(&detailed(record("Tail", 1.0))), None);
        assert_eq!(baked(&detailed(Vec::new())), None);
    }

    #[test]
    fn circles_of_bones_end() {
        let blocks = vec![node(HEAD, Vec3::Z, &[1]), node(CHIN, Vec3::Z, &[0])];
        let places = places(&Nif { blocks, roots: vec![Link(Some(0))] }, &Person::default(), &[]);
        assert_eq!(places[&Name::new(CHIN)].translation, Vec3::Z * 2.0);
    }

    #[test]
    fn shapes_must_have_the_same_corners() {
        let weights = &of_chin()[..2];
        assert_eq!(baked(&mesh(&[(HEAD, 100.0), (CHIN, 105.0)], weights, Vec::new())), None);
        // This bone is not in the list.
        assert_eq!(baked(&mesh(&[(HEAD, 100.0)], &of_chin(), Vec::new())), None);
    }

    #[test]
    fn heads_are_where_the_body_has_them() {
        let mesh = mesh(&[(HEAD, 100.0), ("Cloth", 100.0)], &of_chin(), Vec::new());
        let heights = |skeleton: &Nif| {
            let places = bones_in_skeleton(&mesh, mesh.blocks[0].shape().unwrap(), skeleton);
            places.iter().map(|place| place.translation.z).collect::<Vec<_>>()
        };
        // The body has no cloth, whose place is that in the mesh.
        assert_eq!(heights(&skeleton()), [100.0, 0.0]);
    }

    #[test]
    fn corners_are_read_as_they_are_written() {
        let mut mesh = simple();
        let Block::BSTriShape(shape) = &mut mesh.blocks[0] else { unreachable!() };
        assert_eq!(corners::positions(shape).unwrap(), CORNERS);
        let old = shape.vertices.clone();
        corners::set_positions(shape, &[Vec3::new(1.0, -2.0, 0.5)]);
        // 1, -2 and 1/2 as half floats.
        assert_eq!(shape.vertices[..6], [0x00, 0x3c, 0x00, 0xc0, 0x00, 0x38]);
        assert_eq!(shape.vertices[6..], old[6..]);
        let weights = corners::weights(shape).unwrap();
        assert_eq!(weights[2], Weights { bones: [0; 4], parts: [1.0, 0.0, 0.0, 0.0] });
    }

    #[test]
    fn the_last_bone_gets_what_is_left() {
        // A quarter, a half, nothing, and a number that does not count.
        let bytes = [0x00, 0x34, 0x00, 0x38, 0, 0, 0xff, 0xff, 4, 3, 2, 1];
        assert_eq!(Weights::read(&bytes), Weights { bones: [4, 3, 2, 1], parts: [0.25, 0.5, 0.0, 0.25] });
    }
}
