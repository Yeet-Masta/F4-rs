//! How large the things are, and what of their models is not shown.

use std::{collections::BTreeSet, ffi::c_void};

use f4_core::{
    maths::{Sphere, Transform},
    random::Random,
};
use f4_formats::nif::Nif;
use f4_oracle::{game::Game, scenes::SceneObject, shading::nothing};
use f4_scene::menus::{extent, scabbard};
use glam::{EulerRot, Mat3, Vec3};

use super::{
    call,
    items::{FORMS, each_mesh, exhibits, sample},
    original::{prepare, rename},
    stages::prepared,
};

/// What has a size, and what hangs it together.
fn is_needed(class: &str) -> bool {
    const ALL: [&str; 18] = [
        "NiNode",
        "BSLeafAnimNode",
        "BSTreeNode",
        "BSValueNode",
        "BSOrderedNode",
        "BSMultiBoundNode",
        "BSMultiBound",
        "BSMultiBoundAABB",
        "BSMultiBoundOBB",
        "BSBlastNode",
        "BSDamageStage",
        "NiBillboardNode",
        "NiSwitchNode",
        "BSTriShape",
        "BSMeshLODTriShape",
        "BSSubIndexTriShape",
        "BSSkin::Instance",
        "BSSkin::BoneData",
    ];
    ALL.contains(&class)
}

/// The game, ready to load meshes.
pub fn ready() -> std::sync::MutexGuard<'static, Game> {
    let mut game = prepared();
    let replaced = [
        // This would read the file with the bones of segments.
        0x1_41b9_b9d0,
        // Bodies of things: `bhkNPCollisionObject::ResetSim` and `bhkWorld::SetMotion`.
        0x1_41d8_1150,
        0x1_41d7_0e90,
        // `Main::ForceUpgradeTextures`.
        0x1_40d6_9ea0,
        // There is no gamepad, and nobody rides.
        0x1_41b2_bf40,
        0x1_4002_4370,
    ];
    for address in replaced {
        // SAFETY: nobody reads what they would give.
        unsafe { game.replace(address, nothing as *const c_void) };
    }
    game
}

/// Lets the game load a mesh, which stays.
pub fn load<'a>(game: &'a Game, contents: &[u8]) -> SceneObject<'a> {
    const USERS: usize = 8;
    prepare(game, contents);
    let scene = game.load_scene(contents.to_vec(), is_needed);
    // SAFETY: all objects have the number of their users here.
    unsafe { scene.set(USERS, 1000_u32) };
    scene
}

pub fn random_place(random: &mut Random) -> Transform {
    let mut number = |most: f32| (random.below(4001) as f32 / 2000.0 - 1.0) * most;
    let rotation = Mat3::from_euler(EulerRot::XYZ, number(3.0), number(3.0), number(3.0));
    Transform {
        rotation,
        translation: Vec3::new(number(300.0), number(300.0), number(300.0)),
        scale: 1.0 + number(0.7),
    }
}

/// Whether two spheres are the same but for rounding. The game adds up a sphere for each place.
pub fn is_same(ours: Sphere, theirs: Sphere, place: &Transform) -> bool {
    let tolerance = (place.translation.length() + theirs.radius) * 4e-6 + 1e-4;
    ours.center.abs_diff_eq(theirs.center, tolerance) && (ours.radius - theirs.radius).abs() <= tolerance
}

#[test]
#[ignore = "needs the game's executable and files"]
fn things_are_as_large() {
    let game = ready();
    let all: BTreeSet<String> = exhibits().iter().map(|(_, exhibit)| exhibit.path.to_lowercase()).collect();
    assert!(all.len() > 1000, "{}", all.len());
    let paths = Vec::from_iter(all);
    let mut random = Random::new(5);
    let (mut count, mut with_glow, mut wrong) = (0, 0, Vec::new());
    each_mesh(paths.iter().map(String::as_str), |path, contents, mesh| {
        let scene = load(&game, &contents);
        let sphere = extent(&mesh);
        for _ in 0..2 {
            let place = random_place(&mut random);
            scene.place(&place);
            scene.update(None);
            let mut theirs = Sphere::default();
            call!(game, 0x1_4128_e9b0, fn(usize, &mut Sphere), scene.address(), &mut theirs);
            let ours = sphere.transformed(&place);
            if !is_same(ours, theirs, &place) && sphere.radius > 0.0 {
                for (number, block) in mesh.blocks.iter().enumerate().filter(|(_, block)| block.placed().is_some()) {
                    let children =
                        block.node().map(|node| node.children.iter().map(|child| child.0).collect::<Vec<_>>());
                    let bound = block.shape().map(|shape| shape.geometry.bound);
                    eprintln!(
                        "{number} {} {} {bound:?} {children:?}",
                        block.kind(),
                        &*block.placed().unwrap().object.name
                    );
                }
                for object in scene.all() {
                    eprintln!("{} {:?}", object.name(), super::read::<[f32; 4]>(object.address(), 0xb0));
                }
                wrong.push(format!("{path}: {ours:?} {theirs:?}"));
            }
        }
        count += 1;
        with_glow += u32::from(mesh.blocks.iter().any(|block| block.kind() == "NiBillboardNode"));
    });
    assert!(wrong.is_empty(), "{} of {count}: {:#?}", wrong.len(), &wrong[..wrong.len().min(6)]);
    eprintln!("{count} meshes, {with_glow} of them with something that turns to the camera");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn weapons_are_shown_without_their_sheath() {
    let game = ready();
    let models = FORMS.weapons.iter().filter_map(|weapon| weapon.data.model.model.path.as_deref());
    let paths: BTreeSet<&str> = models.collect();
    let (mut without, mut with_own) = (0, 0);
    each_mesh(sample(paths.into_iter().collect(), 3), |path, contents, mesh| {
        let Some(root) = mesh.get(mesh.roots[0]).and_then(|root| root.node()) else { return };
        let names =
            root.children.iter().filter_map(|&child| mesh.get(child)?.placed()).map(|placed| placed.object.name);
        let names: Vec<_> = names.collect();
        with_own += u32::from(scabbard(&mesh).is_some());
        // The owner has no weapon with a sheath, so each name below the root becomes one.
        for (place, name) in names.iter().enumerate() {
            for new in ["Scb", "scb", "Scb2", "FadeNode of something"] {
                let renamed = rename(&contents, |old| old.eq_ignore_ascii_case(name).then(|| new.to_owned()));
                let Ok(mesh) = Nif::read(&renamed) else { continue };
                let scene = load(&game, &renamed);
                let before = scene.all().len();
                let is_gone = call!(game, 0x1_401c_eb20, fn(usize) -> bool, scene.address());
                let ours = scabbard(&mesh);
                assert_eq!(ours.is_some(), is_gone, "{path}, {place}: {new}");
                if let Some(block) = ours {
                    without += 1;
                    assert_eq!(before - scene.all().len(), count_below(&mesh, block), "{path}, {place}: {new}");
                }
            }
        }
    });
    assert!(without > 20, "{without}");
    eprintln!("{with_own} weapons have a sheath of their own");
}

/// How many things are below one of a mesh, itself included, as far as the game has loaded them.
fn count_below(mesh: &Nif, block: usize) -> usize {
    let children = mesh.blocks[block].node().into_iter().flat_map(|node| &node.children).filter_map(|child| child.0);
    1 + children
        .filter(|&child| is_needed(mesh.blocks[child].kind()))
        .map(|child| count_below(mesh, child))
        .sum::<usize>()
}
