//! What the game tells the shaders of marks and glows.

use std::{
    ffi::c_void,
    ptr,
    sync::{
        Mutex,
        atomic::{AtomicU32, AtomicUsize, Ordering},
    },
};

use f4_core::maths::{Frustum, Sphere, Transform};
use f4_formats::{material::Blend, shader::Shader};
use f4_oracle::{
    game::{Game, game},
    shading::{Level, Memory, SIZE, constants, is_close, nothing},
};
use f4_render::{
    Features, View,
    light::{Lamp, LampShape},
    mark_pass::{
        Look, Mark, Material, Relief, Slot,
        glow::{self, Kind},
        light_from_lamps, pixel_geometry, placement, shaders, vertex_geometry,
    },
};
use glam::{Mat3, Quat, Vec2, Vec3, Vec4};
use proptest::prelude::*;

/// What a camera sees. The numbers for glows do not depend on it.
const FRUSTUM: Frustum =
    Frustum { left: -0.5, right: 0.5, top: 0.5, bottom: -0.5, near: 1.0, far: 1000.0, orthographic: false };

/// Where a thread has what it tells the graphics card next, and where that is in the object.
const STATE: usize = 0x1b70;

fn many_cases() -> ProptestConfig {
    ProptestConfig::with_cases(2_000)
}

fn vector(range: f32) -> impl Strategy<Value = Vec3> {
    prop::array::uniform3(-range..range).prop_map(Vec3::from)
}

fn rotation() -> impl Strategy<Value = Mat3> {
    (vector(1.0), 0.125_f32..1.0)
        .prop_map(|(axis, w)| Mat3::from_quat(Quat::from_xyzw(axis.x, axis.y, axis.z, w).normalize()))
}

/// Places for things whose size is that of their mesh, as the original gets others wrong.
fn place() -> impl Strategy<Value = Transform> {
    (rotation(), vector(1e5)).prop_map(|(rotation, translation)| Transform { rotation, translation, scale: 1.0 })
}

/// A shader that wants the constants of some numbers, with room for four numbers each.
fn shader(wanted: &[usize]) -> Shader<'static> {
    let mut constants = [0xff; 32];
    let mut next = 0;
    for &constant in wanted {
        constants[constant] = next;
        // A matrix has four rows.
        next += 16;
    }
    Shader { number: 0, input: 0, constants, buffers: [0, 0, (SIZE / 4) as u8, 0], code: &[] }
}

prop_compose! {
    fn relief()(scale in 0.0_f32..4.0, steps: u8, has_shadows: bool) -> Relief {
        Relief { scale, steps, has_shadows }
    }
}

prop_compose! {
    fn look()(relief in prop::option::of(relief()), multiplies: bool) -> Look {
        Look { relief, multiplies }
    }
}

prop_compose! {
    fn any_mark()(
        place in vector(1e5),
        rotation in rotation(),
        size in prop::array::uniform3(1.0_f32..200.0),
        quarter in prop::option::of(0_u8..4),
        visibility in 0.0_f32..1.0,
    ) -> Mark<'static> {
        static MATERIAL: Material<'static> =
            Material { look: Look { relief: None, multiplies: false }, textures: &[] };
        let (size, light) = (size.into(), Vec3::ZERO);
        Mark { material: &MATERIAL, place, rotation, size, quarter, visibility, on: None, light }
    }
}

/// A texture that is loaded, with what the graphics card knows as `number`. It is its own entry in the list of files.
fn loaded_texture(number: usize) -> [Box<Memory>; 2] {
    const LOADED: u32 = 0x3000_0000;
    let [mut texture, mut on_card] = [(); 2].map(|()| Memory::new());
    on_card.set(0, number);
    // So many others use it that it is never given back.
    texture.set(8, [1_000_000, LOADED]);
    texture.set(0x38, on_card.address());
    [texture, on_card]
}

/// The game's `BSDFDecal` for a mark. Each texture has its slot as its number.
fn original_mark(mark: &Mark<'_>, look: &Look, number: u16, textures: &[(usize, usize)]) -> Box<Memory> {
    let mut decal = Memory::new();
    for &(index, address) in textures {
        decal.set(0x10 + index * 8, address);
    }
    let placed = Transform { rotation: mark.rotation, translation: mark.place, scale: 0.0 };
    decal.set_transform(0x70, &placed);
    decal.set(0xb0, mark.size);
    decal.set(0xbc, look.relief.map_or(1.0, |relief| relief.scale));
    decal.set(0xc0, mark.visibility);
    decal.set(0xc4, number);
    decal.set(0xc6, mark.quarter.unwrap_or(0xff));
    decal.set(0xc7, look.relief.map_or(72, |relief| relief.steps));
    decal.set(0xc8, [look.multiplies, true]);
    decal.set(0xcc, look.relief.is_some_and(|relief| relief.has_shadows));
    decal
}

/// Lamps for the function below, as `BSLight`.
static LAMPS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// Stands for `ShadowSceneNode::GetShadowLight`.
unsafe extern "win64" fn get_lamp(_: usize, index: u32) -> usize {
    LAMPS.lock().unwrap()[index as usize]
}

extern "win64" fn yes() -> bool {
    true
}
extern "win64" fn no() -> bool {
    false
}

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn shaders_learn_where_marks_are(
        mark in any_mark(),
        thing in prop::option::of((place(), 1_u8..=255)),
        relief in prop::option::of(relief()),
        sun in vector(1.0),
    ) {
        const SCENE: usize = 0x1467_231b0;
        const IS_ROOM: usize = 0x1467_21bc4;
        let game = game();
        let [height, _height] = loaded_texture(3);
        let textures = if relief.is_some() { &[(3, height.address())][..] } else { &[] };
        let look = Look { relief, multiplies: false };
        let mut decal = original_mark(&mark, &look, thing.map_or(0, |(_, number)| number.into()), textures);
        let [mut object, mut light, mut scene_light, mut scene] = [(); 4].map(|()| Memory::new());
        if let Some((place, _)) = &thing {
            object.set_transform(0x70, place);
            decal.set(0x60, object.address());
        }
        light.set(0x170, sun);
        scene_light.set(0xb8, light.address());
        scene.set(0x208, scene_light.address());
        let mut theirs = Box::new([0_u128; 10]);
        // SAFETY: the signature of `ComputeShaderDecalsInput::Set`, the types of the globals, and the objects have all
        // that it reads.
        unsafe {
            game.global::<usize>(SCENE).write(scene.address());
            game.global::<u8>(IS_ROOM).write(0);
            let set: unsafe extern "win64" fn(*mut [u128; 10], *const Memory, bool) = game.function(0x1428_598a0);
            set(&raw mut *theirs, &raw const *decal, true);
            game.global::<usize>(SCENE).write(0);
        }
        let theirs: Vec<u32> =
            theirs.iter().flat_map(|part| part.to_ne_bytes()).collect::<Vec<_>>().as_chunks().0.iter().map(|part| u32::from_ne_bytes(*part)).collect();
        let material = Material { look, textures: &[] };
        let ours = placement(&Mark { material: &material, light: sun, ..mark }, thing.as_ref().map(|(at, number)| (at, *number)));
        prop_assert_eq!(&ours[..], &theirs[..]);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn shadows_in_rooms_are_those_of_the_closest_lamp(
        place in vector(100.0),
        lamps in prop::collection::vec((vector(100.0), 1.0_f32..200.0, 0.5_f32..2.0, 0_u8..4), 0..8),
    ) {
        const SCENE: usize = 0x1467_231b0;
        const IS_ROOM: usize = 0x1467_21bc4;
        let mut game = game();
        let mut ours = Vec::new();
        let mut objects = Vec::new();
        for &(position, radius, scale, kind) in &lamps {
            let mut functions = Box::new([nothing as *const c_void; 64]);
            functions[3] = if kind == 1 { no as *const c_void } else { yes as *const c_void };
            let [mut scene_light, mut light] = [(); 2].map(|()| Memory::new());
            scene_light.set(0, functions.as_ptr());
            scene_light.set(0xb8, light.address());
            light.set_transform(0x70, &Transform { rotation: Mat3::IDENTITY, translation: position, scale });
            light.set(0x108, u8::from(kind == 2));
            light.set(0x138, radius);
            let shape = if kind == 1 { LampShape::Cone { angle: 1.0, power: 1.0 } } else { LampShape::Ball };
            // Those that are turned off are not among ours.
            if kind != 2 {
                ours.push(Lamp { position, radius: radius * scale, shape, ..Lamp::default() });
            }
            objects.push((functions, scene_light, light));
        }
        *LAMPS.lock().unwrap() = objects.iter().map(|(_, scene_light, _)| scene_light.address()).collect();
        let mut scene = Memory::new();
        scene.set(0x180, lamps.len() as u16);
        let mut decal = Memory::new();
        decal.set(0xa0, place);
        let mut theirs = Vec3::ZERO;
        // SAFETY: the signatures of both functions and the types of the globals. The result comes first.
        unsafe {
            game.replace(0x1428_11800, get_lamp as *const c_void);
            game.global::<usize>(SCENE).write(scene.address());
            game.global::<u8>(IS_ROOM).write(1);
            let find: unsafe extern "win64" fn(*mut Vec3, *const Memory) -> *mut Vec3 = game.function(0x1428_518b0);
            find(&raw mut theirs, &raw const *decal);
            game.global::<u8>(IS_ROOM).write(0);
            game.global::<usize>(SCENE).write(0);
        }
        let ours = light_from_lamps(&ours, place);
        prop_assert_eq!(ours, theirs);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn shaders_learn_how_marks_look(
        look in look(),
        first in 0_u32..1000,
        size in [1_u32..4000, 1_u32..4000],
        wetness in prop_oneof![Just(0.0_f32), 0.0_f32..1.0],
        seconds in 0.0_f32..1000.0,
    ) {
        const MIXED: u32 = 1;
        const MULTIPLIED: u32 = 3;
        const ONLY_COLORS: u32 = 1;
        let shader = shader(&[0, 1, 5, 6, 8]);
        let seen = original_look(&shader, &look, first, size, wetness, seconds);
        prop_assert_eq!(shaders(&look, wetness > 0.0), seen.shaders);

        let ours = vertex_geometry(&shader, first);
        let place = usize::from(shader.constants[1]);
        prop_assert_eq!(ours[place].to_bits(), seen.of_corners[place].to_bits());
        let ours = pixel_geometry(&shader, &look, size, seconds);
        // Some of these are only set if the shader that was chosen has them.
        let mut compared = vec![(0, 4), (1, 2), (5, 4)];
        compared.extend(look.relief.map(|_| (6, 2)));
        // The game sets the numbers for a deep mark in any case, but no shader would read them.
        compared.extend((wetness > 0.0).then_some((8, 4)));
        for (constant, count) in compared {
            let place = usize::from(shader.constants[constant]);
            for number in place..place + count {
                prop_assert!(is_close(ours[number], seen.of_pixels[number]), "{constant}: {} instead of {}", ours[number], seen.of_pixels[number]);
            }
        }
        let textures = [Slot::Color, Slot::Normal, Slot::SmoothSpecular].map(|slot| seen.textures[slot as usize]);
        prop_assert_eq!(textures, [100, 101, 107]);
        prop_assert_eq!(seen.textures[Slot::Height as usize], if look.relief.is_some() { 103 } else { 0 });
        prop_assert_eq!(seen.mixes, [if look.multiplies { MULTIPLIED } else { MIXED }, ONLY_COLORS]);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn glows_match(glow in any_glow(), surface in any_surface(), place in any_place(), turn in rotation(), from_thing in vector(1e3)) {
        let camera = Transform { rotation: turn, translation: place.translation + from_thing, scale: 1.0 };
        let view = View::new(&camera, &FRUSTUM);
        let mut game = game();
        let ours = glow::technique(&glow, &surface);
        prop_assert_eq!(ours, original_technique(&mut game, &glow, &surface), "{:#x}", ours);

        let shader = shader(&[0, 1, 2, 3, 4, 8, 10]);
        let (of_corners, of_pixels, textures) = original_glow(&mut game, &shader, ours, &glow, &surface, &place, &view);
        let has_bones = surface.features.contains(Features::SKINNED);
        let corners = glow::vertex_geometry(&shader, &glow, &surface, &place, &view);
        let pixels = glow::pixel_geometry(&shader, &glow, &surface);
        let mut compared = vec![(1, 12), (4, 3), (8, 4), (10, 3)];
        if !has_bones {
            compared.push((0, 16));
        }
        for (constant, count) in compared {
            let start = usize::from(shader.constants[constant]);
            // Places lose some bits if the game goes back and forth between spaces that are far from each other.
            let tolerance = if constant == 4 { 0.1 / place.scale.min(1.0) } else { 1e-3 };
            for number in start..start + count {
                let (ours, theirs) = (corners[number], of_corners[number]);
                prop_assert!((ours - theirs).abs() <= theirs.abs().max(1.0) * tolerance, "{constant}: {ours} instead of {theirs}");
            }
        }
        for constant in [0, 1, 2, 3] {
            let start = usize::from(shader.constants[constant]);
            let count = match constant {
                1 => 2,
                3 if !glow.kind.contains(Kind::PALETTE_COLOR) => 1,
                _ => 4,
            };
            for number in start..start + count {
                // Nobody sets or reads the second and the fourth one of these.
                if constant == 3 && (number - start) % 2 == 1 {
                    continue;
                }
                prop_assert!(is_close(pixels[number], of_pixels[number]), "{constant}: {} instead of {}", pixels[number], of_pixels[number]);
            }
        }
        let has_palette = glow.kind.intersects(Kind::PALETTE_COLOR | Kind::PALETTE_ALPHA);
        prop_assert_eq!(textures[glow::Slot::Fill as usize], if glow.hole_size.is_some() { 120 } else { 110 });
        prop_assert_eq!(textures[glow::Slot::Palette as usize], if has_palette { 118 } else { 0 });
    }
}

/// What `SetupDecalGeometry` leaves behind.
struct Seen {
    shaders: [u32; 2],
    of_corners: Vec<f32>,
    of_pixels: Vec<f32>,
    /// The numbers of the textures in each slot.
    textures: [usize; 16],
    /// How what is drawn is mixed with what is there, and which parts of it are written.
    mixes: [u32; 2],
}

/// For [`set_up_mark`]: the state that it changes, which mark is the first, and then what it has chosen.
static STATE_OF_MARK: AtomicUsize = AtomicUsize::new(0);
static FIRST: AtomicU32 = AtomicU32::new(0);
static CHOSEN: AtomicU32 = AtomicU32::new(0);
static KEPT: Mutex<([usize; 16], [u32; 2])> = Mutex::new(([0; 16], [0; 2]));

/// Keeps what the state says about textures and mixing.
fn keep(state: &Memory) {
    let mixes = [0xc8, 0xd0].map(|offset| state.get(STATE + offset));
    *KEPT.lock().unwrap() = (state.get(STATE + 0x3e0), mixes);
}

/// Calls `SetupDecalGeometry`, which has more arguments than the others.
unsafe extern "win64" fn set_up_mark(this: *const Memory, decal: *const Memory) {
    type SetUp = unsafe extern "win64" fn(*const Memory, *const Memory, u32, bool);
    const SET_UP: usize = 0x1428_77750;
    // SAFETY: the signature of the function, whose address is that in the loaded program. The caller has made the state.
    unsafe {
        let set_up: SetUp = std::mem::transmute(SET_UP);
        set_up(this, decal, FIRST.load(Ordering::Relaxed), false);
        CHOSEN.store((*this).get(0x118), Ordering::Relaxed);
        keep(&*(STATE_OF_MARK.load(Ordering::Relaxed) as *const Memory));
    }
}

/// Stands for `GetTextureFromHandle`. Textures are their own entries here.
unsafe extern "win64" fn get_texture(result: *mut usize, entry: *const usize) {
    // SAFETY: the game gives a place for the result, and that of the entry.
    unsafe { *result = *entry };
}

fn original_look(shader: &Shader, look: &Look, first: u32, size: [u32; 2], wetness: f32, seconds: f32) -> Seen {
    const TARGETS: usize = 0x1438_4fd30;
    const RATIOS: usize = 0x1438_50cb8;
    const SCENE: usize = 0x1467_21b70;
    const RUNS_FOR: usize = 0x1467_21bac;
    let mut game = game();
    let textures = [0, 1, 7].into_iter().chain(look.relief.map(|_| 3));
    let textures: Vec<_> = textures.map(|index| (index, loaded_texture(100 + index))).collect();
    let addresses: Vec<_> = textures.iter().map(|(index, [texture, _])| (*index, texture.address())).collect();
    let nowhere = Mark {
        material: &Material { look: *look, textures: &[] },
        place: Vec3::ZERO,
        rotation: Mat3::IDENTITY,
        size: Vec3::ONE,
        quarter: None,
        visibility: 1.0,
        on: None,
        light: Vec3::ZERO,
    };
    let decal = original_mark(&nowhere, look, 0, &addresses);
    let mut scene = Memory::new();
    scene.set(0x2f8, wetness);
    let state = Memory::new();
    STATE_OF_MARK.store(state.address(), Ordering::Relaxed);
    FIRST.store(first, Ordering::Relaxed);
    // SAFETY: the stand-ins have the signatures of the originals or use no arguments, the globals have these types, and
    // the objects have all that the function reads.
    let [of_corners, of_pixels] = unsafe {
        // `BeginTechnique`, `SetTextureDepth`.
        game.replace(0x1428_91db0, yes as *const c_void);
        game.replace(0x141d_31ff0, nothing as *const c_void);
        game.replace(0x141c_979c0, get_texture as *const c_void);
        game.global::<[u32; 2]>(TARGETS).write(size);
        game.global::<[f32; 2]>(RATIOS).write([1.0; 2]);
        game.global::<f32>(RUNS_FOR).write(seconds);
        game.global::<usize>(SCENE).write(scene.address());
        let set_up = set_up_mark as unsafe extern "win64" fn(*const Memory, *const Memory) as usize;
        let constants = constants(&game, (set_up, Level::Geometry), shader, 0, &decal, state);
        game.global::<usize>(SCENE).write(0);
        constants
    };
    let chosen = CHOSEN.load(Ordering::Relaxed);
    // SAFETY: the signatures of `GetVertexShaderID` and `GetPixelShaderID`.
    let shaders = unsafe {
        [0x1428_deb50, 0x1428_deb60]
            .map(|address| game.function::<unsafe extern "win64" fn(u32) -> u32>(address)(chosen))
    };
    let (textures, mixes) = *KEPT.lock().unwrap();
    // The places of the textures are those that the graphics card knows.
    Seen { shaders, of_corners, of_pixels, textures, mixes }
}

fn any_place() -> impl Strategy<Value = Transform> {
    (place(), 0.5_f32..3.0).prop_map(|(place, scale)| Transform { scale, ..place })
}

fn color() -> impl Strategy<Value = Vec4> {
    prop::array::uniform4(0.0_f32..1.0).prop_map(Vec4::from)
}

prop_compose! {
    fn any_glow()(
        kind: u32,
        blend in (0_u32..10, 0_u32..10),
        (fill, edge) in (color(), color()),
        (fill_scale, edge_falloff) in (0.0_f32..4.0, 0.0_f32..8.0),
        uv_offset in prop::array::uniform2(-5.0_f32..5.0),
        uv_scale in prop::array::uniform2(0.0_f32..5.0),
        hole_size: Option<u8>,
    ) -> glow::Look {
        glow::Look {
            kind: Kind::from_bits_truncate(kind),
            blend: Some(Blend { source: blend.0, destination: blend.1 }),
            fill,
            fill_scale,
            edge,
            edge_falloff,
            uv_offset: Vec2::from(uv_offset),
            uv_scale: Vec2::from(uv_scale),
            hole_size,
        }
    }
}

prop_compose! {
    fn any_surface()(flags: [bool; 3], alpha_threshold: Option<u8>, center in vector(1e4), radius in 1.0_f32..500.0) -> glow::Surface {
        let mut features = Features::empty();
        for (feature, is_on) in [Features::VERTEX_COLORS, Features::SKINNED, Features::MODEL_SPACE_NORMALS].into_iter().zip(flags) {
            features.set(feature, is_on);
        }
        glow::Surface { features, alpha_threshold, body: Sphere { center, radius } }
    }
}

/// The `BSEffectShaderData` of a glow.
fn original_data(glow: &glow::Look) -> Box<Memory> {
    let mut data = Memory::new();
    data.set(0x2c, [glow.fill, glow.edge]);
    data.set(0x4c, glow.fill_scale);
    data.set(0x58, [glow.uv_offset, glow.uv_scale]);
    data.set(0x68, glow.edge_falloff);
    let blend = glow.blend.unwrap();
    data.set(0x70, [blend.source, blend.destination]);
    data.set(0x7c, glow.hole_size.unwrap_or(0));
    let kinds = [
        Kind::PALETTE_COLOR,
        Kind::PALETTE_ALPHA,
        Kind::IGNORES_ALPHA,
        Kind::PROJECTS_TEXTURE,
        Kind::IGNORES_HOLES,
        Kind::IS_LIT,
        Kind::HAS_ALPHA,
    ];
    data.set(0x7d, kinds.map(|kind| glow.kind.contains(kind)));
    data
}

fn original_alpha(surface: &glow::Surface) -> Box<Memory> {
    let mut alpha = Memory::new();
    alpha.set(0x28, u16::from(surface.alpha_threshold.is_some()) << 9);
    alpha.set(0x2a, surface.alpha_threshold.unwrap_or(0));
    alpha
}

/// Stands for `NiObjectNET::GetExtraData`, and for what gives back passes.
unsafe extern "win64" fn none(_: *const c_void, _: *const c_void) -> usize {
    0
}

/// The shaders that `BSLightingShaderProperty::GetRenderPasses` chooses for the glow on a surface.
fn original_technique(game: &mut Game, glow: &glow::Look, surface: &glow::Surface) -> u32 {
    const LIGHTING_PROPERTY: usize = 0x1430_859f8;
    const SHAPE: usize = 0x142e_16ae8;
    const PASS_SIZE: usize = 0x58;
    const PASSES: usize = 6;
    const GLOWS: u32 = 1 << 9;
    let [mut property, mut geometry, mut material, mut fade_node, accumulator, mut passes] =
        [(); 6].map(|()| Memory::new());
    for number in 0..PASSES - 1 {
        let next = passes.address() + (number + 1) * PASS_SIZE;
        passes.set(number * PASS_SIZE + 0x38, next);
    }
    let (alpha, data) = (original_alpha(surface), original_data(glow));
    material.set(0x80, 1.0_f32);
    fade_node.set(0x1a0, [1.0_f32; 2]);
    property.set(0, LIGHTING_PROPERTY);
    property.set(0x28, 1.0_f32);
    property.set(0x2c, i32::MAX);
    property.set(0x30, surface.features.bits());
    property.set(0x38, passes.address());
    property.set(0x48, fade_node.address());
    property.set(0x50, data.address());
    property.set(0x58, material.address());
    property.set(0x64, 1.0_f32);
    geometry.set(0, SHAPE);
    geometry.set(0x130, alpha.address());
    geometry.set(0x158, 3_u8);
    // SAFETY: the signatures of the functions, and the objects have all fields that they read.
    unsafe {
        game.replace(0x141b_97a10, none as *const c_void);
        game.replace(0x1428_665f0, none as *const c_void);
        game.replace(0x1427_bbad0, none as *const c_void);
        let get: unsafe extern "win64" fn(*const Memory, *const Memory, u32, *const Memory) -> usize =
            game.function(0x1427_cd790);
        get(&raw const *property, &raw const *geometry, 0x18, &raw const *accumulator);
    }
    let techniques = (0..PASSES).map(|number| passes.get::<u32>(number * PASS_SIZE + 0x48));
    // The first pass is that of the surface, and others can be left over.
    techniques.skip(1).find(|technique| technique & GLOWS != 0 && technique & 4 != 0).unwrap_or(0)
}

unsafe extern "win64" fn set_up_glow(this: *const Memory, pass: *const Memory) {
    const SET_UP: usize = 0x1428_86600;
    // SAFETY: the signature of `BSEffectShader::SetupGeometry`, whose address is that in the loaded program.
    unsafe {
        let set_up: unsafe extern "win64" fn(*const Memory, *const Memory) = std::mem::transmute(SET_UP);
        set_up(this, pass);
        keep(&*(STATE_OF_MARK.load(Ordering::Relaxed) as *const Memory));
    }
}

fn original_glow(
    game: &mut Game,
    shader: &Shader,
    technique: u32,
    glow: &glow::Look,
    surface: &glow::Surface,
    place: &Transform,
    view: &View,
) -> (Vec<f32>, Vec<f32>, [usize; 16]) {
    const EYE: usize = 0x1467_21ab0;
    let [fill, _fill] = loaded_texture(110);
    let [palette, _palette] = loaded_texture(118);
    let [holes, _holes] = loaded_texture(120);
    let (alpha, mut data) = (original_alpha(surface), original_data(glow));
    data.set(0x10, [fill.address(), palette.address()]);
    data.set(0x20, if glow.hole_size.is_some() { holes.address() } else { 0 });
    let [mut property, mut geometry, mut pass, mut accumulator, mut fade_node, mut state] =
        [(); 6].map(|()| Memory::new());
    let functions = [nothing as *const c_void; 80];
    fade_node.set(0xb0, surface.body.center);
    fade_node.set(0xbc, surface.body.radius);
    property.set(0x28, 1.0_f32);
    property.set(0x30, surface.features.bits());
    property.set(0x48, fade_node.address());
    property.set(0x50, data.address());
    geometry.set(0, functions.as_ptr());
    geometry.set_transform(0x70, place);
    geometry.set(0x130, alpha.address());
    accumulator.set(0x570, view.position);
    pass.set(0x10, property.address());
    pass.set(0x18, geometry.address());
    pass.set(0x48, technique);
    let combined = view.combined();
    let axes = |matrix: glam::Mat4| [0, 1, 2, 3].map(|axis| matrix.col(axis));
    state.set(STATE + 0x720, axes(view.view));
    state.set(STATE + 0x7a0, axes(combined));
    state.set(STATE + 0x7e0, axes(combined));
    state.set(STATE + 0x6b0, view.position);
    STATE_OF_MARK.store(state.address(), Ordering::Relaxed);
    // SAFETY: the type of the global, and the function reads nothing that is not set.
    let [of_corners, of_pixels] = unsafe {
        game.global::<*const Memory>(EYE).write(&raw const *accumulator);
        let set_up = set_up_glow as unsafe extern "win64" fn(*const Memory, *const Memory) as usize;
        let constants = constants(game, (set_up, Level::Geometry), shader, technique, &pass, state);
        game.global::<*const Memory>(EYE).write(ptr::null());
        constants
    };
    let (textures, _) = *KEPT.lock().unwrap();
    (of_corners, of_pixels, textures)
}

/// The numbers of Direct3D become those that the game uses elsewhere.
#[test]
#[ignore = "needs the game's executable"]
fn factors_of_glows_match() {
    let game = game();
    for (source, destination) in (1..=11).flat_map(|source| (1..=11).map(move |destination| (source, destination))) {
        let [mut form, data] = [(); 2].map(|()| Memory::new());
        form.set(0x50, source);
        form.set(0x58, 4_u32);
        form.set(0xa8, destination);
        // SAFETY: the signature of `ResetEffectShaderData`, which takes no textures and no object here.
        unsafe {
            let reset: unsafe extern "win64" fn(*const Memory, *const Memory, usize, usize, usize, usize) =
                game.function(0x1403_116d0);
            reset(&raw const *form, &raw const *data, 0, 0, 0, 0);
        }
        let [source_factor, destination_factor]: [u32; 2] = data.get(0x70);
        let expected = Blend { source: source_factor, destination: destination_factor };
        assert_eq!(glow::blend(source, destination), Some(expected), "{source}, {destination}");
    }
    assert_eq!((glow::blend(0, 1), glow::blend(1, 12)), (None, None));
}
