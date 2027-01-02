//! What shaders get for a piece of debris, compared with the game.

use std::{
    ffi::{CStr, c_void},
    ptr,
};

use f4_core::maths::Transform;
use f4_formats::{
    archive::Archive,
    material::Surface,
    nif::{Nif, shape::TriShape},
    shader::read_shaders,
};
use f4_gameplay::debris::Model;
use f4_oracle::{
    data,
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_render::{
    Features,
    debris::{NUMBERS, Paint, numbers, parts},
    geometry_pass::Technique,
    surface::Look,
};
use glam::{Mat3, Quat, Vec2, Vec3};
use proptest::prelude::*;

/// Where a `NVFlex::DebrisInstanceNode` has its mesh and its numbers.
const MESH: usize = 0x148;
const DATA: usize = 0x150;
/// Where a `BSLightingShaderProperty` has its material.
const MATERIAL: usize = 0x58;

/// Lets the game write down what shaders get for a mesh, a `BSGeometry`.
///
/// # Safety
///
/// There must be one with a `BSLightingShaderProperty` at this address.
unsafe fn theirs(game: &Game, mesh: usize) -> [f32; NUMBERS] {
    let mut node = Memory::new();
    node.set(MESH, mesh);
    // `CacheProperties`, `CachePreviousWorldTransform` and `CacheWorldTransform`.
    for address in [0x1_4283_4b30, 0x1_4283_4ed0, 0x1_4283_4fa0] {
        // SAFETY: the signature of all three. They read the mesh, and write only into the node.
        unsafe { game.function::<unsafe extern "win64" fn(*mut Memory)>(address)(&raw mut *node) };
    }
    node.get(DATA)
}

/// What the game writes down for a mesh with this look that has been at a place since the last picture.
fn original(game: &Game, look: &Look, has_holes: Option<bool>, place: &Transform) -> [f32; NUMBERS] {
    const SHARE: f32 = 0.25;
    let [mut mesh, mut property, mut material, mut alpha] = [(); 4].map(|()| Memory::new());
    material.set(0xc, look.uv_offset);
    material.set(0x1c, look.uv_scale);
    material.set(0x88, [look.smoothness, look.specular_scale]);
    material.set(0xac, look.subsurface_rolloff);
    material.set(0xb4, look.back_light_power);
    let color = look.emissive / SHARE;
    property.set(0x30, look.features.bits());
    property.set(0x58, material.address());
    property.set(0xb8, &raw const color);
    property.set(0xc8, SHARE);
    alpha.set(0x28, if has_holes == Some(true) { 1_u16 << 9 } else { 0 });
    alpha.set(0x2a, look.alpha_threshold);
    mesh.set_transform(0x70, place);
    mesh.set_transform(0xc0, place);
    mesh.set(0x130, if has_holes.is_some() { alpha.address() } else { 0 });
    mesh.set(0x138, property.address());
    // SAFETY: it has all that these functions read.
    unsafe { theirs(game, mesh.address()) }
}

fn vector(range: f32) -> impl Strategy<Value = Vec3> {
    prop::array::uniform3(-range..range).prop_map(Vec3::from)
}

prop_compose! {
    fn place()(axis in vector(1.0), w in 0.125_f32..1.0, translation in vector(1e5), scale in 0.125_f32..8.0) -> Transform {
        let rotation = Mat3::from_quat(Quat::from_xyzw(axis.x, axis.y, axis.z, w).normalize());
        Transform { rotation, translation, scale }
    }
}

prop_compose! {
    fn look()(
        uv in prop::array::uniform4(-4.0_f32..4.0),
        shine in prop::array::uniform4(0.0_f32..4.0),
        emissive in prop::array::uniform3(0.0_f32..2.0),
        alpha_threshold: u8,
        reflects: bool,
    ) -> Look {
        let features = if reflects { Features::SPECULAR } else { Features::empty() };
        let [smoothness, specular_scale, back_light_power, subsurface_rolloff] = shine;
        Look {
            features,
            uv_offset: Vec2::new(uv[0], uv[1]),
            uv_scale: Vec2::new(uv[2], uv[3]),
            emissive: emissive.into(),
            alpha_threshold,
            smoothness,
            specular_scale,
            back_light_power,
            subsurface_rolloff,
            ..Look::new(features, &Surface::read(b"{}").unwrap())
        }
    }
}

/// The game's logarithms and powers, and how it adds up what alpha is tested against, can differ in the last bits.
fn assert_same(ours: [f32; NUMBERS], theirs: [f32; NUMBERS], what: &str) {
    for (number, (ours, theirs)) in ours.into_iter().zip(theirs).enumerate() {
        let is_exact = number < 32;
        let is_same = if is_exact { ours == theirs } else { (ours - theirs).abs() <= theirs.abs().max(1.0) * 1e-6 };
        assert!(is_same, "{what}: number {number} is {ours} here and {theirs} in the game");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn shaders_learn_the_same_of_a_piece(
        look in look(),
        has_holes in prop::option::of(any::<bool>()),
        place in place(),
    ) {
        let technique = if has_holes == Some(true) { Technique::ALPHA_TEST } else { Technique::empty() };
        let ours = numbers(&look, technique, &place);
        assert_same(ours, original(&game(), &look, has_holes, &place), "a piece");
    }
}

/// Stands for `BSShaderProperty::SetMaterial`, which would look for an equal one that is known. Each gets a copy here.
unsafe extern "win64" fn copy_material(property: *mut Memory, material: *const u8, _: bool) {
    /// The size of the largest one.
    const SIZE_OF_MATERIAL: usize = 0xf0;
    let mut copy = ptr::null_mut();
    if !material.is_null() {
        copy = Box::into_raw(Memory::new()).cast::<u8>();
        // SAFETY: the game makes materials in memory of which there is more, and there is room for the copy.
        unsafe { copy.copy_from(material, SIZE_OF_MATERIAL) };
    }
    // SAFETY: every property of this kind has its material there.
    unsafe { property.byte_add(MATERIAL).cast::<*mut u8>().write_unaligned(copy) };
}

/// Lets the game know the classes of looks, each with what makes an object of it.
fn know_looks(game: &mut Game, mesh: &[u8]) {
    const LOADERS: [(&CStr, usize); 2] =
        [(c"BSLightingShaderProperty", 0x1_427c_c300), (c"BSShaderTextureSet", 0x1_427b_d1d0)];
    // SAFETY: `BSShaderTextureSet::GetTexture`, which would load one, returns nothing and can leave out the texture.
    unsafe { game.replace(0x1_427b_d2f0, nothing as *const c_void) };
    // This prepares the list of classes.
    game.load_scene(mesh.to_vec(), |class| class == "NiNode");
    for (class, create) in LOADERS {
        // SAFETY: the signature of `NiStream::RegisterLoader`, and the functions make objects of these classes.
        unsafe { game.function::<unsafe extern "win64" fn(*const i8, usize)>(0x1_41bb_a390)(class.as_ptr(), create) };
    }
}

/// The addresses of the shapes in a mesh that the game loads.
fn shapes_of(game: &Game, file: Vec<u8>) -> Vec<usize> {
    let root = game.load_scene(file, |class| !class.starts_with("bhk") && class != "BSXFlags");
    root.all().into_iter().filter(|object| object.is("BSTriShape")).map(|object| object.address()).collect()
}

/// A mesh with looks, as the game reads it.
struct Original {
    /// What shaders get for each of its shapes.
    numbers: Vec<[f32; NUMBERS]>,
    features: Vec<u64>,
    /// How each looks when it is wet.
    wet: Vec<[f32; 6]>,
}

impl Original {
    fn read(game: &mut Game, file: Vec<u8>) -> Self {
        const SET_MATERIAL: usize = 0x1_427b_c560;
        const PROPERTY: usize = 0x138;
        const FEATURES: usize = 0x30;
        const WET: usize = 0x94;
        // SAFETY: the signature of what is replaced. Other tests need it.
        let shapes =
            unsafe { game.with_replaced(SET_MATERIAL, copy_material as *const c_void, |game| shapes_of(game, file)) };
        let mut all = Self { numbers: Vec::new(), features: Vec::new(), wet: Vec::new() };
        for shape in shapes {
            // SAFETY: the game has just loaded the shape with a `BSLightingShaderProperty`, which has its material.
            unsafe {
                let property = *((shape + PROPERTY) as *const usize);
                let material = *((property + MATERIAL) as *const usize);
                all.numbers.push(theirs(game, shape));
                all.features.push(*((property + FEATURES) as *const u64));
                all.wet.push(*((material + WET) as *const [f32; 6]));
            }
        }
        all
    }
}

#[test]
#[ignore = "needs the game and its meshes"]
fn models_look_as_the_game_reads_them() {
    /// The numbers for a place, which the mesh does not say. They are compared elsewhere.
    const OF_PLACE: usize = 24;
    let archive = Archive::open(data::folder().join("Fallout4 - Nvflex.ba2")).unwrap();
    let mut game = game();
    let mut models = 0;
    for entry in archive.entries() {
        let path = data::path_of(entry).to_ascii_lowercase();
        if !path.starts_with(r"meshes\debris\") {
            continue;
        }
        let file = archive.read(entry).unwrap();
        if models == 0 {
            know_looks(&mut game, &file);
        }
        let model = Nif::read(&file).unwrap();
        let ours = parts(&model);
        let original = Original::read(&mut game, file);
        assert_eq!(ours.len(), original.numbers.len(), "{path}");
        for (number, part) in ours.iter().enumerate() {
            assert_eq!(part.material(), "", "{path}");
            let Paint { look, technique, .. } = part.paint(None);
            // Whether corners have colors is known from the mesh itself.
            let features = Features::from_bits_retain(original.features[number]);
            assert_eq!(look.features - Features::VERTEX_COLORS, features - Features::VERTEX_COLORS, "{path}");
            let wet = look.wetness;
            let of_wet = [wet.specular_scale, wet.specular_power, wet.specular_min];
            let others = [wet.environment_scale, wet.fresnel_power, wet.metalness];
            assert_eq!([of_wet, others].as_flattened(), original.wet[number], "{path}");
            let mut ours = numbers(&look, technique, &Transform::IDENTITY);
            let theirs = original.numbers[number];
            ours[..OF_PLACE].copy_from_slice(&theirs[..OF_PLACE]);
            assert_same(ours, theirs, &path);
        }
        models += 1;
    }
    assert!(models >= 19);
}

#[test]
#[ignore = "needs the game's meshes"]
fn what_one_sees_is_where_the_solver_has_it() {
    for (path, file) in super::models() {
        let places = parts(&file).into_iter().flat_map(|part| {
            let corners = corners(part.shape);
            corners.into_iter().map(move |corner| part.place.point(corner))
        });
        assert_eq!(places.collect::<Vec<_>>(), Model::of(&file).points, "{path}");
    }
}

/// The places of the corners of a shape, which all models of debris have in 16 bits at the beginning of each corner.
fn corners(shape: &TriShape) -> Vec<Vec3> {
    let layout = shape.geometry.layout;
    assert!(!layout.has_full_precision());
    let number = |bytes: &[u8]| half::f16::from_le_bytes([bytes[0], bytes[1]]).to_f32();
    let corner = |corner: &[u8]| Vec3::new(number(corner), number(&corner[2..]), number(&corner[4..]));
    shape.vertices.chunks_exact(layout.size()).map(corner).collect()
}

/// Gives the passes that a test has made, for a `std::function` of the game.
unsafe extern "win64" fn made_passes(function: *const [usize; 2]) -> usize {
    // SAFETY: the test has put the address of the list beside that of the functions.
    unsafe { (*function)[1] }
}

/// Which techniques the game takes instead, to draw many pieces with a shader of each kind at once.
fn for_many(game: &Game, passes: &[(u32, u32)]) -> Vec<u32> {
    const SHADER: usize = 0x8;
    const NEXT: usize = 0x38;
    const TECHNIQUE: usize = 0x48;
    const KIND: usize = 0x18;
    const SEEN: usize = 0x180;

    let shaders: Vec<_> = passes
        .iter()
        .map(|&(kind, _)| {
            let mut shader = Memory::new();
            shader.set(KIND, kind);
            shader
        })
        .collect();
    let mut next = 0;
    let mut made = Vec::new();
    for (&(_, technique), shader) in passes.iter().zip(&shaders).rev() {
        let mut pass = Memory::new();
        pass.set(SHADER, shader.address());
        pass.set(NEXT, next);
        pass.set(TECHNIQUE, technique);
        next = pass.address();
        made.push(pass);
    }
    let mut seen = Memory::new();
    // So many others use it that it is never given back. And there is a piece in it.
    seen.set(0x8, 1_000_000_u32);
    seen.set(0x20, 1_u32);
    let mut group = Memory::new();
    group.set(SEEN, seen.address());
    let list = [next];
    let mut functions = [nothing as *const c_void; 8];
    functions[2] = made_passes as *const c_void;
    let callable = [functions.as_ptr().expose_provenance(), list.as_ptr().expose_provenance()];
    let function = [0, 0, 0, callable.as_ptr().expose_provenance()];
    // SAFETY: the signature of `DebrisInstanceGroup::GetRenderPasses`, and the objects have all that it reads.
    let given = unsafe {
        let get: unsafe extern "win64" fn(*const Memory, *const [usize; 4]) -> *const usize =
            game.function(0x1_4283_5800);
        get(&raw const *group, &raw const function)
    };
    assert!(ptr::addr_eq(given, list.as_ptr()));
    made.iter().rev().map(|pass| pass.get(TECHNIQUE)).collect()
}

#[test]
#[ignore = "needs the game and its files"]
fn debris_has_shaders_for_its_colors_and_none_for_shadows() {
    /// Numbers of shaders.
    const SHADOWS: u32 = 1;
    const COLORS: u32 = 4;
    /// The groups in the package.
    const OF_SHADOWS: usize = 6;
    const OF_COLORS: usize = 8;
    /// Flat, for halves of what is around a lamp, and for the sun.
    const PROJECTIONS: [u32; 3] = [0, 0x1_0000, 0x8000];

    let package = super::pictures::shaders();
    let groups = read_shaders(&package).unwrap();
    let has = |group: usize, number: u32| groups[group].vertex.iter().any(|shader| shader.number == number);
    let game = game();
    for (path, model) in super::models() {
        for part in parts(&model) {
            let Paint { look, technique, .. } = part.paint(None);
            // Textures, normals and tangents, and colors if there are any.
            let shadow = 0x401a | technique.bits() & 1;
            let passes = [(COLORS, technique.bits())]
                .into_iter()
                .chain(PROJECTIONS.map(|projection| (SHADOWS, shadow | projection)))
                .collect::<Vec<_>>();
            let [color, shadows @ ..] = &for_many(&game, &passes)[..] else { panic!("no passes") };
            assert!(look.features.contains(Features::CAST_SHADOWS), "{path}");
            assert_eq!(*color, (technique | Technique::INSTANCED).bits(), "{path}");
            assert!(has(OF_COLORS, *color), "{path}: {technique:?}");
            for (number, (_, alone)) in shadows.iter().zip(&passes[1..]) {
                // SAFETY: the signature of `BSUtilityShaderMacros::GetVertexShaderID`.
                let wanted = unsafe { game.function::<unsafe extern "win64" fn(u32) -> u32>(0x1_4291_b990)(*number) };
                assert!(wanted != *alone && has(OF_SHADOWS, *alone), "{path}: {alone:#x}");
                assert!(!has(OF_SHADOWS, wanted), "{path}: there is a shader for shadows of debris, {wanted:#x}");
            }
        }
    }
}
