//! Which bones go with a limb.

use std::{
    collections::HashSet,
    ffi::c_void,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};

use f4_core::{name::Name, random::Random};
use f4_formats::nif::{Link, Nif};
use f4_oracle::{game::Game, shading::Memory};
use f4_scene::limbs::bones::{Bone, LimbBone, limb_bones};

use crate::{
    fake::{Fake, with_replaced},
    shapes::{Object, each_file, name_in_game, ready},
};

/// Where an object of a scene has its name, its collision and its flags, and the flag of the root of a model.
const NAME: usize = 0x10;
const COLLISION: usize = 0x100;
const FLAGS: usize = 0x108;
const IS_MODEL: u64 = 1 << 14;

/// A virtual function that gives the object that it is called for.
extern "win64" fn itself(this: usize) -> usize {
    this
}

/// Stands for `NiObject::Clone`. Copies of a body for physics are the same here.
extern "win64" fn same_body(body: usize, _: usize) -> usize {
    body
}

/// The bones of a mesh, each after the one above it, and those below each in the order of the file.
fn bones(mesh: &Nif) -> Vec<Bone> {
    fn visit(mesh: &Nif, link: Link, parent: Option<usize>, bones: &mut Vec<Bone>) {
        let Some(block) = mesh.get(link).filter(|block| block.kind() == "NiNode") else { return };
        let Some(node) = block.node() else { return };
        let (name, place) = (node.placed.object.name, node.placed.transform);
        bones.push(Bone { name, parent, place, has_body: false, is_model: false });
        let this = bones.len() - 1;
        for &child in &node.children {
            visit(mesh, child, Some(this), bones);
        }
    }
    let mut bones = Vec::new();
    visit(mesh, mesh.roots[0], None, &mut bones);
    bones
}

/// The nodes of the game in the same order.
fn nodes(node: Object, found: &mut Vec<Object>) {
    found.push(node);
    for child in children(node) {
        nodes(child, found);
    }
}

fn children(node: Object) -> Vec<Object> {
    // SAFETY: a node has a list of its children here, in which some can be missing.
    unsafe {
        let (children, count) = (node.get::<*const Object>(0x128), node.get::<u16>(0x132));
        (0..usize::from(count)).map(|index| *children.add(index)).filter(|child| child.0 != 0).collect()
    }
}

/// Lets the game copy the bones of a limb, and gives the uppermost one.
fn copy_in_game(game: &Game, root: Object, moved: &HashSet<Name>, cut: Name) -> Object {
    let named = |name: &Name| {
        let mut node = Memory::new();
        node.set(NAME, name_in_game(game, name));
        node
    };
    // A set of names, with the heap that it takes its memory from.
    let mut set = Memory::new();
    type Insert = unsafe extern "win64" fn(&usize, &usize) -> u32;
    // SAFETY: the signatures of the constructor of the heap, and of the step of `MergePreviousSeveredLimbs` that adds the
    // name of a bone to such a set.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_41b1_3830)(&raw mut *set);
        for name in moved {
            let node = named(name);
            game.function::<Insert>(0x1_402b_3580)(&set.address(), &node.address());
        }
    }
    let mut find = Memory::new();
    find.set(0, set.address());
    // SAFETY: the signature of `BSDismember::FindRootFunctor::DoFind`.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut Memory, Object) -> bool>(0x1_402b_ee90)(&raw mut *find, root)
    };

    let cut = named(&cut);
    let mut input = Memory::new();
    input.set(0x50, cut.address());
    let process = Memory::new();
    let mut copy = Memory::new();
    for (place, address) in [set.address(), input.address(), process.address(), find.get(8)].into_iter().enumerate() {
        copy.set(place * 8, address);
    }
    type Copy = unsafe extern "win64" fn(*mut Memory, Object, bool, bool) -> Object;
    // SAFETY: the signature of `BSDismember::CloneBoneFunctor::DoClone`, and what it refers to: the names, the limb with the
    // bone that is cut, how to copy, and the uppermost bone.
    unsafe { game.function::<Copy>(0x1_402b_ec40)(&raw mut *copy, root, false, false) }
}

/// Fails if a copied bone is another one than in the game.
fn same(body: &[Bone], ours: &LimbBone, theirs: Object, game: &Game) -> Result<(), String> {
    let bone = &body[ours.bone];
    let mut place = Memory::new();
    place.set_transform(0, &ours.place);
    // SAFETY: a node has all of these.
    let (name, expected, has_body) =
        unsafe { (theirs.get::<usize>(NAME), theirs.get::<[f32; 16]>(0x30), theirs.get::<usize>(COLLISION) != 0) };
    let below = children(theirs);
    if name != name_in_game(game, &bone.name) || has_body != ours.has_body || below.len() != ours.children.len() {
        return Err(format!("{}: {} below, a body: {has_body}", bone.name, below.len()));
    }
    // The numbers that fill up the axes are not used.
    let numbers = |numbers: [f32; 16]| [0, 1, 2, 4, 5, 6, 8, 9, 10, 12, 13, 14, 15].map(|index| numbers[index]);
    if numbers(place.get(0)) != numbers(expected) {
        return Err(format!("{} is at another place", bone.name));
    }
    ours.children.iter().zip(below).try_for_each(|(ours, theirs)| same(body, ours, theirs, game))
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_bones_go_with_a_limb() {
    let (limbs, large) = (AtomicUsize::new(0), AtomicUsize::new(0));
    each_file("skeleton.nif", |file| {
        let mesh = Nif::read(file).map_err(|error| error.to_string())?;
        let mut body = bones(&mesh);
        if body.len() < 2 {
            return Ok(());
        }
        let mut game = ready();
        let scene = game.load_scene(file.to_vec(), |class| class == "NiNode");
        // SAFETY: each child has the address of its parent here.
        let root = unsafe { scene.all()[1].get::<Object>(0x28) };
        let mut theirs = Vec::new();
        nodes(root, &mut theirs);
        assert_eq!(theirs.len(), body.len());

        // The root becomes that of a model, and so do some others, as for weapons in a hand.
        // SAFETY: a node has the address of its functions at the start, of which there are more than 64.
        let functions: Vec<(usize, *const c_void)> = unsafe {
            let own = root.get::<*const *const c_void>(0);
            (0..64)
                .map(|number| (number, if number == 6 { itself as *const c_void } else { *own.add(number) }))
                .collect()
        };
        // The scene is never freed, and needs the functions as long.
        let model = Box::leak(Box::new(Fake::new(&functions)));
        let mut random = Random::new(body.len() as u32);
        for (index, (bone, node)) in body.iter_mut().zip(&theirs).enumerate() {
            bone.is_model = index == 0 || random.below(8) == 0;
            if bone.is_model {
                // SAFETY: as above, and a node has its flags here.
                unsafe {
                    (node.0 as *mut usize).write(model.get(0));
                    ((node.0 + FLAGS) as *mut u64).write(node.get::<u64>(FLAGS) | IS_MODEL);
                }
            }
        }

        let physics = Box::leak(Box::new(Fake::new(&[])));
        physics.set(8, 0x100_0000_u32);
        let all = |game: &Game| {
            for _ in 0..60 {
                for (bone, node) in body.iter_mut().zip(&theirs) {
                    bone.has_body = random.below(3) == 0;
                    let address = if bone.has_body { physics.address() } else { 0 };
                    // SAFETY: a node has its collision here.
                    unsafe { ((node.0 + COLLISION) as *mut usize).write(address) };
                }
                // Some bones near each other, as a limb has them.
                let first = random.below(body.len() as u32) as usize;
                let count = 1 + random.below(6) as usize;
                let near = body.iter().skip(first).take(12);
                let moved: HashSet<_> =
                    near.filter(|_| random.below(2) == 0).take(count).map(|bone| bone.name).collect();
                let cut = body[first.saturating_sub(random.below(3) as usize)].name;
                let ours = limb_bones(&body, &moved, cut);
                let expected = copy_in_game(game, root, &moved, cut);
                let result = match &ours {
                    Some(ours) if expected.0 != 0 => same(&body, ours, expected, game),
                    None if expected.0 == 0 => Ok(()),
                    _ => Err(format!("{} instead of {expected:?}", ours.is_some())),
                };
                result.map_err(|error| format!("{moved:?} cut at {cut}: {error}"))?;
                limbs.fetch_add(usize::from(ours.is_some()), Relaxed);
                large.fetch_add(usize::from(ours.is_some_and(|limb| !limb.children.is_empty())), Relaxed);
            }
            Ok(())
        };
        // SAFETY: the signature of `NiObject::Clone`.
        unsafe { with_replaced(&mut game, &[(0x1_41b9_4be0, same_body as *const c_void)], all) }
    });
    let (limbs, large) = (limbs.into_inner(), large.into_inner());
    println!("{limbs} limbs, {large} of them with several bones");
    assert!(limbs > 1000 && large > 500, "only {limbs} limbs, {large} of them with several bones");
}
