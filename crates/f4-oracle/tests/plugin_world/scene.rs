//! What is below a part of a mesh, and the rooms that things are in.

use std::{
    cell::RefCell,
    ffi::c_void,
    sync::atomic::{AtomicUsize, Ordering},
};

use f4_core::{maths::Sphere, random::Random};
use f4_formats::nif::{Block, Link, Nif, object::Node};
use f4_oracle::{
    data::{archives, path_of},
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_scene::mesh::extra::{Next, Room, editor_threshold, first_with_collision, throws_shadow, visit_nodes};
use glam::{EulerRot, Mat3, Vec3};

use crate::put;

/// Some of the owner's meshes: each so many-th.
fn meshes() -> Vec<Nif> {
    const STEP: usize = 90;
    const ARCHIVE: &str = "Fallout4 - Meshes.ba2";
    let (_, archive) = archives().into_iter().find(|(path, _)| path.ends_with(ARCHIVE)).unwrap();
    let meshes = archive.entries().iter().filter(|entry| path_of(entry).to_ascii_lowercase().ends_with(".nif"));
    meshes.step_by(STEP).map(|entry| Nif::read(&archive.read(entry).unwrap()).unwrap()).collect()
}

/// Objects of the game that stand for the blocks of a mesh: they know whether they are nodes or shapes, what is below
/// them, whether they collide, and what their shaders and the rules for their alpha say.
struct Mirror {
    objects: Vec<Box<Memory>>,
    _lists: Vec<Vec<usize>>,
    _rules: Vec<Box<Memory>>,
}

extern "win64" fn itself(object: usize) -> usize {
    object
}

impl Mirror {
    fn new(mesh: &Nif) -> Self {
        /// Where objects have what they collide with, nodes their children and their number, and shapes the rule for
        /// their alpha and their shader.
        const COLLISION: usize = 0x100;
        const CHILDREN: usize = 0x128;
        const COUNT: usize = 0x132;
        const ALPHA: usize = 0x130;
        const SHADER: usize = 0x138;
        /// The places of `IsNode` and `IsGeometry` among the functions of an object.
        const IS_NODE: usize = 4;
        const IS_GEOMETRY: usize = 8;
        const fn functions(own: usize) -> [extern "win64" fn(usize) -> usize; 0x40] {
            extern "win64" fn no(_: usize) -> usize {
                0
            }
            let mut functions = [no as extern "win64" fn(usize) -> usize; 0x40];
            functions[own] = itself;
            functions
        }
        static NODE: [extern "win64" fn(usize) -> usize; 0x40] = functions(IS_NODE);
        static SHAPE: [extern "win64" fn(usize) -> usize; 0x40] = functions(IS_GEOMETRY);
        static OTHER: [extern "win64" fn(usize) -> usize; 0x40] = functions(0);
        let mut objects: Vec<_> = mesh.blocks.iter().map(|_| Memory::new()).collect();
        let (mut lists, mut rules) = (Vec::new(), Vec::new());
        let addresses: Vec<_> = objects.iter().map(|object| object.address()).collect();
        let address = |link: Link| link.0.map_or(0, |number| addresses[number]);
        for (object, block) in objects.iter_mut().zip(&mesh.blocks) {
            object.set(
                0,
                if block.node().is_some() {
                    &NODE
                } else if block.shape().is_some() {
                    &SHAPE
                } else {
                    &OTHER
                },
            );
            if let Some(placed) = block.placed() {
                object.set(COLLISION, address(placed.collision));
            }
            if let Some(node) = block.node() {
                let list: Vec<_> = node.children.iter().map(|&child| address(child)).collect();
                object.set(CHILDREN, list.as_ptr() as usize);
                object.set(COUNT, list.len() as u16);
                lists.push(list);
            }
            if let Some(shape) = block.shape() {
                let mut shader = Memory::new();
                let flags = match mesh.get(shape.geometry.shader) {
                    Some(Block::BSLightingShaderProperty(lighting)) => lighting.surface.shader.flags,
                    Some(Block::BSEffectShaderProperty(effect)) => effect.shader.flags,
                    // The original needs one.
                    _ => 0,
                };
                shader.set(0x30, flags);
                object.set(SHADER, shader.address());
                rules.push(shader);
                if let Some(Block::NiAlphaProperty(alpha)) = mesh.get(shape.geometry.alpha) {
                    let mut rule = Memory::new();
                    rule.set(0x28, alpha.flags);
                    rule.set(0x2a, alpha.threshold);
                    object.set(ALPHA, rule.address());
                    rules.push(rule);
                }
            }
        }
        Self { objects, _lists: lists, _rules: rules }
    }
}

/// Changes what the owner's files hardly have, so that all answers are there.
fn change(mesh: &mut Nif, random: &mut Random) {
    for block in &mut mesh.blocks {
        match block {
            Block::NiAlphaProperty(alpha) if random.below(4) == 0 => alpha.flags |= 1 << 15,
            Block::BSLightingShaderProperty(lighting) if random.below(3) == 0 => {
                lighting.surface.shader.flags ^= 1 << [9, 26, 27][random.below(3) as usize];
            }
            _ => {}
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn meshes_have_the_same_below() {
    let game = game();
    let mut random = Random::new(1);
    let mut counts = [0; 3];
    for mut mesh in meshes() {
        change(&mut mesh, &mut random);
        let theirs = Mirror::new(&mesh);
        for &root in &mesh.roots {
            let Some(address) = root.0.map(|number| theirs.objects[number].address()) else { continue };
            let place = |address: usize| theirs.objects.iter().position(|object| object.address() == address);

            let mut found = 0_usize;
            let visitor = [&raw mut found as usize];
            call!(game, 0x1_427d_4a40, fn(usize, *const usize) -> u32, address, visitor.as_ptr());
            let ours = first_with_collision(&mesh, root);
            assert_eq!(ours, place(found));
            counts[0] += usize::from(ours.is_some());

            let mut threshold = -1_i16;
            call!(game, 0x1_4282_3a80, fn(usize, *mut i16) -> u32, address, &raw mut threshold);
            let ours = editor_threshold(&mesh, root);
            assert_eq!(ours.map_or(-1, i16::from), threshold);
            counts[1] += usize::from(ours.is_some());

            // The first byte says that another one receives shadows, so that one that throws one ends the search.
            let mut shadows = [u8::from(random.below(2) == 0), 0];
            call!(game, 0x1_4282_3d90, fn(usize, *mut u8) -> u32, address, shadows.as_mut_ptr());
            let ours = throws_shadow(&mesh, root);
            assert_eq!(ours, shadows[1] != 0);
            counts[2] += usize::from(ours);
        }
    }
    println!("{counts:?} with something to collide, a threshold for the editor, and a shadow");
    assert!(counts.iter().all(|&count| count > 20));
}

thread_local! {
    /// The nodes that the game showed.
    static SHOWN: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// What both do at a node: it depends on how many children there are.
fn next(children: usize) -> Next {
    match children {
        7 => Next::Nothing,
        3 => Next::Beside,
        _ => Next::Children,
    }
}

extern "win64" fn show(node: usize) -> u32 {
    SHOWN.with_borrow_mut(|shown| shown.push(node));
    match next(crate::get::<u16>(node, 0x132).into()) {
        Next::Children => 0,
        Next::Nothing => 1,
        Next::Beside => 2,
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn nodes_come_in_the_same_order() {
    let game = game();
    let mut count = 0;
    for mesh in meshes() {
        let theirs = Mirror::new(&mesh);
        for &root in &mesh.roots {
            let Some(address) = root.0.map(|number| theirs.objects[number].address()) else { continue };
            SHOWN.take();
            call!(game, 0x1_402e_3060, fn(usize, extern "win64" fn(usize) -> u32) -> u32, address, show);
            let mut ours = Vec::new();
            visit_nodes(&mesh, root, &mut |number, node: &Node| {
                ours.push(theirs.objects[number].address());
                next(node.children.len())
            });
            assert_eq!(ours, SHOWN.take());
            count += ours.len();
        }
    }
    println!("{count} nodes");
    assert!(count > 1000);
}

/// What the stand-ins answer: the model of the thing, and the rooms of the cell.
static MODEL: AtomicUsize = AtomicUsize::new(0);
static ROOMS: AtomicUsize = AtomicUsize::new(0);

extern "win64" fn model(_: usize) -> usize {
    MODEL.load(Ordering::Relaxed)
}

extern "win64" fn rooms(_: usize) -> usize {
    ROOMS.load(Ordering::Relaxed)
}

/// A room as the game has it.
fn make_room(game: &Game, room: &Room, is_turned: bool) -> usize {
    let shape = Box::leak(Memory::new()).address();
    if is_turned {
        call!(game, 0x1_41ca_cc50, fn(usize) -> usize, shape);
        let axes = [room.rotation.x_axis, room.rotation.y_axis, room.rotation.z_axis].map(|axis| axis.extend(0.0));
        put(shape, 0x40, axes);
    } else {
        call!(game, 0x1_41ca_bc10, fn(usize) -> usize, shape);
    }
    put(shape, 0x20, room.center);
    put(shape, 0x30, room.half_size);
    let bound = Box::leak(Memory::new());
    bound.set(0x18, shape);
    let node = Box::leak(Memory::new());
    // Others hold on to it, so that the game does not free it.
    node.set(8, 1_u32);
    node.set(0x140, bound.address());
    node.address()
}

#[test]
#[ignore = "needs the game's executable"]
fn things_are_in_the_same_rooms() {
    /// Where a cell says that it is loaded, and the place of `Get3D` among the functions of a reference.
    const LOADED: usize = 0xd0;
    const MODEL_OF: usize = 0x460 / 8;
    let mut game = game();
    let mut functions = [nothing as *const c_void; 0x100];
    functions[MODEL_OF] = model as *const c_void;
    let mut thing = Memory::new();
    thing.set(0, functions.as_ptr());
    let mut cell = Memory::new();
    cell.set(LOADED, 1_usize);
    let mut random = Random::new(1);
    let mut counts = [0; 2];
    for _ in 0..3000 {
        let mut any = |most: u32| random.below(most) as f32;
        let count = 1 + any(4) as usize;
        let list: Vec<_> = (0..count)
            .map(|_| {
                let is_turned = any(2) > 0.0;
                let angle = any(63) / 10.0;
                Room {
                    center: Vec3::new(any(20), any(20), any(5)),
                    half_size: Vec3::new(any(20), any(20), any(20)) + 1.0,
                    rotation: if is_turned { Mat3::from_euler(EulerRot::ZXY, angle, 0.3, 0.0) } else { Mat3::IDENTITY },
                }
            })
            .collect();
        let sphere = Sphere { center: Vec3::new(any(20), any(20), any(5)), radius: any(8) };
        let nodes: Vec<_> = list.iter().map(|room| make_room(&game, room, room.rotation != Mat3::IDENTITY)).collect();
        // Entries of a map: a key, the node, and the next one, which is there for all that are in use.
        let entries: Vec<_> = nodes.iter().flat_map(|&node| [1, node, 1]).collect();
        let mut map = Memory::new();
        map.set(0xc, count as u32);
        map.set(0x28, entries.as_ptr() as usize);
        let mut shown = Memory::new();
        shown.set(0xb0, [sphere.center.x, sphere.center.y, sphere.center.z, sphere.radius]);
        MODEL.store(shown.address(), Ordering::Relaxed);
        ROOMS.store(map.address(), Ordering::Relaxed);
        // SAFETY: the stand-ins have the signatures of what gives the room that a thing names, and those of a cell.
        unsafe {
            game.replace(0x1_4048_0b00, nothing as *const c_void);
            game.replace(0x1_403c_2c10, rooms as *const c_void);
        }
        let theirs = call!(game, 0x1_403e_2d30, fn(usize, usize) -> usize, cell.address(), thing.address());
        let ours = Room::smallest_around(list.iter().copied(), sphere);
        assert_eq!(ours.map_or(0, |place| nodes[place]), theirs);
        counts[usize::from(theirs != 0)] += 1;
    }
    println!("{counts:?} in none and in one");
    assert!(counts.iter().all(|&count| count > 500));
}
