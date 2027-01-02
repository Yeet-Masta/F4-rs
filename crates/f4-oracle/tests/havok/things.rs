//! The bodies of meshes as things have them, compared with what one sees of the meshes.

use std::collections::HashSet;

use f4_core::maths::Transform;
use f4_formats::{
    archive::Archive,
    nif::{Block, Nif},
};
use f4_oracle::data;
use f4_physics::{Body, Bounds, Pose, System, World};
use f4_scene::{collision, mesh};

use super::shapes::layers;

/// The box around what one sees of a mesh. It is a bit large, as spheres are around its parts.
fn seen(mesh: &Nif) -> Bounds {
    let spheres = mesh::parts(mesh).into_iter().map(|part| {
        let (place, bound) = (part.place.in_mesh(), part.shape.geometry.bound);
        Bounds::around([place.point(bound.center)]).grown(bound.radius * place.scale)
    });
    spheres.fold(Bounds::EMPTY, Bounds::with)
}

/// In most files, the bodies also have places of their own, some far away. The game does not use them. And nodes have
/// sizes that the shapes have already.
#[test]
#[ignore = "needs the game's files"]
fn bodies_are_where_one_sees_the_mesh() {
    const ARCHIVES: [&str; 2] = ["Fallout4 - Meshes.ba2", "Fallout4 - MeshesExtra.ba2"];
    /// What is further out than this is not at its place, in game units.
    const MARGIN: f32 = 20.0;
    let (mut inside, mut outside) = (0, 0);
    for name in ARCHIVES {
        let archive = Archive::open(data::folder().join(name)).unwrap();
        let is_static = |path: &str| path.starts_with(r"meshes\scol\") || path.starts_with(r"meshes\landscape\rocks");
        let meshes = archive.entries().iter().filter(|entry| is_static(&data::path_of(entry).to_ascii_lowercase()));
        for entry in meshes.step_by(5) {
            let Ok(mesh) = Nif::read(&archive.read(entry).unwrap()) else { continue };
            let system = collision::of_mesh(&mesh).unwrap();
            let seen = seen(&mesh).grown(MARGIN);
            let mut world = World::new(layers());
            let key = world.add(&system, &Transform::IDENTITY);
            for &key in world.bodies(key) {
                let own = world.bounds(key).unwrap();
                let is_in = own.min.cmpge(seen.min).all() && own.max.cmple(seen.max).all();
                if is_in {
                    inside += 1;
                } else {
                    outside += 1;
                    println!("{}: {own:?}, {seen:?}", data::path_of(entry));
                }
            }
        }
    }
    println!("{inside} bodies are where one sees something, and {outside} are not");
    assert!(inside > 500 && outside * 50 < inside);
}

/// Parts of this mesh are the same thing in four sizes. The shapes of the file have them already, so nothing may make
/// them larger once more.
#[test]
#[ignore = "needs the game's files"]
fn shapes_have_the_size_of_their_nodes() {
    /// How high the thing is where nothing scales it, from half to half.
    const HEIGHT: f32 = 7.9;
    let mesh = super::mesh(r"Meshes\SCOL\Fallout4.esm\CM00247F6D.NIF");
    let scales = mesh.blocks.iter().filter_map(|block| {
        let placed = block.placed()?;
        matches!(mesh.get(placed.collision)?, Block::BhkNPCollisionObject(_)).then_some(placed)
    });
    let scales: Vec<_> = scales.map(|placed| (placed.transform.scale, placed.transform.translation)).collect();
    let system = collision::of_mesh(&mesh).unwrap();
    let mut heights = Vec::new();
    for body in system.bodies {
        let (scale, _) = *scales.iter().find(|(_, place)| *place == body.pose.position).unwrap();
        let alone = System { bodies: vec![Body { pose: Pose::default(), ..body }], joints: Vec::new() };
        let mut world = World::new(layers());
        let key = world.add(&alone, &Transform::IDENTITY);
        let height = world.bounds(world.bodies(key)[0]).unwrap().half_size().y / scale;
        if (height - HEIGHT).abs() < 0.1 {
            heights.push((scale, height));
        }
    }
    println!("{heights:?}");
    let sizes: HashSet<_> = heights.iter().map(|(scale, _)| scale.to_bits()).collect();
    assert!(sizes.len() >= 4);
}
