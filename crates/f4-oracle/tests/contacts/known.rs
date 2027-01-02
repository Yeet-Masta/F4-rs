//! What our shapes know of their sides and triangles, against the files.

use std::{
    collections::BTreeMap,
    env,
    sync::{Mutex, PoisonError},
};

use f4_core::maths::Plane;
use f4_formats::{
    archive::{Archive, Entry},
    nif::{Block, Nif},
};
use f4_oracle::data;
use f4_physics::{METER, Shape, shape::Corners};
use f4_scene::collision;

use crate::files::{self, Known};

/// How often something was found, by its name.
type Counts = BTreeMap<&'static str, usize>;

/// Counts everything about the shapes of a mesh, and compares it with the file.
fn compare(contents: &[u8], counts: &mut Counts) -> Result<(), String> {
    let mut count = |what, more| *counts.entry(what).or_default() += more;
    // Some are of newer versions, which the game does not read either.
    let Ok(mesh) = Nif::read(contents) else { return Ok(()) };
    for block in &mesh.blocks {
        let (Block::BhkPhysicsSystem(system) | Block::BhkRagdollSystem(system)) = block else { continue };
        let ours = collision::system(&system.data).map_err(|error| error.to_string())?;
        let file = Known::read(&system.data);
        count("systems", 1);
        for &place in file.bits().keys() {
            match &**files::shape(&ours, place) {
                Shape::Convex { points, sides, corners, .. } => {
                    count("solids", 1);
                    let Some(wanted) = file.corners().get(&place) else {
                        count("solids without sides", 1);
                        if !corners.is_empty() {
                            return Err("a solid without sides has corners of them".to_owned());
                        }
                        continue;
                    };
                    let is_even = file.is_stretched_evenly(place);
                    count("evenly stretched solids", usize::from(is_even == Some(true)));
                    let is_stretched = is_even.is_some();
                    count("stretched solids", is_stretched.into());
                    let is_same = |(own, wanted): (&Corners, &Corners)| {
                        own.corners == wanted.corners
                            && own.spread == if is_even == Some(false) { 0 } else { wanted.spread }
                    };
                    if corners.len() != wanted.len() || !corners.iter().zip(wanted).all(is_same) {
                        return Err(format!("{place:?} has the corners {corners:?} and not {wanted:?}"));
                    }
                    count("sides", sides.len());
                    for (Plane { normal, distance }, Corners { corners, spread }) in sides.iter().zip(corners) {
                        count("sides of stretched solids", is_stretched.into());
                        count("sides of others without an angle", (*spread == 0 && !is_stretched).into());
                        count("sides with more than 16 corners", usize::from(corners.len() > 16));
                        count("sides with less than 3 corners", usize::from(corners.len() < 3));
                        let mut places = corners.clone();
                        places.sort_unstable();
                        places.dedup();
                        count("sides with a corner twice", usize::from(places.len() < corners.len()));
                        let off = |&corner: &u16| (points[usize::from(corner)].dot(*normal) - distance).abs();
                        let is_off = corners.iter().map(off).fold(0.0, f32::max) > 0.01 * METER;
                        count("sides with a corner that is 1 cm beside them", is_off.into());
                    }
                }
                Shape::Mesh(mesh) => {
                    let (Some(seams), wanted) = (&mesh.seams, &file.seams()[&place]) else {
                        return Err("a mesh without seams".to_owned());
                    };
                    if seams != wanted || seams.joined.len() != mesh.triangles.len() {
                        return Err(format!("{place:?} has other seams"));
                    }
                    let set = |bits: &[bool]| bits.iter().filter(|is_set| **is_set).count();
                    let (joined, interior) = (set(&seams.joined), set(&seams.interior));
                    count("meshes", 1);
                    count("triangles", mesh.triangles.len());
                    count("pairs of triangles", joined);
                    count("triangles inside", interior);
                    let [no_pairs, no_inside] = file.without_bits(place);
                    count("meshes without bits for pairs", no_pairs.into());
                    count("meshes without bits for triangles inside", no_inside.into());
                    count("meshes without triangles", mesh.triangles.is_empty().into());
                    count("meshes with triangles, but no pairs", (joined == 0 && !mesh.triangles.is_empty()).into());
                    count(
                        "meshes with triangles, but none inside",
                        (interior == 0 && !mesh.triangles.is_empty()).into(),
                    );
                }
                Shape::Sphere { .. } => count("balls", 1),
                Shape::Capsule { .. } => {
                    count("capsules", 1);
                    count("stretched capsules", file.is_stretched_evenly(place).is_some().into());
                }
                Shape::Compound(_) => count("compounds", 1),
                Shape::Heights(_) => return Err("no file has heights".to_owned()),
            }
        }
    }
    Ok(())
}

/// Some meshes of the base game, or all that there are with `F4_ALL`.
#[test]
#[ignore = "needs the game's archives"]
fn shapes_know_what_their_files_say() {
    let archives = if env::var_os("F4_ALL").is_some() {
        data::archives().into_iter().map(|(_, archive)| archive).collect()
    } else {
        vec![Archive::open(data::folder().join("Fallout4 - Meshes.ba2")).unwrap()]
    };
    let every = if env::var_os("F4_ALL").is_some() { 1 } else { 7 };
    let is_mesh = |entry: &&Entry| data::path_of(entry).to_ascii_lowercase().ends_with(".nif");
    let meshes: Vec<_> = archives
        .iter()
        .flat_map(|archive| archive.entries().iter().filter(is_mesh).step_by(every).map(move |entry| (archive, entry)))
        .collect();
    let all = Mutex::new(Counts::new());
    data::each(&meshes, |(archive, entry)| {
        let contents = archive.read(entry).map_err(|error| error.to_string())?;
        let mut counts = Counts::new();
        compare(&contents, &mut counts).map_err(|error| format!("{}: {error}", data::path_of(entry)))?;
        let mut all = all.lock().unwrap_or_else(PoisonError::into_inner);
        counts.into_iter().for_each(|(what, more)| *all.entry(what).or_default() += more);
        Ok(())
    });
    let all = all.into_inner().unwrap();
    println!("{} meshes: {all:#?}", meshes.len());
    for (what, least) in [("sides", 10_000), ("pairs of triangles", 10_000), ("triangles inside", 1_000)] {
        assert!(all[what] > least, "only {} {what}", all[what]);
    }
}
