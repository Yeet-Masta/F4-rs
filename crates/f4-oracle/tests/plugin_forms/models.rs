//! How large loaded models are, which of their nodes are for a stage of damage, and what armor does to bones.

use std::{
    cell::{Cell, RefCell},
    ffi::{CStr, CString, c_char, c_void},
    sync::Once,
};

use f4_core::{maths::Transform, random::Random};
use f4_formats::{
    body::read_bone_scales,
    nif::{Block, Link, Nif},
};
use f4_forms::{
    Form, FormType,
    equipment::{ArmorModel, extra::Sex},
    furnishing::Static,
    model::extra::{Bounds, StagePart, nodes_for_stage},
};
use f4_oracle::{
    data::{archives, path_of},
    game::{Game, game},
    records::GameForm,
    scenes::SceneObject,
    shading::{Memory, nothing},
};
use glam::{EulerRot, Mat3, Vec3};

use crate::{field, numbers, read};

/// Classes that the game has to know before it loads meshes, each with what makes an object of it.
const LOADERS: [(&CStr, usize); 11] = [
    (c"BSPSysInheritVelocityModifier", 0x1_41c5_ca10),
    (c"BSPSysRecycleBoundModifier", 0x1_41c7_edc0),
    (c"BSParentVelocityModifier", 0x1_41cf_c080),
    (c"BSBlastNode", 0x1_41cc_0440),
    (c"BSDamageStage", 0x1_41cc_08a0),
    (c"BSLeafAnimNode", 0x1_427d_39b0),
    (c"BSTreeNode", 0x1_427d_41d0),
    (c"BSSubIndexTriShape", 0x1_41cd_4e50),
    (c"BSMeshLODTriShape", 0x1_428b_d030),
    (c"BSMasterParticleSystem", 0x1_41cf_9fe0),
    (c"BSBound", 0x1_41cd_7880),
];

/// Whether the game loads the blocks of a class: only what has a place, boxes, and what particles cannot do without.
fn is_needed(class: &str) -> bool {
    class.ends_with("Node") && class != "BSFurnitureMarkerNode"
        || class.ends_with("TriShape")
        || ["BSDamageStage", "BSMasterParticleSystem", "NiParticleSystem", "BSBound"].contains(&class)
        || class.contains("PSys") && !class.ends_with("Ctlr")
        || ["BSWindModifier", "BSParentVelocityModifier"].contains(&class)
}

fn prepare(game: &Game, mesh: &[u8]) {
    static READY: Once = Once::new();
    READY.call_once(|| {
        // This prepares the list of classes.
        game.load_scene(mesh.to_vec(), |class| class == "NiNode");
        // SAFETY: the signature of `NiStream::RegisterLoader`, and the addresses of what makes an object of each class.
        unsafe {
            let register: unsafe extern "win64" fn(*const i8, usize) = game.function(0x1_41bb_a390);
            for (class, create) in LOADERS {
                register(class.as_ptr(), create);
            }
        }
    });
}

/// Some of the owner's meshes: each so many-th, more of those that can break, and two that have triangles, particles and
/// a shape for editors, which is rare.
fn meshes() -> Vec<(String, Vec<u8>)> {
    const STEP: usize = 130;
    const MIXED: [&str; 2] = ["cigar_lit.nif", "teleporteremitter01.nif"];
    let mut meshes = Vec::new();
    for (_, archive) in archives() {
        let mut others = 0;
        for entry in archive.entries() {
            let path = path_of(entry).to_ascii_lowercase();
            if !path.ends_with(".nif") || path.contains("facegen") || path.contains("precombined") {
                continue;
            }
            others += 1;
            let can_break = path.contains("vehicle") || path.contains("explod");
            let is_mixed = MIXED.iter().any(|name| path.ends_with(name));
            if others % STEP == 0 || can_break && others % 4 == 0 || is_mixed {
                meshes.push((path, archive.read(entry).unwrap()));
            }
        }
    }
    meshes
}

/// The blocks of a mesh that are below its root, from top to bottom, as [`SceneObject::all`] has them.
fn all_below(mesh: &Nif, root: Link, all: &mut Vec<Link>) {
    let Some(block) = mesh.get(root).filter(|block| block.placed().is_some() && is_needed(block.kind())) else {
        return;
    };
    all.push(root);
    block.node().into_iter().flat_map(|node| &node.children).for_each(|&child| all_below(mesh, child, all));
}

/// Gives the shapes of the game their vertices, which it has given to the graphics card.
///
/// What it returns has to stay as long as they are used.
fn give_vertices(theirs: &[SceneObject<'_>], mesh: &Nif, ours: &[Link]) -> Vec<Box<Memory>> {
    const DATA: usize = 0x148;
    const LAYOUT: usize = 0x150;
    const VERTICES: usize = 0x28;
    let shapes = theirs.iter().zip(ours).filter_map(|(theirs, &ours)| Some((theirs, mesh.get(ours)?.shape()?)));
    let give = |(theirs, shape): (&SceneObject<'_>, &f4_formats::nif::shape::TriShape)| {
        let mut data = Memory::new();
        // What its vertices consist of comes first.
        data.set(0, shape.geometry.layout.bits);
        data.set(VERTICES, shape.vertices.as_ptr());
        // SAFETY: a shape has the address of its data here, and what its vertices consist of again.
        unsafe {
            theirs.set(DATA, if shape.vertices.is_empty() { 0 } else { data.address() });
            theirs.set(LAYOUT, shape.geometry.layout.bits);
        }
        data
    };
    shapes.map(give).collect()
}

/// A rotation as the game has it: with a fourth number in each row, and where its instructions need it.
#[repr(align(16))]
#[expect(dead_code, reason = "only the game reads it")]
struct Rotation([f32; 12]);

/// Gives the data of a shape itself as the access to it.
extern "win64" fn access(_: usize, data: usize, _: bool) -> usize {
    data
}

thread_local! {
    /// Whether the form of the game shows what only editors should show.
    static SHOWS_MARKERS: Cell<bool> = const { Cell::new(false) };
}

extern "win64" fn shows_markers(_: usize) -> bool {
    SHOWS_MARKERS.get()
}

fn same_box(ours: Option<Bounds>, theirs: Option<Bounds>) -> bool {
    let close =
        |ours: Vec3, theirs: Vec3| (ours - theirs).abs().max_element() <= 0.01 + theirs.abs().max_element() * 1e-5;
    match (ours, theirs) {
        (None, None) => true,
        (Some(ours), Some(theirs)) => close(ours.low, theirs.low) && close(ours.high, theirs.high),
        _ => false,
    }
}

/// Compares the nodes for stages of damage, and gives how many there are of both kinds.
fn same_nodes(game: &Game, mesh: &Nif, ours: &[Link], scene: usize, theirs: &[SceneObject<'_>]) -> [usize; 2] {
    let mut nodes = [0; 2];
    for (kind, (part, address)) in
        [(StagePart::Blast, 0x1_4013_bb60), (StagePart::Look, 0x1_4013_bf40)].into_iter().enumerate()
    {
        for stage in 0..5 {
            let mut found = [0_usize; 3];
            // SAFETY: the signature of `FindBlastNodes` and `FindDamageStageNodes`, and the array that they fill.
            let found: Vec<usize> = unsafe {
                game.function::<unsafe extern "win64" fn(usize, usize, u32, *mut usize)>(address)(
                    0,
                    scene,
                    stage,
                    found.as_mut_ptr(),
                );
                GameForm { address: found.as_ptr().addr() }.array(0)
            };
            let place = |address: &usize| ours[theirs.iter().position(|one| one.address() == *address).unwrap()];
            let found: Vec<_> = found.iter().map(place).collect();
            assert_eq!(nodes_for_stage(mesh, ours[0], part, stage), found);
            nodes[kind] += found.len();
        }
    }
    nodes
}

/// Where a model is, and how it is turned and scaled.
fn place_of_model(random: &mut Random) -> Transform {
    let mut number = || random.below(600) as f32 * 0.01;
    Transform {
        rotation: Mat3::from_euler(EulerRot::XYZ, number(), number(), number()),
        translation: Vec3::new(number(), number(), number()) * 50.0,
        scale: 0.5 + number(),
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn models_are_as_large_and_break_the_same() {
    /// `TESBoundObject::CalcBoundingBox`, `SetBoundMinMax` and the functions of the graphics card that they use.
    const MEASURE: usize = 0x1_4032_4960;
    const SET: usize = 0x1_4032_4630;
    const ACCESS: usize = 0x1_41d0_dd30;
    const RELEASE: usize = 0x1_41d0_dec0;
    /// What reads the file with the segments of a shape.
    const READ_SEGMENTS: usize = 0x1_41d2_a2f0;
    /// Where forms have their box.
    const BOX: usize = 0x20;
    type Measure = unsafe extern "win64" fn(
        *const Memory,
        usize,
        *mut [f32; 3],
        *mut [f32; 3],
        *const [f32; 3],
        *const Rotation,
        *const f32,
    ) -> bool;

    let mut game = game();
    // SAFETY: the signatures of the originals.
    unsafe {
        game.replace(ACCESS, access as *const c_void);
        game.replace(RELEASE, nothing as *const c_void);
        game.replace(READ_SEGMENTS, nothing as *const c_void);
    }
    // The form is only asked these three.
    let mut functions = Box::new([0_usize; 0x60]);
    functions[0x280 / 8] = shows_markers as *const () as usize;
    functions[0x2c0 / 8] = nothing as *const () as usize;
    let mut random = Random::new(1);
    let (mut boxes, mut written, mut largest, mut nodes) = (0, 0, 0, [0; 2]);
    let meshes = meshes();
    for (path, contents) in &meshes {
        prepare(&game, contents);
        let mesh = Nif::read(contents).unwrap();
        let root = mesh.roots[0];
        if !mesh.get(root).is_some_and(|block| block.node().is_some()) {
            continue;
        }
        let scene = game.load_scene(contents.clone(), is_needed);
        let theirs = scene.all();
        let mut ours = Vec::new();
        all_below(&mesh, root, &mut ours);
        assert_eq!(ours.len(), theirs.len(), "{path}");
        let _vertices = give_vertices(&theirs, &mesh, &ours);

        for with_markers in [false, true] {
            SHOWS_MARKERS.set(with_markers);
            let mut form = Memory::new();
            form.set(0, functions.as_ptr());
            let place = if random.below(2) == 0 { Transform::IDENTITY } else { place_of_model(&mut random) };
            let mut memory = Memory::new();
            memory.set_transform(0, &place);
            let (rotation, at) = (Rotation(memory.get(0)), memory.get::<[f32; 3]>(0x30));
            let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
            // SAFETY: the signature of `CalcBoundingBox`, and the form has the functions that it asks.
            let is_measured = unsafe {
                game.function::<Measure>(MEASURE)(
                    &raw const *form,
                    scene.address(),
                    &raw mut low,
                    &raw mut high,
                    &raw const at,
                    &raw const rotation,
                    &raw const place.scale,
                )
            };
            let theirs = is_measured.then(|| Bounds { low: low.into(), high: high.into() });
            let ours = Bounds::of_model(&mesh, root, place, with_markers);
            assert!(same_box(ours, theirs), "{path}: {ours:?} is not {theirs:?}");
            boxes += usize::from(is_measured);
            largest += usize::from(low[0] == f32::from(i16::MIN));

            // The box that a form keeps, if it has none yet.
            let old = [None, Some([[0; 3]; 2]), Some([[i16::MIN, 0, 0], [5; 3]]), Some([[1; 3], [2; 3]])]
                [random.below(4) as usize];
            form.set(BOX, old.unwrap_or_default());
            // SAFETY: the signature of `SetBoundMinMax`.
            unsafe {
                game.function::<unsafe extern "win64" fn(*mut Memory, usize)>(SET)(&raw mut *form, scene.address());
            }
            let mut kept = Form::<Static> { bounds: old, ..Form::default() };
            kept.measure(&mesh, root, with_markers);
            let theirs: [[i16; 3]; 2] = form.get(BOX);
            let distance = kept
                .bounds
                .unwrap_or_default()
                .as_flattened()
                .iter()
                .zip(theirs.as_flattened())
                .map(|(ours, theirs)| ours.abs_diff(*theirs))
                .max();
            // The last bit can move a number over a whole one.
            assert!(distance <= Some(1), "{path}: {:?} is not {theirs:?}", kept.bounds);
            written += usize::from(mesh.blocks.iter().any(|block| matches!(block, Block::BSBound(_))));
        }

        for (count, found) in nodes.iter_mut().zip(same_nodes(&game, &mesh, &ours, scene.address(), &theirs)) {
            *count += found;
        }
    }
    println!("{} meshes, {boxes} boxes, {largest} without an end, {written} written, {nodes:?} nodes", meshes.len());
    assert!(boxes > 300 && largest > 0 && written > 0 && nodes.iter().all(|&count| count > 10));
}

thread_local! {
    /// What is in the file that the game reads next, and the name that it asked for.
    static FILE: RefCell<(Option<CString>, String)> = RefCell::default();
}

/// Stands for `ReadJSONFile`. The game understands the text itself.
unsafe extern "win64" fn read_json(name: *const c_char, value: usize) -> bool {
    // SAFETY: the signatures of the constructor of `Json::Reader` and of its `parse`. The reader is smaller than its
    // place. The caller has the game.
    unsafe {
        let name = CStr::from_ptr(name).to_str().unwrap().to_owned();
        FILE.with_borrow_mut(|(text, asked)| {
            *asked = name;
            let Some(text) = text else { return false };
            let mut reader = Memory::new();
            let make: unsafe extern "win64" fn(*mut Memory) = std::mem::transmute(0x1_4148_9630_usize);
            make(&raw mut *reader);
            let parse: unsafe extern "win64" fn(*mut Memory, *const c_char, *const c_char, usize, bool) -> bool =
                std::mem::transmute(0x1_4149_9e40_usize);
            let is_read =
                parse(&raw mut *reader, text.as_ptr(), text.as_ptr().add(text.as_bytes().len()), value, false);
            assert!(is_read);
            true
        })
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn armor_changes_bones_the_same() {
    /// Where armor models have their changes of bones, for men and for women.
    const SCALES: usize = 0x218;
    /// Where the executable has the address of `sscanf`.
    const SCAN: usize = 0x1_42c1_79e0;
    unsafe extern "win64" fn scan(from: *const c_char, format: *const c_char, number: *mut c_void) -> i32 {
        // SAFETY: the game has a place for the number.
        unsafe { libc::sscanf(from, format, number) }
    }
    let mut game = game();
    // SAFETY: the signature of the original.
    unsafe {
        game.replace(0x1_401c_f850, read_json as *const c_void);
        game.global::<usize>(SCAN).write(scan as *const () as usize);
    }
    let mut random = Random::new(2);
    let (mut count, mut changed) = (0, 0);
    for _ in 0..1000 {
        let number = |sex: u32, bone: &str, size: f32| {
            let size = [size, 0.0, 0.5].map(f32::to_bits);
            [field(b"BSMP", &numbers(&[sex])), field(b"BSMB", bone.as_bytes()), field(b"BSMS", &numbers(&size))]
                .concat()
        };
        let model = ["Clothes\\Hat.nif\0", "Clothes\\M.Hat\0", "Clothes.2\\Hat\0", "\0"][random.below(4) as usize];
        let mut data = [number(0, "Head\0", 0.25), number(1, "Neck\0", 0.5)].concat();
        for tag in [b"MOD2", b"MOD3"] {
            data.extend(field(tag, model.as_bytes()));
        }
        let form = game.load_form(ArmorModel::TAG, 131, &data);
        let mut ours = read::<ArmorModel>(131, &data).data;
        for _ in 0..3 {
            let entries: Vec<_> = (0..random.below(4))
                .map(|bone| {
                    let mut size = || [1.0, 1.00005, 1.0002, 0.5, 2.5][random.below(5) as usize];
                    let [x, y, z] = [size(), size(), size()];
                    format!(r#"{{ "Name": "Bone{bone}", "Scale": {{ "x": {x:?}, "y": {y:?}, "z": {z:?} }} }}"#)
                })
                .collect();
            let text = (random.below(4) != 0).then(|| format!("[{}]", entries.join(",")));
            FILE.set((text.clone().map(|text| CString::new(text).unwrap()), String::new()));
            let (sex, place) = [(Sex::Male, 0), (Sex::Female, 1)][random.below(2) as usize];
            let clear = random.below(2) == 0;
            // SAFETY: the signature of `ImportBoneScaleModifiers`.
            let theirs = unsafe {
                game.function::<unsafe extern "win64" fn(usize, u32, bool) -> bool>(0x1_4032_f3b0)(
                    form.address,
                    place,
                    clear,
                )
            };
            let mut asked = String::new();
            let found = ours.import_bone_scales(sex, clear, |name| {
                name.clone_into(&mut asked);
                text.filter(|_| !entries.is_empty()).map(|text| read_bone_scales(text.as_bytes()).unwrap())
            });
            assert_eq!(found, theirs, "{entries:?}");
            let their_name = FILE.take().1.to_lowercase();
            assert_eq!(if asked.is_empty() { asked } else { format!("meshes\\{}", asked.to_lowercase()) }, their_name);
            for (place, ours) in ours.bone_scales.iter().enumerate() {
                // SAFETY: the places and types are those of the original's map.
                let mut theirs: Vec<_> = unsafe {
                    let map = GameForm { address: form.get(SCALES + place * 8) };
                    let count = if map.address == 0 { 0 } else { map.get::<u32>(0xc) as usize };
                    let entries = (0..count).map(|place| GameForm { address: map.get::<usize>(0x28) + place * 0x20 });
                    let used = entries.filter(|entry| entry.get::<usize>(0x18) != 0);
                    used.map(|entry| (game.text(entry.address).to_lowercase(), entry.get::<[u32; 3]>(8))).collect()
                };
                theirs.sort();
                let mut ours: Vec<_> =
                    ours.iter().map(|(bone, size)| (bone.to_lowercase(), size.map(f32::to_bits))).collect();
                ours.sort();
                assert_eq!(ours, theirs);
            }
            count += 1;
            changed += usize::from(found);
        }
    }
    println!("{changed} of {count} files changed something");
    assert!(changed > 300);
}
