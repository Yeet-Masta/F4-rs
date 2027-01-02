//! What shaders of the geometry pass know about a surface, compared with the game.

use std::{ffi::c_void, ptr};

use f4_core::maths::Transform;
use f4_formats::{
    material::{Blend, Surface},
    nif::material::Wetness,
    shader::Shader,
};
use f4_oracle::{
    data::check_archived,
    game::{Game, game},
    shading::{Level, Memory, SIZE, constants, is_close, keep_material, nothing},
};
use f4_render::{
    Features,
    distant::Shine,
    geometry_pass::Technique,
    surface::{Environment, Look, Special, pixel_geometry, vertex_geometry},
};
use glam::{Mat3, Quat, Vec2, Vec3, Vec4};
use proptest::prelude::*;

/// The table of virtual functions of `BSLightingShaderProperty`.
const LIGHTING_PROPERTY: usize = 0x1430859f8;
/// Stands for `BSLightingShaderMaterialBase::GetFeature`.
unsafe extern "win64" fn feature(material: *const Memory) -> u32 {
    // SAFETY: the test keeps the number where the game has nothing of interest.
    unsafe { (*material).0[MATERIAL_FEATURE / 4] }
}

const MATERIAL_FEATURE: usize = 0xf0;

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
        Special::Land(grounds) => {
            let numbers = |wet: Wetness| {
                [
                    wet.specular_scale,
                    wet.specular_power,
                    wet.specular_min,
                    wet.environment_scale,
                    wet.fresnel_power,
                    wet.metalness,
                ]
            };
            // The game has each number for all sorts of ground, and then the next one.
            for (ground, wet) in grounds.into_iter().enumerate() {
                for (place, number) in numbers(wet).into_iter().enumerate() {
                    material.set(0xc4 + place * 12 + ground * 4, number);
                }
            }
            material.set(0x10c, 3);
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
    const SCENE: usize = 0x1467_21b70;

    let functions_of_material = [nothing as *const c_void; 5].into_iter().chain([feature as *const c_void]);
    let functions_of_material: Vec<_> = functions_of_material.collect();

    let mut material = material(look);
    material.set(0, functions_of_material.as_ptr());
    let emissive = look.emissive;
    let mut property = Memory::new();
    property.set(0, LIGHTING_PROPERTY);
    property.set(0x28, look.alpha);
    property.set(0x30, look.features.bits());
    property.set(0x58, material.address());
    property.set(0xb8, &raw const emissive);
    property.set(0xc8, 1.0_f32);

    let mut alpha = Memory::new();
    alpha.set(0x28, u16::from(look.blend.is_some()));
    alpha.set(0x2a, look.alpha_threshold);
    let mut geometry = Memory::new();
    geometry.set(0, SHAPE);
    geometry.set_transform(0x70, &places[0]);
    geometry.set_transform(0xc0, &places[1]);
    geometry.set(0x130, alpha.address());
    geometry.set(0x138, property.address());
    geometry.set(0x158, 3_u8);

    let mut pass = Memory::new();
    pass.set(0x10, property.address());
    pass.set(0x18, geometry.address());
    pass.set(0x48, technique.bits());
    let mut scene = Memory::new();
    scene.set(0x2f8, f32::from(world_is_wet));
    // SAFETY: the type of the global. The test holds the game's lock.
    unsafe { game.global::<*const Memory>(SCENE).write(&raw const *scene) };
    // SAFETY: `BSDFPrePassShader::SetupGeometry`, and the objects have all that it reads.
    let constants =
        unsafe { constants(game, (0x142863c20, Level::Geometry), shader, technique.bits(), &pass, Memory::new()) };
    // SAFETY: as above.
    unsafe { game.global::<*const Memory>(SCENE).write(ptr::null()) };
    constants
}

/// A look when it is wet, from the numbers in their order.
fn wetness(
    [specular_scale, specular_power, specular_min, environment_scale, fresnel_power, metalness]: [f32; 6],
) -> Wetness {
    Wetness { specular_scale, specular_power, specular_min, environment_scale, fresnel_power, metalness }
}

/// What the game makes of land with these sorts of ground.
fn original_land(game: &mut Game, grounds: &[[f32; 6]; 4]) -> Look {
    const FLAGS: [(u32, bool); 4] = [(14, true), (9, false), (46, false), (0, true)];
    let [mut property, material] = [(); 2].map(|()| Memory::new());
    let functions = [nothing as *const c_void; 0x40];
    let mut textures = Memory::new();
    textures.set(0, functions.as_ptr());
    let own_light = Vec3::ZERO;
    // SAFETY: the signatures of `InitINISettings`, the two constructors, `SetFlag` and `SetLandscapeTextureSet`. The
    // blocks are larger than the objects.
    unsafe {
        game.replace(0x1427bc560, nothing as *const c_void);
        game.function::<unsafe extern "win64" fn()>(0x14282a430)();
        game.function::<unsafe extern "win64" fn(*const Memory)>(0x142829c20)(&raw const *material);
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1427cc880)(&raw mut *property);
        let set_flag: unsafe extern "win64" fn(*mut Memory, u32, bool) = game.function(0x1427bc3e0);
        for (flag, is_on) in FLAGS {
            set_flag(&raw mut *property, flag, is_on);
        }
        property.set(0x58, material.address());
        let set_textures: unsafe extern "win64" fn(*mut Memory, u32, *mut Memory, *const Memory) =
            game.function(0x1427ccf60);
        for (place, &ground) in grounds.iter().enumerate() {
            let mut data = Memory::new();
            data.set(0x3c, ground);
            set_textures(&raw mut *property, place as u32, &raw mut *textures, &raw const *data);
        }
    }
    let of_ground =
        |ground: usize| wetness([0, 1, 2, 3, 4, 5].map(|number| material.get(0xc4 + number * 12 + ground * 4)));
    Look {
        features: Features::from_bits_retain(property.get(0x30)),
        uv_offset: material.get(0x0c),
        uv_scale: material.get(0x1c),
        alpha: property.get::<f32>(0x28) * material.get::<f32>(0x80),
        blend: None,
        alpha_threshold: 0,
        emissive: own_light,
        smoothness: material.get(0x88),
        specular_scale: material.get(0x8c),
        back_light_power: material.get(0xb4),
        subsurface_rolloff: material.get(0xac),
        wetness: wetness(material.get(0x94)),
        special: Special::Land([0, 1, 2].map(of_ground)),
        palette_scale: material.get(0xb8),
    }
}

/// What the game makes of a material file for a mesh without features.
fn original_look(game: &mut Game, contents: &[u8], look: Look, has_alpha: bool) -> Look {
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
        Special::Land(_) => unreachable!("no material file is for land"),
    };
    Look {
        features: Features::from_bits_retain(property.get(0x30)),
        uv_offset: material.get(0x0c),
        uv_scale: material.get(0x1c),
        alpha: material.get::<f32>(0x80).min(if has_alpha { f32::MAX } else { 1.0 }),
        emissive: emissive * property.get::<f32>(0xc8),
        smoothness: material.get(0x88),
        specular_scale: material.get(0x8c),
        back_light_power: material.get(0xb4),
        subsurface_rolloff: material.get(0xac),
        wetness: wetness(material.get(0x94)),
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
        let has_alpha = surface.common.blend.is_some() || surface.common.alpha_test;
        let is_binary = contents.first() != Some(&b'{');
        let ours = Look::new(Features::empty(), &surface);
        let expected = is_binary.then(|| original_look(&mut game(), &contents, ours.clone(), has_alpha));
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
    fn place()(axis in prop::array::uniform3(-1.0_f32..1.0), w in 0.125_f32..1.0, offset in prop::array::uniform3(-1e5_f32..1e5), scale in 0.125_f32..5.0)
        -> Transform {
        let rotation = Mat3::from_quat(Quat::from_vec4(Vec3::from(axis).extend(w)).normalize());
        Transform { rotation, translation: offset.into(), scale }
    }
}

prop_compose! {
    fn look()(
        features: u64,
        numbers in prop::array::uniform20(number()).boxed(),
        alpha in 0.0_f32..4.0,
        blends: bool,
        alpha_threshold in prop_oneof![Just(4_u8), any::<u8>()],
        grounds in prop::array::uniform3(prop::array::uniform6(number())).boxed(),
        kind in 0..4,
        [screen_space, wet_screen_space] in any::<[bool; 2]>(),
    ) -> Look {
        let [smoothness, specular_scale, back_light_power, subsurface_rolloff, palette_scale, scale, ..] = numbers;
        let [.., a, b, c, d, e, f, g, h, i, j, k, l, m] = numbers;
        let mut features = Features::from_bits_retain(features);
        let special = match kind {
            0 => Special::Nothing,
            1 => Special::Environment(Environment { scale, screen_space, wet_screen_space }),
            2 => Special::Skin(Vec4::new(j, k, l, m)),
            _ => Special::Land(grounds.map(wetness)),
        };
        features.set(Features::ENVIRONMENT, matches!(special, Special::Environment(_)));
        Look {
            features,
            uv_offset: Vec2::ZERO,
            uv_scale: Vec2::ONE,
            alpha,
            blend: blends.then_some(Blend { source: 6, destination: 7 }),
            alpha_threshold,
            emissive: Vec3::new(a, b, c),
            smoothness,
            specular_scale,
            back_light_power,
            subsurface_rolloff,
            wetness: wetness([d, e, f, g, h, i]),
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
        .union(Technique::DISTANT_LAND)
        .union(Technique::PALETTE);
    any::<u32>().prop_map(|bits| Technique::from_bits_retain(bits) & PARTS | Technique::TEXTURE)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(5_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn land_looks_the_same(grounds in prop::array::uniform4(prop::array::uniform6(prop_oneof![Just(-1.0_f32), number()]))) {
        let ours = Look::land(grounds.map(wetness));
        let original = original_land(&mut game(), &grounds);
        prop_assert_eq!(format!("{ours:?}"), format!("{original:?}"));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn constants_match(
        shader in shader(), mut technique in technique(), mut look in look(), places in prop::array::uniform2(place()), world_is_wet in any::<bool>(),
    ) {
        let is_land = matches!(look.special, Special::Land(_));
        technique.set(Technique::LANDSCAPE, is_land);
        // Land never fades.
        technique.set(Technique::MASK, technique.contains(Technique::MASK) && !is_land);
        // All distant land shines the same, which its files do not say.
        if technique.contains(Technique::DISTANT_LAND) {
            let Shine { smoothness, specular_scale } = Shine::default();
            look = Look { smoothness, specular_scale, ..look };
        }
        // The game sets the numbers of the other sorts of ground only for shaders that have those of the lowest, as all
        // of its own do: see the test `drawing`.
        const LOWEST_GROUND: usize = 8;
        prop_assume!(!is_land || shader.constants[LOWEST_GROUND] != 0xff);
        let [vertex, pixel] = original(&game(), &shader, technique, &look, world_is_wet, &places);
        let ours = [vertex_geometry(&shader, &places[0], &places[1]), pixel_geometry(&shader, technique, &look, world_is_wet)];
        for (ours, original) in ours.iter().zip([vertex, pixel]) {
            for (place, (&ours, original)) in ours.iter().zip(original).enumerate() {
                let constant = shader.constants.iter().rposition(|&start| start != 0xff && usize::from(start) <= place);
                prop_assert!(is_close(ours, original), "{constant:?} at {place}: {ours} and {original}");
            }
        }
    }
}
