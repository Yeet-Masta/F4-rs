//! Doors, machines and other things whose own mesh has the bones, compared with the game.

use std::{collections::BTreeSet, ffi::c_void};

use f4_animation::Contents;
use f4_core::{name::Name, random::Random};
use f4_formats::{
    hkx::Packfile,
    nif::{Block, Nif},
};
use f4_oracle::{game::game, shading};
use f4_render::surface::bone_matrices;
use f4_scene::actor::{Actor, Hold, Project, Worn, behavior_of};

use super::{NEAR, OWNED, Owned, Rig, Skin, Theirs, animations, any_place, read};

/// Meshes in the folders of things with animations.
fn meshes_with_animations() -> impl Iterator<Item = (&'static str, Nif, Vec<u8>)> {
    let Owned { animations, meshes, .. } = &*OWNED;
    let folder = |path: &'static String| Some(path.split_once(r"\animations\")?.0);
    let folders: BTreeSet<_> = animations.iter().filter_map(folder).collect();
    let is_of_thing = |path: &str| !path.starts_with(r"actors\");
    let is_there = move |path: &str| {
        let mut places = path.match_indices('\\');
        places.any(|(end, _)| folders.contains(&path[..end]))
    };
    let meshes = meshes.iter().map(String::as_str).filter(move |path| is_of_thing(path) && is_there(path));
    meshes.map(|path| {
        let data = read(path).unwrap();
        (path, Nif::read(&data).unwrap(), data)
    })
}

/// The places of parts without bones and the matrices of those with.
#[test]
#[ignore = "needs the game's executable and files"]
fn things_move_as_in_the_game() {
    let mut random = Random::new(5);
    let (mut things, mut whole, mut skins, mut tops) = (0, 0, 0, 0);
    let mut game = game();
    // SAFETY: as in `compare_all`.
    unsafe { game.replace(0x1_41d2_a2f0, shading::nothing as *const c_void) };
    for (path, file, mesh) in meshes_with_animations() {
        // What turns to the camera is not moved by bones alone, and does not turn here.
        if file.blocks.iter().any(|block| matches!(block, Block::NiBillboardNode(_))) {
            continue;
        }
        let Some(project) = behavior_of(&file).and_then(|behavior| Project::load(&behavior, read).ok()) else {
            continue;
        };
        let Ok(skeleton) = read(&project.skeleton) else { continue };
        let skeleton = Contents::read(&Packfile::read(&skeleton).unwrap()).unwrap().skeletons.remove(0);
        // The game would move these away from where the thing is. Here, they stay with it.
        let top = file.get(file.roots[0]).unwrap().placed().unwrap();
        if skeleton.find(top.object.name).is_some() {
            tops += 1;
            continue;
        }
        let rig = Rig { mesh, skeleton, root: None, project };
        let mut ours = Actor::new(&file, &rig.skeleton, None).unwrap();
        let theirs = Theirs::new(&game, &rig);
        let worn = ours.own(&file);
        let shapes: Vec<_> = theirs.scene.all().into_iter().filter(|object| object.is("BSGeometry")).collect();
        let animations = animations(&rig.project, &mut random, 2);
        things += usize::from(!animations.is_empty());
        for animation in animations {
            let pose = animation.pose(random.between(0.0, animation.duration()), &rig.skeleton);
            let place = any_place(&mut random);
            ours.move_to(place);
            ours.take(&pose);
            theirs.scene.place(&place);
            theirs.take(&pose);
            for Worn { block, hold } in &worn {
                let name = file.blocks[*block].shape().unwrap().geometry.placed.object.name;
                let same: Vec<_> = shapes.iter().filter(|shape| Name::new(&shape.name()) == name).collect();
                let [shape] = same[..] else { continue };
                let (ours, theirs): (Vec<_>, Vec<_>) = (
                    ours.places(hold).collect(),
                    match hold {
                        Hold::Skin(_) => {
                            skins += 1;
                            Skin::of(&game, *shape).unwrap().matrices()
                        }
                        Hold::Fixed(_) => {
                            whole += 1;
                            // SAFETY: everything in a scene has its place in the world here: three axes, then where it is
                            // and its size.
                            let [x, y, z, [at_x, at_y, at_z, size]] = unsafe { shape.get::<[[f32; 4]; 4]>(0x70) };
                            let row = |axis: usize, at| [x[axis] * size, y[axis] * size, z[axis] * size, at];
                            [row(0, at_x), row(1, at_y), row(2, at_z)].concat()
                        }
                    },
                );
                let ours = bone_matrices(&ours);
                assert_eq!(ours.len(), theirs.len(), "{path}: {name}");
                for (ours, theirs) in ours.into_iter().zip(theirs) {
                    assert!((ours - theirs).abs() < NEAR, "{path}: {name}: {ours}, not {theirs}");
                }
            }
        }
    }
    println!("{things} things, {whole} parts on a bone and {skins} skins; {tops} whose top is a bone were left out");
    assert!(things > 40 && whole > 300);
}
