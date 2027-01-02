//! What the files of the game have for cloth, and whether it is read as the game reads it.

use std::{collections::BTreeMap, sync::Arc};

use f4_core::random::Random;
use f4_formats::hkx::Packfile;
use f4_oracle::{
    game::game,
    havok::{self, Particles, Vertices},
};
use f4_physics::cloth::{
    Buffer, Fabric, Operator,
    fabric::{BoneOnTriangle, Skin},
};
use f4_scene::cloth::Garment;
use glam::{Affine3A, Mat3A, Vec3};

use super::{CLOTHING, STEP, any_place, pair::furthest};

/// The operators, rules, forms of colliders and buffers in all meshes, with their number.
const KINDS: [(&str, usize); 25] = [
    ("hclBendLinkConstraintSet", 2),
    ("hclBendStiffnessConstraintSet", 421),
    ("hclBonePlanesConstraintSet", 4),
    ("hclBufferDefinition", 448),
    ("hclCapsuleShape", 450),
    ("hclClothData", 448),
    ("hclClothState", 894),
    ("hclCollidable", 1282),
    ("hclCompressibleLinkConstraintSet", 2),
    ("hclCopyVerticesOperator", 317),
    ("hclGatherAllVerticesOperator", 129),
    ("hclGatherSomeVerticesOperator", 2),
    ("hclLocalRangeConstraintSet", 317),
    ("hclMoveParticlesOperator", 448),
    ("hclObjectSpaceSkinPNOperator", 450),
    ("hclScratchBufferDefinition", 450),
    ("hclSimClothData", 448),
    ("hclSimClothPose", 448),
    ("hclSimpleMeshBoneDeformOperator", 448),
    ("hclSimulateOperator", 448),
    ("hclStandardLinkConstraintSet", 446),
    ("hclStretchLinkConstraintSet", 441),
    ("hclTaperedCapsuleShape", 832),
    ("hclTransformSetDefinition", 448),
    ("hclVolumeConstraintMx", 26),
];

#[test]
#[ignore = "needs the game's files"]
fn files_have_no_other_cloth() {
    let mut found = BTreeMap::new();
    for clothing in &*CLOTHING {
        let file = Packfile::read(&clothing.cloth).unwrap();
        for object in file.objects().filter(|object| object.class_name().starts_with("hcl")) {
            *found.entry(object.class_name().to_owned()).or_insert(0) += clothing.meshes;
        }
    }
    let found: Vec<_> = found.iter().map(|(class, count)| (&class[..], *count)).collect();
    assert_eq!(found, KINDS);
    assert_eq!(CLOTHING.iter().map(|clothing| clothing.meshes).sum::<usize>(), 409);
}

/// The vertices of a cloth at some time.
struct Seen {
    particles: Vertices,
    scratch: Vec<Vertices>,
}

impl Seen {
    fn of(cloth: &havok::Cloth) -> Self {
        let Particles { positions, normals, .. } = cloth.particles();
        let scratch = cloth.scratch_buffers().into_iter().map(|buffer| cloth.vertices(buffer)).collect();
        Self { particles: Vertices { positions, normals }, scratch }
    }

    fn vertices(&self, buffer: Buffer) -> &Vertices {
        match buffer {
            Buffer::Particles => &self.particles,
            Buffer::Scratch(number) => &self.scratch[number],
        }
    }
}

/// Looks at what each operator does to the same vertices as in the game. That of time is not here: it is not only a matter
/// of reading.
#[test]
#[ignore = "needs the game's executable and files"]
fn operators_are_read_like_in_the_game() {
    let game = game();
    let mut random = Random::new(1);
    let mut counts = [0; 4];
    for clothing in &*CLOTHING {
        let garment = Garment::read(&clothing.cloth).unwrap();
        let cloths = clothing.wear(&game, &any_place(&mut random)).cloths;
        for (fabric, mut cloth) in garment.fabrics.iter().zip(cloths) {
            for state in cloth.bones().states.into_iter().flatten() {
                cloth.set_state(state);
                cloth.begin_frame([0.0; 2], STEP, STEP, 1);
                cloth.begin_step(STEP);
                for number in cloth.operators() {
                    let before = Seen::of(&cloth);
                    cloth.run(number, STEP);
                    let after = Seen::of(&cloth);
                    let bones: Vec<_> = cloth.bones().matrices.into_iter().map(Affine3A::from_mat4).collect();
                    let kind = match &fabric.operators[number] {
                        Operator::Skin(skin) => {
                            check_skin(skin, &bones, after.vertices(skin.to), &clothing.path);
                            0
                        }
                        Operator::Copy { from, to, vertices, with_normals } => {
                            let (before, after) = (before.vertices(*from), after.vertices(*to));
                            for &[source, target] in vertices {
                                let [source, target] = [source, target].map(usize::from);
                                assert_eq!(after.positions[target], before.positions[source], "{}", clothing.path);
                                let same = after.normals[target] == before.normals[source];
                                assert!(!with_normals || same, "{}", clothing.path);
                            }
                            1
                        }
                        Operator::Hold { from, particles } => {
                            for &[vertex, particle] in particles {
                                let vertex = before.vertices(*from).positions[usize::from(vertex)];
                                let apart = vertex.distance(after.particles.positions[usize::from(particle)]);
                                assert!(apart < PRECISION, "{}, {particle}: {apart} away", clothing.path);
                            }
                            2
                        }
                        Operator::MoveBones { from, bones: moved } => {
                            let corners = &before.vertices(*from).positions;
                            moved.iter().for_each(|bone| check_bone(bone, fabric, corners, &bones, &clothing.path));
                            3
                        }
                        Operator::Simulate { .. } => continue,
                    };
                    counts[kind] += 1;
                }
                cloth.end_step(STEP);
            }
        }
    }
    println!("{counts:?} times skin, copies, held particles and bones");
    assert!(counts.iter().all(|&count| count >= 180), "{counts:?}");
}

/// How far a place is from that of the game at most, in units.
const PRECISION: f32 = 0.005;

fn check_skin(skin: &Skin, bones: &[Affine3A], after: &Vertices, name: &str) {
    for vertex in &skin.vertices {
        let (mut position, mut normal) = (Vec3::ZERO, Vec3::ZERO);
        for &(bone, weight) in vertex.weights.iter().filter(|(_, weight)| *weight > 0.0) {
            let (bone, offset) = skin.bones[usize::from(bone)];
            let place = bones[bone] * offset;
            position += place.transform_point3(vertex.position) * weight;
            normal += place.transform_vector3(vertex.normal) * weight;
        }
        let number = usize::from(vertex.vertex);
        let theirs = [after.positions[number], after.normals[number].normalize()];
        let apart = furthest(&[position, normal.normalize()], &theirs);
        assert!(apart < PRECISION, "{name}, vertex {number}: {position} and {normal}, not {theirs:?}");
    }
}

fn check_bone(moved: &BoneOnTriangle, fabric: &Fabric, corners: &[Vec3], bones: &[Affine3A], name: &str) {
    let [a, b, c] = fabric.triangles[moved.triangle].corners.map(|corner| corners[usize::from(corner)]);
    let middle = (a + b + c) / 3.0;
    let (a, b) = (a - middle, b - middle);
    let axes = Mat3A::from_cols(a.into(), b.into(), a.cross(b).into());
    let ours = Affine3A { matrix3: axes, translation: middle.into() } * moved.offset;
    let theirs = bones[moved.bone];
    let apart = ours.translation.distance(theirs.translation);
    assert!(apart < PRECISION, "{name}, bone {}: {apart} away", moved.bone);
    // The third axis keeps its direction. The others are turned until all have right angles.
    let facing = theirs.matrix3.z_axis.dot(ours.matrix3.z_axis.normalize());
    assert!(facing > 0.999, "{name}, bone {}: turned by {facing}", moved.bone);
}

/// Whatever is in a file, reading it gives an error at worst.
#[test]
#[ignore = "needs the game's files"]
fn broken_files_give_errors() {
    let mut random = Random::new(2);
    let (mut good, mut bad) = (0, 0);
    for clothing in &*CLOTHING {
        for _ in 0..4 {
            let mut file = clothing.cloth.clone();
            for _ in 0..3 {
                let place = random.below(file.len() as u32) as usize;
                file[place] = random.below(256) as u8;
            }
            match Garment::read(&file) {
                Ok(garment) => good += Arc::strong_count(&garment.skeleton),
                Err(_) => bad += 1,
            }
        }
        assert!(Garment::read(&clothing.cloth[..clothing.cloth.len() / 2]).is_err());
    }
    println!("{good} could be read and {bad} not");
    assert!(good > 50 && bad > 10);
}
