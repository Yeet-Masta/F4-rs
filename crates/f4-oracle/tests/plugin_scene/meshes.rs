//! `f4_scene::mesh::extra`, `f4_formats::nif::shape::extra` and `f4_formats::body::extra` against the game.

use std::{collections::BTreeMap, ffi::CString, ffi::c_void, ptr, sync::Mutex};

use f4_core::{
    maths::{Transform, rotation},
    name::Name,
    random::Random,
};
use f4_formats::{
    body::SegmentBones,
    nif::{
        Block, Link, Nif,
        shape::{
            LevelsTriShape, Segments, TriShape, VertexLayout, VertexPart,
            extra::{Levels, Packing},
        },
    },
};
use f4_oracle::{
    game::{Game, game, text},
    scenes::SceneObject,
    shading::{Memory, nothing},
};
use f4_scene::mesh::extra::{
    draw_always, editor_alpha_threshold, has_no_animation_sync_y, has_same_structure, normals_at, points_at,
    undo_combination, update_always,
};
use glam::Vec3;

use super::original::{link, meshes, name, pairs, prepare, rename};

const FLAGS: usize = 0x108;
/// Where the flags of an object are that a file has. The game sets others while it loads.
const OF_FILE: u32 = 0xff_ffff;

fn is_needed(class: &str) -> bool {
    const ALL: [&str; 9] = [
        "NiNode",
        "BSLeafAnimNode",
        "BSTreeNode",
        "BSValueNode",
        "BSOrderedNode",
        "NiBillboardNode",
        "BSTriShape",
        "BSSubIndexTriShape",
        "NiAlphaProperty",
    ];
    ALL.contains(&class)
}

/// What the flags of all objects are, here and in the game.
fn same_flags(mesh: &Nif, nodes: &[(usize, SceneObject)], of: u32) -> Result<(), String> {
    for &(number, object) in nodes {
        let ours = mesh.blocks[number].placed().unwrap().flags;
        // SAFETY: everything that has a place has its flags here.
        let theirs = unsafe { object.get::<u32>(FLAGS) };
        if ours & of != theirs & of {
            return Err(format!("{ours:#x} instead of {theirs:#x} for {number}"));
        }
    }
    Ok(())
}

/// Meshes, each with a seed, loaded by the game. One of the names below the root is that of a joined shape.
fn each_scene(game: &Game, one_of: u32, mut check: impl FnMut(&str, Nif, &[(usize, SceneObject)], &mut Random)) -> u32 {
    let mut count = 0;
    for (path, contents) in meshes(one_of) {
        let mut random = Random::new(contents.len() as u32);
        let Ok(mesh) = Nif::read(&contents) else { continue };
        let Some(root) = mesh.get(mesh.roots[0]).filter(|root| is_needed(root.kind())).and_then(Block::node) else {
            continue;
        };
        let children: Vec<_> = root.children.iter().filter_map(|&child| mesh.get(child)?.placed()).collect();
        let root_name = root.placed.object.name.to_string();
        let joined = (!children.is_empty()).then(|| children[random.below(children.len() as u32) as usize].object.name);
        let contents = rename(&contents, |text| {
            let is_it = joined.is_some_and(|joined| *joined == *text) && !text.is_empty() && *text != *root_name;
            is_it.then(|| format!("{root_name}Combined"))
        });
        let mut mesh = Nif::read(&contents).unwrap();
        // What the game does without here is not there for us either.
        let is_there: Vec<_> = mesh.blocks.iter().map(|block| is_needed(block.kind())).collect();
        for children in mesh.blocks.iter_mut().filter_map(|block| Some(&mut block.node_mut()?.children)) {
            children.iter_mut().for_each(|child| child.0 = child.0.filter(|&child| is_there[child]));
        }
        prepare(game, &contents);
        let root = game.load_scene(contents, is_needed);
        let Some(nodes) = pairs(&mesh, root, is_needed) else { continue };
        check(&path, mesh, &nodes, &mut random);
        count += 1;
    }
    count
}

fn ready() -> std::sync::MutexGuard<'static, Game> {
    let mut game = game();
    // SAFETY: this would read the file with the bones of segments, and nobody uses a result.
    unsafe { game.replace(0x1_41b9_b9d0, nothing as *const c_void) };
    game
}

#[test]
#[ignore = "needs the game's executable and files"]
fn objects_change_as_in_the_game() {
    let game = ready();
    let (mut with_threshold, mut without_joined) = (0, 0);
    let mut last: Option<(Nif, usize)> = None;
    let mut same = [0; 2];
    let count = each_scene(&game, 40, |path, mut mesh, nodes, random| {
        let (root_number, root) = nodes[0];
        let fail = |what: &'static str| move |error: String| -> () { panic!("{path}, {what}: {error}") };
        for &(number, object) in nodes {
            let placed = mesh.blocks[number].placed_mut().unwrap();
            // Flags that plugins set.
            placed.flags = (placed.flags ^ random.number() & 0x2_081e) & OF_FILE;
            // SAFETY: the flags, and the signature of two questions about them.
            unsafe {
                object.set(FLAGS, object.get::<u32>(FLAGS) & !OF_FILE | placed.flags);
                let ask: unsafe extern "win64" fn(usize) -> u32 = game.function(0x1_4170_e490);
                assert_eq!(u32::from(has_no_animation_sync_y(placed)), ask(object.address()), "{path}");
                if let Some(shape) = mesh.blocks[number].shape() {
                    let property: unsafe extern "win64" fn(usize, u32) -> usize = game.function(0x1_41c1_b8d0);
                    let alpha = property(object.address(), 0);
                    assert_eq!(alpha != 0, mesh.get(shape.geometry.alpha).is_some(), "{path}");
                    if let (Some(alpha), Some(block)) = (link(object, 0x130), shape.geometry.alpha.0) {
                        // Hardly any file has the flag for editors.
                        let flags = random.number() as u16;
                        alpha.set(0x28, flags);
                        if let Block::NiAlphaProperty(alpha) = &mut mesh.blocks[block] {
                            alpha.flags = flags;
                        }
                    }
                }
            }
        }
        type Change = unsafe extern "win64" fn(usize);
        // SAFETY: the signatures of `GetEditorAlphaTestRef`, `NiNode::SameTopology`, `SetAlwaysDraw`,
        // `SetSelectiveUpdateFlagsTTTFRecursive` and `UndoCombinations`.
        unsafe {
            let threshold = game.function::<unsafe extern "win64" fn(usize) -> u16>(0x1_4281_cd00)(root.address());
            let ours = editor_alpha_threshold(&mesh, root_number);
            assert_eq!(ours.map_or(u16::MAX, u16::from), threshold, "{path}");
            with_threshold += u32::from(ours.is_some());

            let is_same: unsafe extern "win64" fn(usize, usize) -> bool = game.function(0x1_41b9_9b10);
            if let Some((other, address)) = &last {
                let ours = has_same_structure((&mesh, mesh.roots[0]), (other, other.roots[0]));
                assert_eq!(ours, is_same(root.address(), *address), "{path}");
                same[usize::from(ours)] += 1;
            }

            game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_41bb_b8d0)(0, root.address());
            update_always(&mut mesh, root_number);
            same_flags(&mesh, nodes, OF_FILE).unwrap_or_else(fail("updates"));
            game.function::<Change>(0x1_41c9_38f0)(root.address());
            draw_always(&mut mesh, root_number);
            same_flags(&mesh, nodes, OF_FILE).unwrap_or_else(fail("always drawn"));

            game.function::<Change>(0x1_41d2_c2d0)(root.address());
            undo_combination(&mut mesh, root_number);
            let children: Vec<usize> =
                (0..usize::from(root.get::<u16>(0x132))).map(|child| root.at(0x128).get(child * 8)).collect();
            let ours = &mesh.blocks[root_number].node().unwrap().children;
            // Those of other classes are missing for both.
            let is_there = |&child: &Link| mesh.get(child).is_some_and(|block| is_needed(block.kind()));
            let ours: Vec<_> = ours.iter().map(is_there).collect();
            let theirs: Vec<_> = (0..ours.len()).map(|child| children.get(child).is_some_and(|&it| it != 0)).collect();
            assert_eq!(ours, theirs, "{path}");
            without_joined += u32::from(ours.iter().any(|is_there| !is_there));
            let left: Vec<_> = nodes
                .iter()
                .copied()
                .filter(|(number, _)| f4_scene::mesh::extra::below(&mesh, root_number).contains(number))
                .collect();
            same_flags(&mesh, &left, OF_FILE).unwrap_or_else(fail("shown again"));
        }
        last = Some((mesh, root.address()));
    });
    println!(
        "{count} meshes, {with_threshold} thresholds, {without_joined} without the joined one, {same:?} structures"
    );
    assert!(count > 100 && with_threshold > 20 && without_joined > 50 && same.iter().all(|&times| times > 5));
}

/// What the game would put into its list, one after the other.
#[expect(clippy::vec_box, reason = "the game has their addresses")]
static FOUND: Mutex<Vec<Box<u32>>> = Mutex::new(Vec::new());

/// Stands for `BSTObjectArena::Reserve`, which makes room in a list.
unsafe extern "win64" fn reserve(_: usize) -> *mut u32 {
    let mut found = FOUND.lock().unwrap();
    found.push(Box::new(0));
    ptr::from_mut(&mut **found.last_mut().unwrap())
}

/// Changes one number of the segments in both.
fn disturb(segments: &mut Segments, data: SceneObject, random: &mut Random) {
    if segments.segments.is_empty() {
        return;
    }
    let number = random.below(segments.segments.len() as u32) as usize;
    let field = random.below(6) as usize;
    // SAFETY: the data has a list of segments here, each with these four numbers and another one.
    let set = |number: usize, field: usize, value: u32| unsafe { data.at(0x18).set(number * 0x14 + field * 4, value) };
    if field == 5 {
        // A part that has a part itself, with nothing else wrong.
        if let Some([whole, part, of_part]) =
            segments.segments.get_mut(number..number + 3).and_then(|three| three.first_chunk_mut())
            && whole.parts >= 2
        {
            (whole.parts, part.parts) = (1, 1);
            (of_part.parent, of_part.triangles) = (number as u32 + 1, 0);
            set(number, 3, 1);
            set(number + 1, 3, 1);
            set(number + 2, 2, number as u32 + 1);
            set(number + 2, 1, 0);
        }
        return;
    }
    let segment = &mut segments.segments[number];
    let value = [0, 1, 2, 3, u32::MAX, segment.start.wrapping_add(3), segment.triangles.wrapping_add(1)]
        [random.below(7) as usize];
    match field {
        0 => segment.start = value,
        1 => segment.triangles = value,
        2 => segment.parent = value,
        3 => segment.parts = value,
        // None at all.
        _ => return,
    }
    set(number, field, value);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn segments_answer_as_in_the_game() {
    const DATA: usize = 0x170;
    let mut game = ready();
    let (mut shapes, mut parts, mut valid, mut enabled) = (0, 0, [0; 2], [0; 2]);
    let check = |game: &Game| {
        each_scene(game, 8, |path, mut mesh, nodes, random| {
            for &(number, object) in nodes {
                let Block::BSSubIndexTriShape(shape) = &mut mesh.blocks[number] else { continue };
                let Some(data) = link(object, DATA) else { continue };
                let segments = &mut shape.segments;
                shapes += 1;
                let data_at = data.address();
                for (number, segment) in segments.segments.iter_mut().enumerate() {
                    // The game cuts off triangles that the shape does not have.
                    // SAFETY: the list of segments, see `disturb`.
                    segment.triangles = unsafe { data.at(0x18).get(number * 0x14 + 4) };
                }
                // SAFETY: the signatures of functions of `BSGeometrySegmentData` and of `BSGeometrySegmentFlagData`, and
                // the field with the number of triangles.
                unsafe {
                    let group_of: unsafe extern "win64" fn(usize, u32) -> u32 = game.function(0x1_41b9_d9a0);
                    for triangle in (0..=shape.shape.triangles.len() as u32).step_by(7) {
                        let ours = segments.group_of_triangle(triangle);
                        // The game gives the first group for a triangle that is in none.
                        let (group, part) = ours.map_or((0, 0xff), |(group, part)| (group, part.unwrap_or(0xff)));
                        let ours = ((group & 0xff) << 16 | (part & 0xff) << 8) as u32;
                        assert_eq!(ours, group_of(data_at, triangle), "{path}, triangle {triangle}");
                    }
                    game.function::<unsafe extern "win64" fn(usize)>(0x1_41b9_dae0)(data_at);
                    assert_eq!(segments.total_triangles(), data.get::<u32>(0x34), "{path}");

                    let find: unsafe extern "win64" fn(usize, u32, &usize, usize) = game.function(0x1_41b9_cd80);
                    for group in 0..segments.tops.len() {
                        for bone in ["RArm_UpperArm", "rleg_thigh", "Head", "LArm_ForeArm1", "no such bone"] {
                            FOUND.lock().unwrap().clear();
                            find(data_at, group as u32, &name(game, bone), 0);
                            let theirs: Vec<_> = FOUND.lock().unwrap().iter().map(|found| **found as usize).collect();
                            parts += theirs.len();
                            assert_eq!(segments.parts_of_bone(group, bone), theirs, "{path}, {bone}");
                        }
                    }

                    if let Some(shared) = link(data, 0x10) {
                        let bones = random_bones(segments.segments.len() as u32, random);
                        let set: unsafe extern "win64" fn(usize, u32, &usize) = game.function(0x1_41b9_a670);
                        shared.set(0x58, name(game, &bones.base));
                        bones
                            .others
                            .iter()
                            .for_each(|(&part, bone)| set(shared.address() + 0x28, part, &name(game, bone)));
                        let ask: unsafe extern "win64" fn(usize) -> bool = game.function(0x1_41b9_a840);
                        let ours = bones.all_are_enabled();
                        assert_eq!(ours, ask(shared.address() + 0x28), "{path}: {bones:?}");
                        enabled[usize::from(ours)] += 1;
                    }

                    for _ in 0..8 {
                        let ask: unsafe extern "win64" fn(usize) -> bool = game.function(0x1_41b9_cba0);
                        let ours = segments.is_valid();
                        assert_eq!(ours, ask(data_at), "{path}: {segments:?}");
                        valid[usize::from(ours)] += 1;
                        disturb(segments, data, random);
                    }
                }
            }
        })
    };
    // SAFETY: the signature of what is replaced.
    unsafe { game.with_replaced(0x1_41ba_05a0, reserve as *const c_void, check) };
    println!("{shapes} shapes, {parts} parts of bones, {valid:?} valid, {enabled:?} enabled");
    assert!(shapes > 100 && parts > 50 && valid.iter().chain(&enabled).all(|&times| times > 20));
}

fn random_bones(count: u32, random: &mut Random) -> SegmentBones {
    let mut bone = || Name::new(["Head", "Generic", "Arm", "Leg", "Neck", "Disabled"][random.below(6) as usize]);
    let base = bone();
    let others: Vec<_> = (0..2).map(|_| bone()).collect();
    let others = others.into_iter().enumerate().map(|(part, bone)| (part as u32 * count, bone));
    SegmentBones { base, others: others.collect::<BTreeMap<_, _>>() }
}

#[test]
#[ignore = "needs the game's executable"]
fn names_of_files_with_bones_are_those_of_the_game() {
    let game = game();
    for mesh in [r"Actors\Dog\Dog.nif", r"data\Meshes\Dog.nif", "Dog", r"MESHES/a\b.c.nif", ""] {
        let path = CString::new(mesh).unwrap();
        let mut name = [1_u8; 300];
        // SAFETY: the signature of `GetSSFMetadataFilename`.
        let theirs = unsafe {
            let make: unsafe extern "win64" fn(*const i8, *mut u8, usize) = game.function(0x1_41d2_a020);
            make(path.as_ptr(), name.as_mut_ptr(), name.len());
            text(name.as_ptr())
        };
        assert_eq!(SegmentBones::file_of(mesh), theirs);
    }
}

pub fn random_place(random: &mut Random) -> Transform {
    let axis = Vec3::new(random.signed_unit(), random.signed_unit(), 0.1 + random.unit()).normalize();
    let translation = Vec3::new(random.signed_unit(), random.signed_unit(), random.unit()) * 1000.0;
    Transform { rotation: rotation::from_axis(axis, random.angle()), translation, scale: 0.1 + random.unit() * 3.0 }
}

#[test]
#[ignore = "needs the game's executable"]
fn levels_layouts_and_points_are_those_of_the_game() {
    const PARTS: [VertexPart; 9] = [
        VertexPart::Position,
        VertexPart::Texture,
        VertexPart::SecondTexture,
        VertexPart::Normal,
        VertexPart::Tangent,
        VertexPart::Color,
        VertexPart::Bones,
        VertexPart::Land,
        VertexPart::Eye,
    ];
    let game = game();
    let mut random = Random::new(5);
    for _ in 0..2000 {
        let counts = [(); 3].map(|()| random.below(3) * random.below(500));
        let [mode, other] =
            [(); 2].map(|()| if random.below(2) == 0 { random.below(4) } else { 0x80 | random.below(3) });
        let levels = |mode: u32| match mode & 0x7f {
            count if mode & 0x80 == 0 => Levels::First(count as usize),
            level => Levels::Only(level as usize),
        };
        let shape = LevelsTriShape { shape: empty_shape(), triangles: counts };
        let (mut of_mesh, mut of_lod) = (Memory::new(), Memory::new());
        of_mesh.set(0x170, counts);
        of_lod.set(0x150, counts);
        let fades = random.below(2) == 0;
        // SAFETY: the signatures of `GetRenderable` and `GetStartIndex`, which only read the numbers of triangles.
        unsafe {
            let is_drawn: unsafe extern "win64" fn(*const Memory, u32, u32, bool) -> bool =
                game.function(0x1_428b_d200);
            let ours = shape.is_drawn(levels(mode), fades.then(|| levels(other)));
            assert_eq!(ours, is_drawn(&raw const *of_mesh, mode, other, fades), "{counts:?}, {mode:#x}, {other:#x}");
            let start: unsafe extern "win64" fn(*const Memory, u32) -> u32 = game.function(0x1_41bd_8b40);
            assert_eq!(shape.first_index_of(levels(mode)), start(&raw const *of_lod, mode), "{counts:?}, {mode:#x}");
        }

        let (mut packing, mut bits, mut sizes) = (Packing::default(), 0_u64, [0_u32; 2]);
        for (number, part) in PARTS.into_iter().enumerate() {
            if random.below(3) == 0 {
                continue;
            }
            let (size, is_full) = (4 * random.below(4), random.below(2) == 0);
            let mut place = 0;
            type Pack = unsafe extern "win64" fn(usize, &mut u32, &mut [u32; 2], &mut u64, u32, u32, u32);
            // SAFETY: the signature of what adds a part in `PackVertexData`. The first argument only says that there is
            // one.
            unsafe {
                let pack: Pack = game.function(0x1_41d2_d280);
                pack(1, &mut place, &mut sizes, &mut bits, number as u32, size, u32::from(is_full) << number);
            }
            assert_eq!(
                (packing.add(part, size, is_full), packing.bits, packing.sizes),
                (place, bits, sizes),
                "{part:?}"
            );
        }
        let layout = VertexLayout { bits: u64::from(random.number()) << 32 | bits };
        for (number, part) in PARTS.into_iter().enumerate() {
            // SAFETY: the signature, without any memory.
            let theirs = unsafe {
                game.function::<unsafe extern "win64" fn(u64, u32) -> i32>(0x1_4026_1a40)(layout.bits, number as u32)
            };
            assert_eq!(layout.has_same_bits(part), theirs != 0);
        }

        points_are_same(&game, &mut random);
    }
}

fn empty_shape() -> TriShape {
    use f4_core::maths::Sphere;
    use f4_formats::nif::{
        object::{Object, Placed},
        shape::Geometry,
    };
    let object = Object { name: Name::new(""), extra_data: Vec::new(), controller: Link(None) };
    let placed = Placed { object, flags: 0, transform: Transform::IDENTITY, collision: Link(None) };
    let (none, layout) = (Link(None), VertexLayout { bits: 0 });
    let geometry = Geometry { placed, bound: Sphere::default(), skin: none, shader: none, alpha: none, layout };
    TriShape { geometry, vertex_count: 0, vertices: Vec::new(), triangles: Vec::new() }
}

fn points_are_same(game: &Game, random: &mut Random) {
    let place = random_place(random);
    let points: Vec<Vec3> = (0..random.below(9) + 1).map(|_| random_place(random).translation).collect();
    let normals: Vec<Vec3> = points.iter().map(|point| point.normalize()).collect();
    let is_near = |ours: &[Vec3], theirs: &[Vec3], most: f32| {
        ours.len() == theirs.len() && ours.iter().zip(theirs).all(|(a, b)| a.abs_diff_eq(*b, most))
    };
    let ours = (points_at(&place, &points), normals_at(&place, &normals));
    // Sums of products in another order.
    let check = |theirs: (&[Vec3], &[Vec3])| {
        assert!(is_near(&ours.0, theirs.0, 2e-3) && is_near(&ours.1, theirs.1, 1e-5), "{ours:?} and not {theirs:?}");
    };

    let mut stored = Memory::new();
    stored.set_transform(0, &place);
    let (mut out, mut out_normals) = (vec![Vec3::ZERO; points.len()], vec![Vec3::ZERO; points.len()]);
    type Apply = unsafe extern "win64" fn(*const Memory, u32, *const Vec3, *mut Vec3, *const Vec3, *mut Vec3);
    // SAFETY: the signature of `ApplyTransformToVerticesAndNormals`, and lists of this length.
    unsafe {
        game.function::<Apply>(0x1_41c9_5150)(
            &raw const *stored,
            points.len() as u32,
            points.as_ptr(),
            out.as_mut_ptr(),
            normals.as_ptr(),
            out_normals.as_mut_ptr(),
        );
    }
    check((&out, &out_normals));

    let (mut geometry, mut data) = (Memory::new(), Memory::new());
    data.set(0x10, points.len() as u16);
    data.set(0x30, points.as_ptr());
    data.set(0x38, normals.as_ptr());
    geometry.set_transform(0x70, &place);
    geometry.set(0x130, data.address());
    // SAFETY: the signatures of `NiGeometry::CreateWorldVertices` and `CreateWorldNormals`, which read the place and the
    // lists, and give a new list of the same length.
    unsafe {
        let make = |address| game.function::<unsafe extern "win64" fn(*const Memory) -> *const Vec3>(address);
        let [world, world_normals] = [0x1_41bc_8530, 0x1_41bc_85e0]
            .map(|address| std::slice::from_raw_parts(make(address)(&raw const *geometry), points.len()));
        check((world, world_normals));
    }
}
