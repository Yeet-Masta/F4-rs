//! The sides of solid shapes, whose corners our shapes do not have, against what the files say.

use f4_formats::{
    archive::Archive,
    hkx::{Object, Packfile},
    nif::{Block, Nif},
};
use f4_oracle::data;
use f4_physics::{METER, Shape, engine::contact::solid::Solid, shape::Corners};
use glam::Vec3;

/// A solid shape of a file: our shape, and the corners and spread of each side.
pub struct Known {
    pub shape: Shape,
    pub sides: Vec<Corners>,
}

pub fn known(shape: Object) -> Known {
    let list = |object: Object<'_>, name: &str| -> Vec<i64> {
        object.get(name).unwrap().as_list().unwrap().iter().map(|number| number.as_integer().unwrap()).collect()
    };
    let vectors =
        |name: &str| shape.get(name).unwrap().as_list().unwrap().iter().map(|value| value.as_vector().unwrap());
    // The last corner is repeated.
    let mut points: Vec<Vec3> = vectors("vertices").map(|point| point.truncate() * METER).collect();
    points.dedup();
    let indices = list(shape, "indices");
    let faces: Vec<_> = shape
        .get("faces")
        .unwrap()
        .as_list()
        .unwrap()
        .iter()
        .map(|face| {
            let face = face.as_object().unwrap();
            let [first, count, spread] =
                ["firstIndex", "numIndices", "minHalfAngle"].map(|name| face.get(name).unwrap().as_integer().unwrap());
            let corners = &indices[first as usize..(first + count) as usize];
            // Those that are repeated have the place of the last one.
            let last = points.len() as i64 - 1;
            Corners { corners: corners.iter().map(|&corner| corner.min(last) as u16).collect(), spread: spread as u8 }
        })
        .collect();
    let sides = vectors("planes")
        .take(faces.len())
        .map(|plane| f4_core::maths::Plane { normal: plane.truncate(), distance: -plane.w * METER });
    Known { shape: Shape::Convex { points, sides: sides.collect(), corners: Vec::new(), radius: 0.0 }, sides: faces }
}

#[test]
#[ignore = "needs the game's archives"]
fn sides_have_the_corners_of_the_file() {
    let archive = Archive::open(data::folder().join("Fallout4 - Meshes.ba2")).unwrap();
    let is_mesh = |entry: &&f4_formats::archive::Entry| data::path_of(entry).to_ascii_lowercase().ends_with(".nif");
    let (mut count, mut other, mut same_spread, mut no_spread) = (0, 0, 0, 0);
    for entry in archive.entries().iter().filter(is_mesh).step_by(13) {
        let Ok(mesh) = Nif::read(&archive.read(entry).unwrap()) else { continue };
        for block in &mesh.blocks {
            let Block::BhkPhysicsSystem(system) = block else { continue };
            let file = Packfile::read(&system.data).unwrap();
            for object in file.objects().filter(|object| object.class_name() == "hknpConvexPolytopeShape") {
                let known = known(object);
                let solid = Solid::new(&known.shape, 1.0).unwrap();
                assert!(solid.sides.len() <= known.sides.len());
                for (at, Corners { corners, spread }) in known.sides.iter().enumerate() {
                    let Some(own) = solid.sides.get(at) else {
                        other += 1;
                        continue;
                    };
                    count += 1;
                    let mut wanted = corners.clone();
                    let first = (0..wanted.len()).min_by_key(|&at| wanted[at]).unwrap();
                    wanted.rotate_left(first);
                    if own.corners != wanted {
                        other += 1;
                    } else if own.spread.abs_diff(*spread) <= 2 {
                        same_spread += 1;
                    } else {
                        // In some files, sides have 0 that are far from flat.
                        no_spread += usize::from(*spread == 0);
                    }
                }
            }
        }
    }
    println!(
        "{other} of {count} sides have other corners, {same_spread} spread as far, and {no_spread} should not at all"
    );
    assert!(count > 10_000 && other * 20 < count, "{other} of {count} sides have other corners");
    let rest = count - other - same_spread - no_spread;
    assert!(rest * 100 < count, "{rest} of {count} sides spread differently");
}
