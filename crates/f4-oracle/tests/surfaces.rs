//! What shaders of the geometry pass know about a surface, compared with the game.

use std::{ffi::c_void, ptr};

use f4_core::maths::Transform;
use f4_formats::{material::Surface, nif::material::Wetness, shader::Shader};
use f4_oracle::{
    data::check_archived,
    game::{Game, game},
};
use f4_render::{
    Features,
    geometry_pass::Technique,
    surface::{Environment, Look, Special, pixel_geometry, vertex_geometry},
};
use glam::{Mat3, Quat, Vec2, Vec3, Vec4};
use proptest::prelude::*;

/// The table of virtual functions of `BSLightingShaderProperty`.
const LIGHTING_PROPERTY: usize = 0x1430859f8;
/// What the buffers contain before. Constants that are not set stay so.
const NOTHING: f32 = -12345.0;
/// How many numbers a buffer has.
const SIZE: usize = 256;

/// Stands for `ID3D11DeviceContext::Map`. The buffer is its own memory here.
unsafe extern "win64" fn map(_: *mut c_void, buffer: usize, _: u32, _: u32, _: u32, result: *mut usize) -> i32 {
    // SAFETY: the game passes a place for the address.
    unsafe { *result = buffer };
    0
}

/// Stands for all other functions of the device.
unsafe extern "win64" fn nothing() -> usize {
    0
}

/// Stands for `BSLightingShaderMaterialBase::GetFeature`.
unsafe extern "win64" fn feature(material: *const Memory) -> u32 {
    // SAFETY: the test keeps the number where the game has nothing of interest.
    unsafe { (*material).0[MATERIAL_FEATURE / 4] }
}

const MATERIAL_FEATURE: usize = 0xf0;

/// An object of the game, whose fields are set by their offsets.
#[repr(align(16))]
struct Memory([u32; 0x1000]);

impl Memory {
    fn new() -> Box<Self> {
        Box::new(Self([0; 0x1000]))
    }

    fn address(&self) -> usize {
        ptr::from_ref(self) as usize
    }

    fn get<T: Copy>(&self, offset: usize) -> T {
        assert!(offset + size_of::<T>() <= size_of::<Self>(), "outside of the object");
        // SAFETY: just checked that it is inside. The test only reads numbers, for which all bits are valid.
        unsafe { ptr::from_ref(self).byte_add(offset).cast::<T>().read_unaligned() }
    }

    fn set<T>(&mut self, offset: usize, value: T) {
        assert!(offset + size_of::<T>() <= size_of::<Self>(), "outside of the object");
        // SAFETY: just checked that it is inside, and nothing else uses the object.
        unsafe { ptr::from_mut(self).byte_add(offset).cast::<T>().write_unaligned(value) };
    }
}

/// The game stores the axes of the turned object one after the other.
fn set_transform(object: &mut Memory, offset: usize, transform: &Transform) {
    let Transform { rotation, translation, scale } = transform;
    let axes = [rotation.x_axis, rotation.y_axis, rotation.z_axis].map(|axis| axis.extend(0.0));
    object.set(offset, axes);
    object.set(offset + 0x30, translation.extend(*scale));
}

fn material(look: &Look) -> Box<Memory> {
    let mut material = Memory::new();
    material.set(0x88, [look.smoothness, look.specular_scale]);
    let wet = &look.wetness;
    let [scale, power, min] = [wet.specular_scale, wet.specular_power, wet.specular_min];
    material.set(0x94, [scale, power, min, wet.environment_scale, wet.fresnel_power, wet.metalness]);
    material.set(0xac, [look.subsurface_rolloff, 0.0, look.back_light_power, look.palette_scale]);
    match look.special {
        Special::Nothing => {}
        Special::Environment(environment) => {
            material.set(0xd0, environment.scale);
            material.set(0xd4, [environment.screen_space, environment.wet_screen_space]);
            material.set(MATERIAL_FEATURE, 1);
        }
        Special::Skin(tint) => {
            material.set(0xc0, tint);
            material.set(MATERIAL_FEATURE, 5);
        }
    }
    material
}

/// What `BSDFPrePassShader::SetupGeometry` writes for corners and for pixels.
fn original(
    game: &Game,
    shader: &Shader,
    technique: Technique,
    look: &Look,
    world_is_wet: bool,
    places: &[Transform; 2],
) -> [Vec<f32>; 2] {
    const SHAPE: usize = 0x142e16ae8;
    const VERTEX_SHADER: usize = 0x1467_32e10;
    const PIXEL_SHADER: usize = 0x1467_32e28;
    const SCENE: usize = 0x1467_21b70;
    const CONTEXT: usize = 0xb18;
    const STATE: usize = 0xb20;

    let mut functions = [nothing as *const c_void; 128];
    functions[14] = map as *const c_void;
    let device = [functions.as_ptr()];
    let functions_of_material = [nothing as *const c_void; 5].into_iter().chain([feature as *const c_void]);
    let functions_of_material: Vec<_> = functions_of_material.collect();

    let buffers = [(); 2].map(|()| vec![NOTHING; SIZE]);
    let [mut vertex_shader, mut pixel_shader] = [(); 2].map(|()| Memory::new());
    vertex_shader.set(0x18 + 2 * 0x18, SIZE as u32 / 4);
    vertex_shader.set(0x68, shader.constants);
    pixel_shader.set(0x10 + 2 * 0x18, SIZE as u32 / 4);
    pixel_shader.set(0x58, shader.constants);

    let mut material = material(look);
    material.set(0, functions_of_material.as_ptr());
    let emissive = look.emissive;
    let mut property = Memory::new();
    property.set(0, LIGHTING_PROPERTY);
    property.set(0x28, look.fade);
    property.set(0x30, look.features.bits());
    property.set(0x58, material.address());
    property.set(0xb8, &raw const emissive);
    property.set(0xc8, 1.0_f32);

    let mut alpha = Memory::new();
    alpha.set(0x28, u16::from(look.blends));
    alpha.set(0x2a, look.alpha_threshold);
    let mut geometry = Memory::new();
    geometry.set(0, SHAPE);
    set_transform(&mut geometry, 0x70, &places[0]);
    set_transform(&mut geometry, 0xc0, &places[1]);
    geometry.set(0x130, alpha.address());
    geometry.set(0x138, property.address());
    geometry.set(0x158, 3_u8);

    let mut pass = Memory::new();
    pass.set(0x10, property.address());
    pass.set(0x18, geometry.address());
    pass.set(0x48, technique.bits());
    let mut pass_shader = Memory::new();
    pass_shader.set(0x118, technique.bits());
    let [mut state, mut scene] = [(); 2].map(|()| Memory::new());
    scene.set(0x2f8, f32::from(world_is_wet));
    // The game has a buffer of each size for each stage.
    state.set(0x11e0 + SIZE / 4 * 8, buffers[0].as_ptr());
    state.set(0x17a0 + SIZE / 4 * 8, buffers[1].as_ptr());

    // SAFETY: the signature of the function, and the objects have all that it reads. The test holds the game's lock.
    unsafe {
        let set_up: unsafe extern "win64" fn(*const Memory, *const Memory) = game.function(0x142863c20);
        game.thread_local::<*const *const *const c_void>(CONTEXT).write(device.as_ptr());
        game.thread_local::<*const Memory>(STATE).write(&raw const *state);
        game.global::<*const Memory>(VERTEX_SHADER).write(&raw const *vertex_shader);
        game.global::<*const Memory>(PIXEL_SHADER).write(&raw const *pixel_shader);
        game.global::<*const Memory>(SCENE).write(&raw const *scene);
        set_up(&raw const *pass_shader, &raw const *pass);
        for address in [VERTEX_SHADER, PIXEL_SHADER, SCENE] {
            game.global::<*const Memory>(address).write(ptr::null());
        }
        game.thread_local::<*const c_void>(CONTEXT).write(ptr::null());
        game.thread_local::<*const c_void>(STATE).write(ptr::null());
    }
    buffers
}

/// Stands for `BSShaderProperty::SetMaterial`, which keeps equal materials once. The property has a place for it here.
unsafe extern "win64" fn keep_material(property: *const Memory, material: *const u8, _: bool) {
    const SIZE_OF_LARGEST: usize = 0xf0;
    // SAFETY: the test gives the property a place that is large enough, and materials of the game have this size.
    unsafe { (*property).get::<*mut u8>(0x58).copy_from(material, SIZE_OF_LARGEST) };
}

/// What the game makes of a material file for a mesh without features.
fn original_look(game: &mut Game, contents: &[u8], look: Look) -> Look {
    const LIGHTING: u32 = 8;
    let start = contents.as_ptr() as u64;
    let mut stream = [start, contents.len() as u64, start, 0];
    let [mut data, mut property, material] = [(); 3].map(|()| Memory::new());
    let mut emissive = Vec3::ZERO;
    property.set(0, LIGHTING_PROPERTY);
    property.set(0x58, material.address());
    property.set(0xb8, &raw mut emissive);
    // SAFETY: the signatures of the constructor, `LoadBinary`, `SetupShaderFlags`, `SetupDataLightingShader`, and the
    // destructor. The blocks are larger than the objects, and the stream holds the whole file.
    unsafe {
        game.replace(0x1427bc560, keep_material as *const c_void);
        let new: unsafe extern "win64" fn(*mut Memory) = game.function(0x1427bd630);
        let load: unsafe extern "win64" fn(*mut Memory, *mut [u64; 4], u32) = game.function(0x1427bf030);
        let set_flags: unsafe extern "win64" fn(*mut Memory, *mut Memory, *mut c_void, bool, bool) =
            game.function(0x1427be080);
        let set_values: unsafe extern "win64" fn(*mut Memory, *mut Memory) = game.function(0x1427be6f0);
        let drop: unsafe extern "win64" fn(*mut Memory) = game.function(0x1403901f0);
        new(&raw mut *data);
        load(&raw mut *data, &raw mut stream, LIGHTING);
        set_flags(&raw mut *data, &raw mut *property, ptr::null_mut(), false, false);
        set_values(&raw mut *data, &raw mut *property);
        drop(&raw mut *data);
    }
    let special = match look.special {
        Special::Nothing => Special::Nothing,
        Special::Environment(_) => {
            let [screen_space, wet_screen_space] = material.get::<[u8; 2]>(0xd4).map(|flag| flag != 0);
            Special::Environment(Environment { scale: material.get(0xd0), screen_space, wet_screen_space })
        }
        Special::Skin(_) => Special::Skin(material.get(0xc0)),
    };
    let [scale, power, min, environment_scale, fresnel_power, metalness] = material.get(0x94);
    Look {
        features: Features::from_bits_retain(property.get(0x30)),
        uv_offset: material.get(0x0c),
        uv_scale: material.get(0x1c),
        emissive: emissive * property.get::<f32>(0xc8),
        smoothness: material.get(0x88),
        specular_scale: material.get(0x8c),
        back_light_power: material.get(0xb4),
        subsurface_rolloff: material.get(0xac),
        wetness: Wetness {
            specular_scale: scale,
            specular_power: power,
            specular_min: min,
            environment_scale,
            fresnel_power,
            metalness,
        },
        special,
        palette_scale: material.get(0xb8),
        ..look
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn material_files_give_the_same_look() {
    check_archived(".bgsm", |_, contents| {
        let surface = Surface::read(&contents).map_err(|error| error.to_string())?;
        let is_binary = contents.first() != Some(&b'{');
        let ours = Look::new(Features::empty(), &surface);
        let expected = is_binary.then(|| original_look(&mut game(), &contents, ours.clone()));
        match expected {
            Some(expected) if format!("{ours:?}") != format!("{expected:?}") => Err(format!("{ours:?}\n{expected:?}")),
            _ => Ok(()),
        }
    });
}

fn number() -> impl Strategy<Value = f32> {
    prop_oneof![Just(0.0_f32), Just(1.0_f32), 0.0_f32..10.0]
}

prop_compose! {
    fn place()(axis in prop::array::uniform3(-1.0_f32..1.0), w in 0.1_f32..1.0, offset in prop::array::uniform3(-1e5_f32..1e5), scale in 0.1_f32..5.0)
        -> Transform {
        let rotation = Mat3::from_quat(Quat::from_vec4(Vec3::from(axis).extend(w)).normalize());
        Transform { rotation, translation: offset.into(), scale }
    }
}

prop_compose! {
    fn look()(
        features: u64,
        numbers in prop::array::uniform20(number()),
        fade in 0.0_f32..1.0,
        blends: bool,
        alpha_threshold in prop_oneof![Just(4_u8), any::<u8>()],
        kind in 0..3,
        [screen_space, wet_screen_space] in any::<[bool; 2]>(),
    ) -> Look {
        let [smoothness, specular_scale, back_light_power, subsurface_rolloff, palette_scale, scale, ..] = numbers;
        let [.., a, b, c, d, e, f, g, h, i, j, k, l, m] = numbers;
        let mut features = Features::from_bits_retain(features);
        let special = match kind {
            0 => Special::Nothing,
            1 => Special::Environment(Environment { scale, screen_space, wet_screen_space }),
            _ => Special::Skin(Vec4::new(j, k, l, m)),
        };
        features.set(Features::ENVIRONMENT, matches!(special, Special::Environment(_)));
        Look {
            features,
            uv_offset: Vec2::ZERO,
            uv_scale: Vec2::ONE,
            fade,
            blends,
            alpha_threshold,
            emissive: Vec3::new(a, b, c),
            smoothness,
            specular_scale,
            back_light_power,
            subsurface_rolloff,
            wetness: Wetness {
                specular_scale: d,
                specular_power: e,
                specular_min: f,
                environment_scale: g,
                fresnel_power: h,
                metalness: i,
            },
            special,
            palette_scale,
        }
    }
}

/// A shader that uses all constants, but some of them.
fn shader() -> impl Strategy<Value = Shader<'static>> {
    any::<u32>().prop_map(|unused| {
        let mut constants = [0xff; 32];
        // Matrices need more room than the others.
        let mut place = 0;
        for (number, constant) in constants.iter_mut().enumerate() {
            if unused >> number & 1 == 0 || number == 1 || number == 2 {
                *constant = place;
                place += if number == 1 || number == 2 { 16 } else { 4 };
            }
        }
        Shader { number: 0, input: 0, constants, buffers: [0, 0, (SIZE / 4) as u8, 0], code: &[] }
    })
}

/// Parts of a technique that need nothing but the look.
fn technique() -> impl Strategy<Value = Technique> {
    const PARTS: Technique = Technique::VERTEX_COLORS
        .union(Technique::NORMALS)
        .union(Technique::TANGENTS)
        .union(Technique::ALPHA_TEST)
        .union(Technique::MASK)
        .union(Technique::MODEL_SPACE_NORMALS)
        .union(Technique::BLEND)
        .union(Technique::HAIR)
        .union(Technique::SKIN_TINT)
        .union(Technique::PALETTE);
    any::<u32>().prop_map(|bits| Technique::from_bits_retain(bits) & PARTS | Technique::TEXTURE)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(5_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn constants_match(
        shader in shader(), technique in technique(), look in look(), places in prop::array::uniform2(place()), world_is_wet in any::<bool>(),
    ) {
        let [vertex, pixel] = original(&game(), &shader, technique, &look, world_is_wet, &places);
        let ours = [vertex_geometry(&shader, &places[0], &places[1]), pixel_geometry(&shader, technique, &look, world_is_wet)];
        for (ours, original) in ours.iter().zip([vertex, pixel]) {
            for (place, (&ours, original)) in ours.iter().zip(original).enumerate() {
                let constant = shader.constants.iter().rposition(|&start| start != 0xff && usize::from(start) <= place);
                // We set what is not used to 0.
                let original = if original == NOTHING { 0.0 } else { original };
                let is_close = (ours - original).abs() <= original.abs().max(1.0) * 1e-4;
                prop_assert!(is_close, "{constant:?} at {place}: {ours} and {original}");
            }
        }
    }
}
