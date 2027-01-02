//! Decals that are cut out of real bodies, creatures and clothes, in random poses.

use std::{
    env,
    ffi::c_void,
    ops::Range,
    ptr,
    sync::{Mutex, Once},
};

use f4_core::{maths::Transform, random::Random};
use f4_formats::nif::{
    Block, Nif,
    shape::{SegmentedTriShape, VertexPart},
};
use f4_forms::{FormId, Link};
use f4_oracle::{
    data::{archives, path_of},
    game::{Game, game},
    scenes::SceneObject,
    shading::Memory,
};
use f4_scene::decals::{
    Decal, Quarter, facing,
    skin::{Cut, Pose, SkinLimits, SkinMark, SkinMarks, shown_triangles},
};
use glam::{Mat3, Quat, Vec2, Vec3, Vec4};
use half::f16;

use crate::{marks::with_textures, replace_all};

/// What the game would give to the graphics card.
#[derive(Default)]
struct Given {
    vertices: Vec<u8>,
    triangles: Vec<[u16; 3]>,
}

static GIVEN: Mutex<Option<Given>> = Mutex::new(None);
/// What the game would get from the graphics card: a `TriShapeDataAccess` of seven addresses.
static MESH: Mutex<[usize; 7]> = Mutex::new([0; 7]);

/// Stands for `GetTriShapeDataAccess`.
unsafe extern "win64" fn mesh_data(_: usize, _: bool) -> *mut [usize; 7] {
    &raw mut *MESH.lock().unwrap()
}
unsafe extern "win64" fn nothing() -> usize {
    0
}
/// Stands for `NiAlignedMalloc`, for places of bones. They are not freed.
unsafe extern "win64" fn allocate(size: usize, _: usize) -> *mut u128 {
    Box::leak(vec![0u128; size.div_ceil(16).max(1)].into_boxed_slice()).as_mut_ptr()
}
/// Stands for `BSShaderProperty::SetMaterial`, which would look for an equal one that is known.
unsafe extern "win64" fn copy_material(property: *mut usize, material: *const [usize; 0x18], _: bool) {
    const MATERIAL: usize = 0x58 / 8;
    // SAFETY: the game only has materials of effects here, which are not larger, or none.
    unsafe {
        if !material.is_null() {
            *property.add(MATERIAL) = ptr::from_ref(Box::leak(Box::new(*material))) as usize;
        }
    }
}
/// Stands for `CreateVertexBuffer`.
unsafe extern "win64" fn take_vertices(_: usize, size: *const u32, data: *const u8, _: u32, _: u64) -> usize {
    // SAFETY: the game gives the place of the size, and as many bytes.
    let vertices = unsafe { std::slice::from_raw_parts(data, *size as usize) }.to_vec();
    *GIVEN.lock().unwrap() = Some(Given { vertices, triangles: Vec::new() });
    Box::leak(Memory::new()).address()
}
/// Stands for `CreateTriShape`.
unsafe extern "win64" fn take_triangles(_: usize, _: usize, _: u64, indices: *const u16, count: u32) -> usize {
    // SAFETY: the game gives this many numbers.
    let indices = unsafe { std::slice::from_raw_parts(indices, count as usize) };
    GIVEN.lock().unwrap().as_mut().unwrap().triangles = indices.as_chunks().0.to_vec();
    Box::leak(Memory::new()).address()
}

fn is_needed(class: &str) -> bool {
    ["NiNode", "BSTriShape", "BSSubIndexTriShape", "BSSkin::Instance", "BSSkin::BoneData"].contains(&class)
}

/// Lets the game know the classes of bodies. `mesh` is any that it can load without.
fn register_bodies(game: &Game, mesh: &[u8]) {
    static READY: Once = Once::new();
    READY.call_once(|| {
        // This prepares the list of classes.
        game.load_scene(mesh.to_vec(), |class| class == "NiNode");
        // SAFETY: the signatures of `BSSkin::RegisterLoaders` and `NiStream::RegisterLoader`, and the address of what
        // makes an object of the class.
        unsafe {
            game.function::<unsafe extern "win64" fn()>(0x1_41bb_3e50)();
            let register: unsafe extern "win64" fn(*const i8, usize) = game.function(0x1_41bb_a390);
            register(c"BSSubIndexTriShape".as_ptr(), 0x1_41cd_4e50);
        }
    });
}

/// Where the game has an object of a scene, which is in the list of its parent.
pub fn address_of(object: SceneObject) -> Option<usize> {
    const SIZE: usize = 0x160 / 8;
    // SAFETY: all objects of a scene have the address of their parent, and that has a list of its children.
    unsafe {
        let parent: usize = object.get(0x28);
        let (children, count) = ((parent + 0x128) as *const *const usize, (parent + 0x132) as *const u16);
        let children = (0..usize::from(*count)).map(|index| *(*children).add(index));
        let start: [usize; SIZE] = object.get(0);
        children.filter(|&child| child != 0).find(|&child| *(child as *const [usize; SIZE]) == start)
    }
}

/// The groups of a shape that the game shows, after some were hidden.
fn hide_some(game: &Game, shape: usize, ours: &SegmentedTriShape, random: &mut Random) -> Vec<Range<u32>> {
    const WHOLE: u32 = 0xff;
    let segments = &ours.segments;
    let tops: Vec<usize> = if segments.tops.is_empty() {
        (0..segments.segments.len()).collect()
    } else {
        segments.tops.iter().map(|&top| top as usize).collect()
    };
    // SAFETY: the signatures of `GetSegmentData`, which is virtual, and of `EnableSegment` and `GetSegmentEnabled`.
    unsafe {
        let functions = *(shape as *const *const usize);
        let data = game.function::<unsafe extern "win64" fn(usize) -> usize>(*functions.add(0x1d8 / 8))(shape);
        let enable: unsafe extern "win64" fn(usize, u32, u32, bool) = game.function(0x1_41b9_d370);
        let is_enabled = |segment: usize, part: u32| {
            game.function::<unsafe extern "win64" fn(usize, u32, u32) -> bool>(0x1_41b9_d650)(
                data,
                segment as u32,
                part,
            )
        };
        let mut shown = Vec::new();
        for (number, &top) in tops.iter().enumerate() {
            let parts = segments.segments[top].parts;
            let group = |index: usize| (segments.segments[index].start, segments.segments[index].triangles);
            for part in (0..parts).chain([WHOLE]) {
                enable(data, number as u32, part, random.below(6) != 0);
            }
            if !is_enabled(number, WHOLE) {
                continue;
            }
            if parts == 0 {
                shown.push(group(top));
            }
            shown
                .extend((0..parts).filter(|&part| is_enabled(number, part)).map(|part| group(top + 1 + part as usize)));
        }
        shown_triangles(&ours.shape, shown)
    }
}

/// The mesh as the game's own function bends it.
fn bend(game: &Game, shape: usize, count: usize) -> [Vec<Vec3>; 2] {
    let mut corners = vec![Vec4::ZERO; count];
    let mut normals = corners.clone();
    let mesh = &raw mut *MESH.lock().unwrap();
    // SAFETY: the signature of `ApplySkinningToGeometry`, and where a shape has its place. The places are relative to
    // that.
    let origin = unsafe {
        type Bend = unsafe extern "win64" fn(usize, *mut Vec4, *mut Vec4, *mut [usize; 7]);
        game.function::<Bend>(0x1_41d2_a9d0)(shape, corners.as_mut_ptr(), normals.as_mut_ptr(), mesh);
        *((shape + 0xa0) as *const Vec3)
    };
    [
        corners.iter().map(|corner| corner.truncate() + origin).collect(),
        normals.iter().map(|normal| normal.truncate()).collect(),
    ]
}

/// A decal somewhere on a mesh, mostly onto its front.
fn any_decal(pose: Pose<'_>, shown: &[Range<u32>], random: &mut Random) -> Option<Decal> {
    let range = shown.get(random.below(shown.len() as u32) as usize)?;
    let triangle = pose.triangles[(range.start + random.below(range.len() as u32)) as usize];
    let [a, b, c] = triangle.map(|corner| pose.corners[usize::from(corner)]);
    let mut vector = |most: f32| Vec3::from_array([(); 3].map(|()| random.between(-most, most)));
    let normal = (b - a).cross(c - a).normalize_or(Vec3::Z);
    let into = (-normal + vector(0.6)).normalize();
    let place = (a + b + c) / 3.0 + vector(1.0);
    let turn = Mat3::from_rotation_z(random.angle());
    Some(Decal {
        place,
        rotation: facing(into) * turn,
        size: Vec3::new(random.between(2.0, 60.0), random.between(2.0, 60.0), 32.0),
        quarter: [None, Some(Quarter::ALL[random.below(4) as usize])][random.below(2) as usize],
    })
}

/// Lets the game cut a decal out of a shape.
///
/// It lays the picture on with the rotation the wrong way around, and turns it once more by a random angle. So it gets
/// the other way around what ours gets, and no angle.
fn their_cut(game: &Game, shape: usize, decal: &Decal, textures: usize) -> Option<Given> {
    let mut data = Memory::new();
    // SAFETY: the signature of the constructor.
    unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x1_4018_5a20)(data.address()) };
    let rotation = Transform { rotation: decal.rotation.transpose(), translation: decal.place, scale: 0.0 };
    data.set_transform(0, &rotation);
    data.set(0x40, decal.rotation.z_axis);
    data.set(0x8c, decal.size);
    data.set(0x78, textures);
    data.set(0xcc, decal.quarter.map_or(0xff, |quarter| quarter as u8));
    let effect: &mut Memory = Box::leak(Memory::new());
    *GIVEN.lock().unwrap() = None;
    // SAFETY: the signatures of the constructor of `BSTempEffectGeometryDecal` and of `DecalProjection`.
    unsafe {
        let create: unsafe extern "win64" fn(*const Memory, usize, f32, usize) = game.function(0x1_4073_0720);
        create(effect, data.address(), 30.0, shape);
        effect.set(0xc4, 0.0f32);
        game.function::<unsafe extern "win64" fn(*const Memory)>(0x1_4073_0de0)(effect);
    }
    GIVEN.lock().unwrap().take()
}

/// Numbers of the triangles that the game has taken. Each has the same corners as one of the mesh, in the same order.
fn sources(given: &Given, shape: &SegmentedTriShape, shown: &[Range<u32>]) -> Vec<u32> {
    let layout = shape.shape.geometry.layout;
    let size = layout.size();
    let texture = layout.offset(VertexPart::Texture).unwrap();
    // All but the place in the texture is as it was.
    let same = |ours: u16, theirs: u16| {
        let ours = &shape.shape.vertices[usize::from(ours) * size..][..size];
        let theirs = &given.vertices[usize::from(theirs) * size..][..size];
        ours[..texture] == theirs[..texture] && ours[texture + 4..] == theirs[texture + 4..]
    };
    let mut numbers = shown.iter().cloned().flatten();
    let find = |triangle: &[u16; 3]| {
        let is_same = |number: &u32| {
            let ours = shape.shape.triangles[*number as usize];
            ours.iter().zip(triangle).all(|(&ours, &theirs)| same(ours, theirs))
        };
        numbers.find(is_same).expect("a triangle of the mesh")
    };
    given.triangles.iter().map(find).collect()
}

#[derive(Default, Debug)]
struct Count {
    shapes: usize,
    without_normals: usize,
    decals: usize,
    triangles: usize,
    others: usize,
}

fn compare_mesh(game: &Game, mesh: &Nif, contents: Vec<u8>, textures: usize, random: &mut Random, count: &mut Count) {
    register_bodies(game, &contents);
    let root = game.load_scene(contents, is_needed);
    let objects = root.all();
    for object in objects.iter().filter(|object| object.is("NiNode")) {
        // Somebody in a strange pose.
        let name = object.name();
        let node = mesh.blocks.iter().filter_map(Block::node).find(|node| node.placed.object.name[..] == *name);
        if let Some(node) = node {
            let place = node.placed.transform;
            let bend =
                Mat3::from_rotation_x(random.between(-0.5, 0.5)) * Mat3::from_rotation_z(random.between(-0.5, 0.5));
            let moved = Vec3::new(random.between(-3.0, 3.0), 0.0, random.between(-3.0, 3.0));
            object.place(&Transform {
                rotation: place.rotation * bend,
                translation: place.translation + moved,
                ..place
            });
        }
    }
    root.update(None);
    for object in objects.iter().filter(|object| object.is("BSSubIndexTriShape")) {
        let same_name = mesh.blocks.iter().filter_map(|block| match block {
            Block::BSSubIndexTriShape(shape) if shape.shape.geometry.placed.object.name[..] == *object.name() => {
                Some(shape)
            }
            _ => None,
        });
        let &[ours] = &same_name.collect::<Vec<_>>()[..] else { continue };
        let has_bones = mesh.get(ours.shape.geometry.skin).is_some();
        let (true, Some(shape)) = (has_bones && !ours.shape.triangles.is_empty(), address_of(*object)) else {
            continue;
        };
        *MESH.lock().unwrap() =
            [0, 0, 0, 0, 0, ours.shape.vertices.as_ptr() as usize, ours.shape.triangles.as_ptr() as usize];
        let shown = hide_some(game, shape, ours, random);
        let [corners, normals] = bend(game, shape, ours.shape.vertex_count.into());
        let has_normals = ours.shape.geometry.layout.offset(VertexPart::Normal).is_some();
        count.without_normals += usize::from(!has_normals);
        let normals = if has_normals { &normals[..] } else { &[] };
        let pose = Pose { corners: &corners, normals, triangles: &ours.shape.triangles };
        count.shapes += 1;
        for _ in 0..4 {
            let Some(decal) = any_decal(pose, &shown, random) else { break };
            let theirs = their_cut(game, shape, &decal, textures);
            let cut = Cut::new(&decal, pose, &shown).unwrap_or_default();
            let theirs = theirs.unwrap_or_default();
            count.decals += 1;
            same_cut(&cut, &theirs, ours, &shown, count, |number| is_on_edge(number, &decal, pose));
        }
    }
}

/// Whether a triangle is so close to one of the limits of a decal that the last bits of a number decide.
fn is_on_edge(number: u32, decal: &Decal, pose: Pose<'_>) -> bool {
    // One that is a bit larger, smaller, moved or turned does not agree about it.
    let has = |decal: &Decal| Cut::new(decal, pose, std::slice::from_ref(&(number..number + 1))).is_some();
    let steps = [-1.0, 1.0].into_iter().flat_map(|sign| [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| axis * sign * 1e-3));
    let mut others = steps.flat_map(|step| {
        [
            Decal { place: decal.place + step, ..*decal },
            Decal { size: decal.size * (1.0 + step.element_sum()), ..*decal },
            Decal { rotation: Mat3::from_quat(Quat::from_scaled_axis(step)) * decal.rotation, ..*decal },
        ]
    });
    let [a, b, c] = pose.triangles[number as usize].map(|corner| pose.corners[usize::from(corner)]);
    // A sliver whose corners are all but on a line turns around if one of them moves by the last bit of a coordinate.
    let error = 2.0 * f32::EPSILON * (a.abs().max_element() + 1.0) * ((b - a).length() + (c - a).length());
    let turns_around = (b - a).cross(c - a).dot(decal.rotation.z_axis).abs() <= error;
    turns_around || others.any(|other| has(&other) != has(decal))
}

fn same_cut(
    ours: &Cut,
    theirs: &Given,
    shape: &SegmentedTriShape,
    shown: &[Range<u32>],
    count: &mut Count,
    is_on_edge: impl Fn(u32) -> bool,
) {
    let sources = sources(theirs, shape, shown);
    count.triangles += sources.len();
    let missing = sources.iter().filter(|number| !ours.sources.contains(number));
    let others: Vec<u32> =
        missing.chain(ours.sources.iter().filter(|number| !sources.contains(number))).copied().collect();
    if !others.is_empty() {
        assert!(others.iter().all(|&number| is_on_edge(number)), "{others:?} of {}", sources.len());
        count.others += others.len();
        return;
    }
    assert_eq!(ours.triangles, theirs.triangles);
    let layout = shape.shape.geometry.layout;
    let texture = layout.offset(VertexPart::Texture).unwrap();
    for ((_, place), theirs) in ours.corners.iter().zip(theirs.vertices.chunks_exact(layout.size())) {
        let number = |at: usize| f16::from_le_bytes([theirs[at], theirs[at + 1]]).to_f32();
        let theirs = Vec2::new(number(texture), number(texture + 2));
        // The game keeps 11 bits of them.
        let tolerance = 2e-3 * theirs.abs().max_element().max(1.0);
        assert!(place.distance(theirs) < tolerance, "{place} instead of {theirs}");
    }
}

#[test]
#[ignore = "needs the game's executable and meshes"]
fn decals_on_bodies_are_cut_as_in_the_game() {
    /// One of this many meshes, unless `F4_ALL_DECALS` is set.
    const SAMPLE: usize = 40;
    let mut game = game();
    let functions: [(usize, *const c_void); 9] = [
        (0x1_41d2_c2a0, mesh_data as _),
        (0x1_41d0_dec0, nothing as _),
        (0x1_41d0_d530, take_vertices as _),
        (0x1_41d0_be10, take_triangles as _),
        (0x1_41d0_d8a0, nothing as _),
        (0x1_41b3_d720, allocate as _),
        (0x1_41b3_d950, nothing as _),
        (0x1_427b_c560, copy_material as _),
        // `LoadSSFMetadata`: the files that say which bone a segment belongs to.
        (0x1_41d2_a2f0, nothing as _),
    ];
    // SAFETY: the signatures are the same, or arguments and results are not used.
    unsafe { replace_all(&mut game, &functions) };
    let textures = with_textures(&mut game);
    let sample = if env::var_os("F4_ALL_DECALS").is_some() { 1 } else { SAMPLE };
    let mut random = Random::new(29);
    let mut count = Count::default();
    let mut seen = 0;
    for (path, archive) in archives() {
        if path.file_name().is_none_or(|name| name != "Fallout4 - Meshes.ba2") {
            continue;
        }
        for entry in archive.entries() {
            let name = path_of(entry).to_ascii_lowercase();
            let is_body = ["\\actors\\", "\\armor\\", "\\clothes\\"].iter().any(|folder| name.contains(folder));
            if !is_body || !name.ends_with(".nif") || name.contains("facegendata") {
                continue;
            }
            seen += 1;
            if seen % sample != 0 {
                continue;
            }
            let contents = archive.read(entry).unwrap();
            // `meshes.rs` says which ones cannot be read, and why.
            let Ok(mesh) = Nif::read(&contents) else { continue };
            let has_bodies = mesh.blocks.iter().any(|block| matches!(block, Block::BSSubIndexTriShape(_)));
            if has_bodies && mesh.roots.first().is_some_and(|&root| matches!(mesh.get(root), Some(Block::NiNode(_)))) {
                compare_mesh(&game, &mesh, contents, textures, &mut random, &mut count);
            }
        }
    }
    println!("{count:?} of {seen} meshes");
    assert!(count.shapes > 30 && count.triangles > 10_000);
    // Those at the very edge of a decal can differ by the last bit of a number.
    assert!(count.others * 10_000 < count.triangles);
}

/// Stands for the virtual function `GetRTTI` of decals on skin.
unsafe extern "win64" fn class_of_skin_decals(_: usize) -> usize {
    0x1_45a0_5ea8
}

#[test]
#[ignore = "needs the game's executable"]
fn old_decals_on_skin_give_way_as_in_the_game() {
    const MANAGER: usize = 0x1_458d_4660;
    const FRAME: usize = 0x1_4672_1bb0;
    /// Where the manager has its nodes.
    const NODES: usize = 0x2198;
    let mut game = game();
    // `DetachFromWorld`, for which there would have to be a scene.
    // SAFETY: the argument is not used.
    unsafe { replace_all(&mut game, &[(0x1_4073_2200, nothing as *const c_void)]) };
    let limits: SkinLimits = game.settings(0);
    let mut functions = [nothing as *const () as usize; 0x40];
    functions[2] = class_of_skin_decals as *const () as usize;
    let mut manager = Memory::new();
    let mut nodes: Vec<_> = (0..5).map(|_| Memory::new()).collect();
    nodes.iter_mut().for_each(|node| node.set(0x170, 1u8));
    let list: Vec<usize> = nodes.iter().map(|node| node.address()).collect();
    manager.set(NODES, list.as_ptr());
    manager.set(NODES + 0x10, list.len() as u32);
    // SAFETY: where the game has its manager.
    let old = unsafe { game.global::<usize>(MANAGER).replace(manager.address()) };
    // A decal knows a parent, and that the node.
    let mut parents: Vec<_> = nodes.iter().map(|_| Memory::new()).collect();
    for (parent, node) in parents.iter_mut().zip(&list) {
        parent.set(0x28, *node);
    }
    let mut random = Random::new(59);
    let mut ours = SkinMarks::default();
    let mut theirs: Vec<Box<Memory>> = Vec::new();
    let [mut most, mut faded] = [0; 2];
    for frame in 0..4000u32 {
        // Not more than one in a frame: the game has no order for those of one frame on different nodes.
        if random.below(3) != 0 {
            let node = random.below(5) as usize;
            let mut effect = Memory::new();
            effect.set(0, functions.as_ptr());
            effect.set(8, 10u32);
            effect.set(0x10, limits.lifetime);
            effect.set(0x60, parents[node].address());
            // SAFETY: the signature of `BGSDecalNode::AddDecal`, and the number of the frame.
            unsafe {
                game.global::<u32>(FRAME).write(frame);
                game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_4018_abb0)(list[node], effect.address());
            }
            ours.add(SkinMark { on: effect.address(), impact: Link::new(FormId(1)), cut: Cut::default() }, &limits);
            theirs.push(effect);
        }
        let seconds = random.between(0.0, if frame < 2000 { 0.12 } else { 0.6 });
        ours.update(seconds, &limits);
        theirs.retain(|effect| {
            // SAFETY: the signature of `Update`.
            unsafe {
                game.function::<unsafe extern "win64" fn(usize, f32) -> bool>(0x1_4073_1e90)(effect.address(), seconds)
            }
        });
        let ours_now: Vec<_> = ours.iter().map(|(mark, visibility)| (mark.on, visibility < 1.0)).collect();
        // One that begins to fade is still seen as a whole.
        let theirs_now: Vec<_> = theirs
            .iter()
            .map(|effect| (effect.address(), effect.get::<u8>(0xca) != 0 && effect.get::<f32>(0x20) > 0.0))
            .collect();
        assert_eq!(ours_now, theirs_now, "frame {frame}");
        assert_eq!(manager.get::<u32>(0x10) as usize, theirs.len());
        most = most.max(theirs.len());
        faded += ours_now.iter().filter(|(_, fades)| *fades).count();
    }
    // SAFETY: as above.
    unsafe { game.global::<usize>(MANAGER).write(old) };
    println!("{most} at once, {faded} times one that fades");
    assert!(most > limits.most as usize && faded > 1000);
}
