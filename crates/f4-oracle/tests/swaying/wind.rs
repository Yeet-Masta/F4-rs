use std::{ffi::c_void, ptr};

use f4_core::{maths::Transform, random::Random};
use f4_formats::{nif::Nif, shader::Shader};
use f4_oracle::{
    data::archives,
    game::{Game, game},
    shading::{Level, Memory, SIZE, constants, is_close, nothing},
};
use f4_render::{
    Features,
    geometry_pass::Technique,
    grass::Wind,
    sway::{self, Sway, forward_numbers, vertex_geometry},
};
use f4_scene::wind::{Branch, Branches, Breeze, Flexibility, LeafSettings, Leaves, Noise, Waves, strength};
use glam::{Mat3, Quat, Vec3};
use proptest::prelude::*;

use super::{bits, check_close, prepare_tables, seed_game, set_list};

const WIND_DIRECTION: usize = 0x1_45a0_12f8;
/// Where a tree has how long it has moved.
const TIME: usize = 0x1cc;
/// `UpdateBranchAnimations_Impl`.
const UPDATE: usize = 0x1_4069_68e0;
type Update = unsafe extern "win64" fn(*const Memory, *const [f32; 12], *const Bone, *const [[f32; 4]; 3], f32);

const SCENE: usize = 0x1_4672_1b70;
const SECONDS: usize = 0x1_4672_1bac;
const WIND_NOW: usize = 0x1_438c_4fd0;
/// From where on leaves move less, and from where on they are still.
const LEAF_RANGE: usize = 0x1_4672_1bfc;

/// A turn, and what follows from it has a length of 1.
fn turn() -> impl Strategy<Value = Mat3> {
    (prop::array::uniform3(-1.0_f32..1.0), -3.0_f32..3.0)
        .prop_map(|(axis, angle)| Mat3::from_quat(Quat::from_axis_angle(Vec3::from(axis).normalize_or(Vec3::Z), angle)))
}

/// `BoneData` of a tree.
#[repr(C, align(16))]
struct Bone {
    own: [[f32; 4]; 3],
    points_to: Vec3,
    parent: u32,
}

fn rows(turn: &Mat3) -> [[f32; 4]; 3] {
    [turn.x_axis, turn.y_axis, turn.z_axis].map(|axis| axis.extend(0.0).to_array())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn wind_has_the_same_waves(time in 0.0_f32..200.0, seed in 0_u32..50) {
        const FOR_BRANCHES: u32 = 2;
        const FOR_LEAVES: u32 = 3;
        let game = game();
        let waves: Waves = game.settings(seed);
        // SAFETY: the signature of `GetWindNoise`.
        let [branches, leaves] = [FOR_BRANCHES, FOR_LEAVES].map(|kind| unsafe {
            game.function::<unsafe extern "win64" fn(f32, u32) -> f32>(0x1_4069_62f0)(time, kind)
        });
        // The game has an approximation of sines, and the angles have few digits behind the point after many turns.
        let ours = [waves.for_branches(time), waves.for_leaves(time)];
        check_close("wind", &ours, &[branches, leaves], 6e-3)?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn noise_is_the_same(seed: u32, places in prop::collection::vec(-4000.0_f32..4000.0, 16)) {
        const IS_READY: usize = 0x1_4609_8fd0;
        let (ours, game) = (Noise::new(&mut Random::new(seed)), game());
        seed_game(&game, seed);
        // SAFETY: the type of the global, and the signature of `BSNoise1D::Noise`.
        let theirs = unsafe {
            game.global::<bool>(IS_READY).write(false);
            let noise: unsafe extern "win64" fn(f32) -> f32 = game.function(0x1_41cd_3650);
            places.iter().map(|&place| noise(place)).collect::<Vec<_>>()
        };
        prop_assert_eq!(bits(places.iter().map(|&place| ours.at(place))), bits(theirs));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn leaves_move_the_same(
        (amplitude, frequency) in (0.0_f32..20.0, 0.0_f32..8.0), wind in -1.0_f32..1.0, distance in 1.0_f32..8000.0,
        speed in 0.0_f32..20.0, seconds in 0.0_f32..1e5, has_leaves: bool, seed in 0_u32..50,
    ) {
        const IS_LEAF_NODE: usize = 0x228 / 8;
        let game = game();
        let settings: LeafSettings = game.settings(seed);
        // What has no leaves is at no distance for the game, which only counts if the settings are the wrong way around.
        prop_assume!(has_leaves || (settings.near >= 0.0 && settings.far > settings.near));
        let leaves = has_leaves.then_some(Leaves { amplitude, frequency });
        let mut functions = [nothing as *const c_void; 128];
        functions[IS_LEAF_NODE] = if has_leaves { itself as *const c_void } else { nothing as *const c_void };
        let [mut node, mut property, mut shader, mut group, mut scene] = [(); 5].map(|()| Memory::new());
        node.set(0, functions.as_ptr());
        node.set(0x1c0, [distance * distance, amplitude, frequency]);
        property.set(0x48, node.address());
        shader.set(0x6e, 0_u8);
        let mut numbers = [0.0_f32; 4];
        group.set(8, numbers.as_mut_ptr());
        scene.set(0x328, speed);
        // SAFETY: the types of the globals and the signature of `GeometrySetupConstantTreeParams`, whose objects have all
        // that it reads.
        unsafe {
            game.global::<*const Memory>(SCENE).write(&raw const *scene);
            game.global::<*const Memory>(VERTEX_SHADER).write(&raw const *shader);
            game.global::<f32>(SECONDS).write(seconds);
            game.global::<f32>(WIND_NOW).write(wind);
            game.global::<[f32; 2]>(LEAF_RANGE).write([settings.near, settings.far]);
            let set_up: unsafe extern "win64" fn(*const Memory, *const Memory) = game.function(0x1_4289_fe40);
            set_up(&raw const *group, &raw const *property);
            game.global::<*const Memory>(VERTEX_SHADER).write(ptr::null());
            game.global::<*const Memory>(SCENE).write(ptr::null());
        }
        let now = leaves.map(|leaves| sway::Leaves { reach: leaves.reach(wind, distance, &settings), rate: leaves.frequency });
        // The game has an approximation of square roots for the distance, which is off by up to two parts in a thousand.
        let steepness = (settings.far - settings.near).abs().recip().min(1.0);
        let most = 2e-3 * distance * steepness * (wind * amplitude).abs().max(1.0) + 1e-5;
        check_close("numbers", &forward_numbers(seconds, speed, now), &numbers, most)?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn branches_sway_the_same(
        turns in prop::collection::vec((turn(), turn(), turn()), 1..12), tree in turn(), direction in -3.0_f32..3.0,
        (flexibility, speed) in (0.0_f32..12.0, 0.0_f32..12.0), time in 0.0_f32..200.0, material_distance in 0.0_f32..0.2,
    ) {
        let place = |rotation: Mat3| Transform { rotation, ..Transform::IDENTITY };
        let ours = Branches(
            turns.iter().map(|&(own, parent, model)| Branch::new(&place(own), &place(parent), &place(model))).collect(),
        );
        let game = game();
        prepare_tables(&game);
        let waves: Waves = game.settings(0);
        let wind = Vec3::new(direction.cos(), direction.sin(), 0.0);
        // The branches are in the order of their heights, and the game has the numbers of a tree in its record.
        let numbers = original_flexibility(&game, OF_BRANCHES, flexibility);
        let bones: Vec<_> = turns.iter().zip(0..).map(|((own, _, model), parent)| Bone {
            own: rows(own), points_to: model.x_axis, parent,
        }).collect();
        let parents: Vec<_> = turns.iter().map(|(_, parent, _)| Aligned(rows(&parent.transpose()))).collect();
        let nodes: Vec<_> = turns.iter().map(|_| Memory::new()).collect();
        let places: Vec<_> = nodes.iter().map(|node| node.address()).collect();
        let mut theirs = Memory::new();
        theirs.set_transform(0x70, &place(tree));
        theirs.set(0x1b8, material_distance);
        theirs.set(TIME, time);
        theirs.set(0x1e8, turns.len() as u32);
        set_list(&mut theirs, 0x208, &places);
        // SAFETY: the type of the global, and the signature of `UpdateBranchAnimations_Impl`, for a tree with as many bones as
        // branches.
        unsafe {
            game.global::<Vec3>(WIND_DIRECTION).write(wind);
            game.function::<Update>(UPDATE)(
                &raw const *theirs, &raw const numbers, bones.as_ptr(), parents.as_ptr().cast(), strength(speed),
            );
        }
        let count = ours.moving(material_distance);
        let flexibility = Flexibility::new(flexibility);
        let breeze = Breeze { direction: wind, strength: strength(speed), seconds: time };
        let mut turned = ours.sway(count, tree, &breeze, &flexibility, &waves).into_iter();
        for node in &nodes {
            let theirs: [[f32; 4]; 3] = node.get(0x30);
            let expected = turned.next().map_or([[0.0; 4]; 3], |turned| rows(&turned));
            check_close("branch", expected.as_flattened(), theirs.as_flattened(), 4e-3)?;
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn trees_are_as_flexible(branches in -2.0_f32..30.0, speed in -5.0_f32..30.0) {
        let game = game();
        let leaves = Leaves::with_flexibility(branches);
        prop_assert_eq!([leaves.amplitude, leaves.frequency], &original_flexibility(&game, OF_LEAVES, branches)[10..]);
        let [_, _, _, front, back, side, front_rate, back_rate, side_rate, ..] = original_flexibility(&game, OF_BRANCHES, branches);
        let ours = Flexibility::new(branches);
        prop_assert_eq!([ours.front, ours.back, ours.side], [front, back, side]);
        prop_assert_eq!([ours.rate, ours.rate, ours.side_rate], [front_rate, back_rate, side_rate]);
        let (manager, scene) = (Memory::new(), Memory::new());
        // SAFETY: the type of the global, and the signature of `BSTreeManager::SetWindMagnitude`.
        unsafe {
            game.global::<*const Memory>(SCENE).write(&raw const *scene);
            let set: unsafe extern "win64" fn(*const Memory, f32) = game.function(0x1_4069_6160);
            set(&raw const *manager, speed);
            game.global::<*const Memory>(SCENE).write(ptr::null());
        }
        prop_assert_eq!(strength(speed), manager.get::<f32>(0x78));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn surfaces_sway_the_same(
        wind in (0.0_f32..6.25, prop::array::uniform2(0.0_f32..1.5), 0.5_f32..4.0), (before, passed) in (0.0_f32..1e5, 0.0_f32..0.125),
        (kind, amplitude, rate) in (0_u8..3, 0.0_f32..20.0, 0.0_f32..8.0), radius in prop_oneof![Just(0.0_f32), 1.0_f32..500.0],
    ) {
        let (angle, speeds, frequency) = wind;
        // Nothing, leaves or a cable.
        let sway = Sway {
            wind: Wind { angle, speeds, frequency },
            seconds: [before, before + passed],
            leaves: (kind == 1).then_some(sway::Leaves { reach: amplitude, rate }),
            cable_rate: (kind == 2).then_some(rate),
            radius,
        };
        let shader = shader();
        let place = Transform::IDENTITY;
        let ours = vertex_geometry(&shader, &place, &place, &sway);
        let theirs = original_sway(&game(), &shader, &sway);
        for (place, (&ours, &theirs)) in ours.iter().zip(&theirs).enumerate() {
            prop_assert!(is_close(ours, theirs), "at {place}: {ours} and {theirs}");
        }
    }
}

const VERTEX_SHADER: usize = 0x1_4673_2e10;

/// Stands for `NiObject::IsLeafAnimNode` of one that is.
extern "win64" fn itself(node: usize) -> usize {
    node
}

#[repr(C, align(16))]
struct Aligned([[f32; 4]; 3]);

const OF_BRANCHES: u32 = 1;
const OF_LEAVES: u32 = 2;
/// Where the record of a tree has its numbers.
const DATA: usize = 0xd8;

/// The numbers that the game makes of the flexibility of branches or leaves, as they are in a record.
fn original_flexibility(game: &Game, part: u32, flexibility: f32) -> [f32; 12] {
    let tree = Memory::new();
    // SAFETY: the signature of `BSTreeManager::SetTreeFlexibility`.
    unsafe {
        let set: unsafe extern "win64" fn(usize, *const Memory, f32, u32) = game.function(0x1_4069_61c0);
        set(0, &raw const *tree, flexibility, part);
    }
    tree.get(DATA)
}

/// A shader for corners with all constants that wind needs.
fn shader() -> Shader<'static> {
    const PLACES: [(usize, u8); 5] = [(1, 0), (2, 16), (7, 32), (16, 36), (17, 40)];
    let mut constants = [0xff; 32];
    for (constant, place) in PLACES {
        constants[constant] = place;
    }
    let mut buffers = [0; 4];
    buffers[2] = (SIZE / 4) as u8;
    Shader { number: 0, input: 0, constants, buffers, code: &[] }
}

/// What `BSDFPrePassShader::SetupGeometry` writes for the corners of something in the wind.
fn original_sway(game: &Game, shader: &Shader<'_>, sway: &Sway) -> Vec<f32> {
    const SET_UP: usize = 0x1_4286_3c20;
    const SURFACE: usize = 0x1_4308_59f8;
    const CABLE: usize = 0x1_4309_5b98;
    const SHAPE: usize = 0x1_42e1_6ae8;
    const IS_LEAF_NODE: usize = 0x220 / 8;
    const ANGLE: usize = 0x1_4672_1ad4;
    const LEAST_SPEED: usize = 0x1_4672_1ad8;
    const MOST_SPEED: usize = 0x1_438c_5098;
    const FREQUENCY: usize = 0x1_438c_509c;
    /// As the game has the parts of a turn.
    #[expect(clippy::approx_constant, reason = "the original has only these digits")]
    const TURNS: f32 = 6.28318 / 600.0;

    let (technique, features) = match sway.cable_rate {
        Some(_) => (Technique::WIND | Technique::PIPBOY_SCREEN, Features::WIND | Features::PIPBOY_SCREEN),
        None => (Technique::WIND, Features::WIND),
    };
    let [mut material, mut property, mut geometry, mut pass, mut alpha, mut node] = [(); 6].map(|()| Memory::new());
    let mut functions = [nothing as *const c_void; 128];
    let own_light = Vec3::ZERO;
    let [before, now] = sway.seconds;
    material.set(0, functions.as_ptr());
    property.set(0, if sway.cable_rate.is_some() { CABLE } else { SURFACE });
    property.set(0x28, 1.0_f32);
    property.set(0x30, features.bits());
    property.set(0x48, node.address());
    property.set(0x58, material.address());
    property.set(0xb8, &raw const own_light);
    property.set(0xc8, 1.0_f32);
    property.set(0xf4, sway.cable_rate.unwrap_or(0.0));
    let of_node = {
        functions[IS_LEAF_NODE] =
            if sway.leaves.is_some() { itself as *const c_void } else { nothing as *const c_void };
        functions
    };
    node.set(0, of_node.as_ptr());
    node.set(0xbc, sway.radius);
    let leaves = sway.leaves.unwrap_or(sway::Leaves { reach: 0.0, rate: 0.0 });
    node.set(0x1c0, [0.0, leaves.reach, leaves.rate, 0.0, before * TURNS]);
    alpha.set(0x28, 0_u16);
    geometry.set(0, SHAPE);
    geometry.set_transform(0x70, &Transform::IDENTITY);
    geometry.set_transform(0xc0, &Transform::IDENTITY);
    geometry.set(0x130, alpha.address());
    geometry.set(0x138, property.address());
    geometry.set(0x158, 10_u8);
    pass.set(0x10, property.address());
    pass.set(0x18, geometry.address());
    pass.set(0x48, technique.bits());
    let (state, scene) = (Memory::new(), Memory::new());
    // SAFETY: the types of the globals, and the objects have all that `SetupGeometry` reads. The test holds the game's lock.
    unsafe {
        game.global::<*const Memory>(SCENE).write(&raw const *scene);
        game.global::<f32>(SECONDS).write(now);
        game.global::<f32>(WIND_NOW).write(1.0);
        game.global::<[f32; 2]>(LEAF_RANGE).write([1.0, 2.0]);
        game.global::<f32>(ANGLE).write(sway.wind.angle);
        game.global::<f32>(LEAST_SPEED).write(sway.wind.speeds[0]);
        game.global::<f32>(MOST_SPEED).write(sway.wind.speeds[1]);
        game.global::<f32>(FREQUENCY).write(sway.wind.frequency);
        let [vertex, _] = constants(game, (SET_UP, Level::Geometry), shader, technique.bits(), &pass, state);
        game.global::<*const Memory>(SCENE).write(ptr::null());
        vertex
    }
}

/// The bytes of the only mesh with branches that the wind moves, and of one whose classes the game knows.
fn tree_with_branches() -> [Vec<u8>; 2] {
    const MESHES: [&str; 2] =
        ["Meshes\\Landscape\\Trees\\TreeMapleForest01_Skinned.nif", "Meshes\\Effects\\DefaultTracerBeam.nif"];
    let archives = archives();
    let (_, archive) = archives.iter().find(|(path, _)| path.ends_with("Fallout4 - Meshes.ba2")).expect("the archive");
    MESHES.map(|path| archive.read(archive.find(path).expect("the mesh")).expect("a whole file"))
}

#[test]
#[ignore = "needs the game's files"]
fn trees_have_the_same_branches() {
    const CLASSES: [&str; 3] = ["NiNode", "BSTreeNode", "BSMultiBoundNode"];
    const REFERENCE: usize = 0x110;
    const BASE: usize = 0xe0;
    const BONES: usize = DATA + 0x30;
    const PLACES: usize = 0x208;
    let [file, other] = tree_with_branches();
    let mesh = Nif::read(&file).unwrap();
    let (blocks, ours) = Branches::of_mesh(&mesh).expect("it has branches");
    let game = game();
    prepare_tables(&game);
    let numbers = original_flexibility(&game, OF_BRANCHES, 5.0);
    // This prepares the list of classes.
    game.load_scene(other, |class| class == "NiNode" || class == "BSFadeNode");
    // SAFETY: the signature of `NiStream::RegisterLoader`.
    unsafe {
        let register: unsafe extern "win64" fn(*const i8, usize) = game.function(0x1_41bb_a390);
        register(c"BSTreeNode".as_ptr(), 0x1_427d_41d0);
    }
    let root = game.load_scene(file, |class| CLASSES.contains(&class));
    root.update(None);
    let [mut reference, mut base, mut manager] = [(); 3].map(|()| Memory::new());
    reference.set(BASE, base.address());
    base.set(DATA, [5.0_f32; 2]);
    manager.set(0, [true; 3]);
    // SAFETY: the signature of `BSTreeManager::AddSkinnedTree`, the field for the reference, and then the lists of a tree and
    // of its record, which the game has made.
    unsafe {
        root.set(REFERENCE, reference.address());
        game.function::<unsafe extern "win64" fn(*const Memory, usize)>(0x1_4069_5000)(
            &raw const *manager,
            root.address(),
        );
        let places = root.get::<*const usize>(PLACES);
        let names: Vec<_> =
            blocks.iter().map(|&block| mesh.blocks[block].placed().unwrap().object.name.to_string()).collect();
        let nodes: Vec<&Memory> = (0..ours.0.len()).map(|index| &*(*places.add(index) as *const Memory)).collect();
        let (lists, waves) = (&*base.get::<*const Memory>(BONES), game.settings::<Waves>(0));
        let count = lists.get::<u32>(8 + 0x10) as usize;
        assert!(count >= 2 && count == nodes.len(), "{} branches, and {count}", nodes.len());
        game.global::<Vec3>(WIND_DIRECTION).write(Vec3::X);
        root.set(TIME, 7.5_f32);
        game.function::<Update>(UPDATE)(
            root.address() as *const Memory,
            &raw const numbers,
            lists.get(8),
            lists.get(0x20),
            0.05,
        );
        // The place of the root in the world is that in its file.
        let tree = root.get::<[[f32; 4]; 3]>(0x70).map(|[x, y, z, _]| [x, y, z]);
        let breeze = Breeze { direction: Vec3::X, strength: 0.05, seconds: 7.5 };
        let tree = Mat3::from_cols_array_2d(&tree);
        let turned = ours.sway(ours.moving(0.0), tree, &breeze, &Flexibility::new(5.0), &waves);
        assert_eq!(turned.len(), count);
        for ((node, name), turned) in nodes.iter().zip(&names).zip(&turned) {
            let theirs: [[f32; 4]; 3] = node.get(0x30);
            check_close(name, rows(turned).as_flattened(), theirs.as_flattened(), 4e-3).unwrap();
        }
    }
}
