//! Effects.

use std::{ffi::c_void, ptr};

use f4_core::maths::Transform;
use f4_formats::{
    material::{Blend, Effect, Falloff},
    shader::Shader,
};
use f4_oracle::{
    data::check_archived,
    game::{Game, game},
    shading::{Level, Memory, SIZE, constants, keep_material, nothing},
};
use f4_render::{
    Features, View,
    effect_pass::{Look, Technique, material, pixel_geometry, vertex_geometry},
    light::Lights,
};
use glam::{Vec2, Vec3};
use proptest::prelude::*;

use crate::scene::{check_all, color, functions, original_lights, original_state, scene};

/// The table of virtual functions of `BSEffectShaderProperty`.
const EFFECT_PROPERTY: usize = 0x1430_857c8;

fn original_material(look: &Look) -> Box<Memory> {
    let mut material = Memory::new();
    material.set(0x0c, look.uv_offset);
    material.set(0x1c, look.uv_scale);
    let Falloff { start, stop, start_alpha, stop_alpha } = look.falloff;
    material.set(0x38, [start, stop, start_alpha, stop_alpha]);
    material.set(0x48, look.color.extend(look.alpha));
    material.set(0x80, look.soft_depth);
    material.set(0x84, look.color_scale);
    material.set(0xb0, look.environment_scale);
    material.set(0xb5, look.lighting_influence);
    material
}

fn original_alpha(look: &Look) -> Box<Memory> {
    let mut alpha = Memory::new();
    let blend = look.blend.map_or(0, |Blend { source, destination }| 1 | source << 1 | destination << 5);
    let tests = look.alpha_threshold.is_some();
    alpha.set(0x28, blend as u16 | u16::from(tests) << 9);
    alpha.set(0x2a, look.alpha_threshold.unwrap_or(0));
    alpha
}

/// What `BSEffectShader::SetupMaterial` and `SetupGeometry` write for corners and for pixels.
fn original(
    game: &Game,
    shader: &Shader,
    technique: Technique,
    look: &Look,
    place: &Transform,
    view: &View,
    lights: &Lights,
) -> [[Vec<f32>; 2]; 2] {
    const DEPTHS: usize = 0x1467_21cd0;
    const EYE: usize = 0x1467_21ab0;
    const LIGHT_OFFSET: usize = 0x1467_21d00;
    const IMAGE_SPACE: usize = 0x1467_220e8;
    const SET_UP_MATERIAL: usize = 0x142885b20;
    const SET_UP_GEOMETRY: usize = 0x142886600;

    let state = || original_state(view);
    let alpha = original_alpha(look);
    let [mut property, mut geometry, mut pass, mut image_space, mut accumulator] = [(); 5].map(|()| Memory::new());
    property.set(0x28, look.alpha * look.fade);
    property.set(0x30, look.features.bits());
    geometry.set(0, functions());
    geometry.set_transform(0x70, place);
    geometry.set(0x130, alpha.address());
    geometry.set(0x140, usize::from(technique.contains(Technique::SKINNED)));
    accumulator.set(0x570, view.position);
    image_space.set(0x98, lights.sun.image_strength);

    let scene_lights = original_lights(lights);
    let addresses: Vec<_> = scene_lights.iter().map(|[scene_light, _]| scene_light.address()).collect();
    pass.set(0x10, property.address());
    pass.set(0x18, geometry.address());
    pass.set(0x30, addresses.as_ptr());
    pass.set(0x48, technique.bits());
    pass.set(0x50, addresses.len() as u8);

    // The game asks the reflected texture how many sizes it has.
    let [mut environment, image] = [(); 2].map(|()| Memory::new());
    environment.set(0x38, image.address());
    let mut material = original_material(look);
    material.set(0x68, environment.address());

    // SAFETY: the types of the globals, and both functions read nothing that is not set. The test holds the game's lock.
    unsafe {
        game.global::<[f32; 2]>(DEPTHS).write(view.depths);
        game.global::<Vec3>(LIGHT_OFFSET).write(Vec3::ZERO);
        game.global::<*const Memory>(EYE).write(&raw const *accumulator);
        game.global::<*const Memory>(IMAGE_SPACE).write(&raw const *image_space);
        let bits = technique.bits();
        let of_material = constants(game, (SET_UP_MATERIAL, Level::Material), shader, bits, &material, state());
        let of_geometry = constants(game, (SET_UP_GEOMETRY, Level::Geometry), shader, bits, &pass, state());
        for address in [EYE, IMAGE_SPACE] {
            game.global::<*const Memory>(address).write(ptr::null());
        }
        [of_material, of_geometry]
    }
}

/// What the game makes of a material file for a mesh without features.
fn original_look(game: &mut Game, contents: &[u8], look: Look) -> Look {
    const EFFECT: u32 = 0;
    let start = contents.as_ptr() as u64;
    let mut stream = [start, contents.len() as u64, start, 0];
    let [mut data, mut property, material] = [(); 3].map(|()| Memory::new());
    let mut emissive = Vec3::ZERO;
    property.set(0, EFFECT_PROPERTY);
    property.set(0x58, material.address());
    property.set(0xb8, &raw mut emissive);
    // SAFETY: the signatures of the constructor, `LoadBinary`, `SetupShaderFlags`, `SetupDataEffectMaterial`, and the
    // destructor. The blocks are larger than the objects, and the stream holds the whole file.
    let make = |game: &Game| unsafe {
        let new: unsafe extern "win64" fn(*mut Memory) = game.function(0x1427bd630);
        let load: unsafe extern "win64" fn(*mut Memory, *mut [u64; 4], u32) = game.function(0x1427bf030);
        let set_flags: unsafe extern "win64" fn(*mut Memory, *mut Memory, *mut c_void, bool, bool) =
            game.function(0x1427be080);
        let set_values: unsafe extern "win64" fn(*mut Memory, *mut Memory) = game.function(0x1427be4d0);
        let drop: unsafe extern "win64" fn(*mut Memory) = game.function(0x1403901f0);
        new(&raw mut *data);
        load(&raw mut *data, &raw mut stream, EFFECT);
        set_flags(&raw mut *data, &raw mut *property, ptr::null_mut(), false, false);
        set_values(&raw mut *data, &raw mut *property);
        drop(&raw mut *data);
    };
    // SAFETY: both have the signature of `BSShaderProperty::SetMaterial`. Other tests need the game's own.
    unsafe { game.with_replaced(0x1427bc560, keep_material as *const c_void, make) };
    let lighting_influence = material.get(0xb5);
    let mut features = Features::from_bits_retain(property.get(0x30));
    // `BSEffectShaderProperty` does this later.
    if lighting_influence == 0 {
        features -= Features::EFFECT_LIGHTING;
    }
    let [start, stop, start_alpha, stop_alpha] = material.get(0x38);
    Look {
        features,
        falloff: Falloff { start, stop, start_alpha, stop_alpha },
        color: material.get(0x48),
        alpha: material.get(0x54),
        soft_depth: material.get(0x80),
        color_scale: material.get(0x84),
        environment_scale: material.get(0xb0),
        lighting_influence,
        ..look
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn material_files_give_the_same_look() {
    check_archived(".bgem", |_, contents| {
        let effect = Effect::read(&contents).map_err(|error| error.to_string())?;
        let is_binary = contents.first() != Some(&b'{');
        let ours = Look::new(Features::empty(), &effect);
        let mut expected = is_binary.then(|| original_look(&mut game(), &contents, ours.clone()));
        let influence = effect.parts.lighting_influence;
        if let Some(look) = expected.as_mut().filter(|_| influence > 1.0) {
            // The game keeps the lowest byte.
            assert_eq!(look.lighting_influence, (influence * 255.0) as i32 as u8);
            look.lighting_influence = u8::MAX;
        }
        match expected {
            Some(expected) if format!("{ours:?}") != format!("{expected:?}") => Err(format!("{ours:?}\n{expected:?}")),
            _ => Ok(()),
        }
    });
}

/// Stands for `RenderPassArray::Add`. The list has one pass from the start, which this fills.
unsafe extern "win64" fn add_pass(
    list: *const *mut Memory,
    _shader: *const c_void,
    _property: *const c_void,
    _geometry: *const c_void,
    technique: u32,
) -> *mut Memory {
    // SAFETY: the game calls this with the list in the property, which has our pass.
    unsafe {
        (**list).set(0x48, technique);
        *list
    }
}

/// The technique that `BSEffectShaderProperty::GetRenderPasses` chooses, and when it wants the effect to be drawn.
fn original_pass(game: &mut Game, look: &Look) -> (u32, u8) {
    let [mut material, mut property, mut geometry] = [(); 3].map(|()| Memory::new());
    let [mut fade_node, mut accumulator, scene_node, pass] = [(); 4].map(|()| Memory::new());
    let text = c"a.dds";
    // SAFETY: the signature of the constructor of `BSFixedString`, which is one pointer.
    let name = unsafe {
        let mut entry = 0_usize;
        game.function::<unsafe extern "win64" fn(&mut usize, *const i8)>(0x141b41d40)(&mut entry, text.as_ptr());
        entry
    };
    material.set(0x54, look.alpha);
    material.set(0x88, if look.has_texture { name } else { 0 });
    material.set(0x90, if look.has_palette { name } else { 0 });
    fade_node.set(0x1a0, look.fade);
    accumulator.set(0x558, scene_node.address());
    property.set(0, EFFECT_PROPERTY);
    property.set(0x2c, i32::MAX);
    property.set(0x30, look.features.bits());
    property.set(0x38, pass.address());
    property.set(0x48, fade_node.address());
    property.set(0x58, material.address());
    let alpha = original_alpha(look);
    geometry.set(0, functions());
    geometry.set(0x130, if look.blend.is_some() { alpha.address() } else { 0 });
    geometry.set(0x138, property.address());
    // SAFETY: the signature, and the objects have all that the function reads. The functions that are replaced
    // empty a list of passes, add one, and count who uses the lights.
    unsafe {
        game.replace(0x1427bba60, nothing as *const c_void);
        game.replace(0x1427bbb70, add_pass as *const c_void);
        game.replace(0x14287d480, nothing as *const c_void);
        let get_passes: unsafe extern "win64" fn(*mut Memory, *const Memory, u32, *const Memory) -> *const c_void =
            game.function(0x1427cae10);
        get_passes(&raw mut *property, &raw const *geometry, 0, &raw const *accumulator);
    }
    (pass.get(0x48), pass.get(0x4c))
}

/// The numbers of shaders for all techniques, those that are not here yet too.
fn original_shaders(game: &Game, technique: u32) -> [u32; 2] {
    // SAFETY: the signatures of `BSEffectShaderMacros::GetVertexShaderID` and `GetPixelShaderID`, which only calculate.
    [0x1428_df990, 0x1428_df9a0]
        .map(|address| unsafe { game.function::<unsafe extern "win64" fn(u32) -> u32>(address)(technique) })
}

prop_compose! {
    fn look()(
        features: u64,
        [has_texture, has_palette] in any::<[bool; 2]>(),
        numbers in prop::array::uniform11(0.0_f32..5.0),
        color in color(),
        [alpha, fade] in prop::array::uniform2(prop_oneof![3 => Just(1.0_f32), 1 => 0.0_f32..1.0]),
        blend in prop::option::of((0_u32..11, 0_u32..11)),
        alpha_threshold in prop::option::of(any::<u8>()),
        lighting_influence: u8,
    ) -> Look {
        let [a, b, c, d, color_scale, start, stop, start_alpha, stop_alpha, soft_depth, environment_scale] = numbers;
        Look {
            features: Features::from_bits_retain(features),
            has_texture,
            has_palette,
            uv_offset: Vec2::new(a, b),
            uv_scale: Vec2::new(c, d),
            color,
            color_scale,
            alpha,
            fade,
            blend: blend.map(|(source, destination)| Blend { source, destination }),
            alpha_threshold,
            falloff: Falloff { start, stop, start_alpha, stop_alpha },
            lighting_influence,
            soft_depth: soft_depth + 0.1,
            environment_scale,
        }
    }
}

/// A shader that uses all constants of a group, but some of them. Soft edges need one for corners and one for pixels,
/// and the game only sets the first if the second is there.
fn shader() -> impl Strategy<Value = Shader<'static>> {
    any::<u32>().prop_map(|unused| {
        const SOFT: usize = 20;
        let mut constants = [0xff; 32];
        // Matrices need more room than the others.
        let mut place = 0;
        for (number, constant) in constants.iter_mut().enumerate() {
            if unused >> number & 1 == 0 || number < 2 || number == SOFT {
                *constant = place;
                place += if number < 2 { 16 } else { 4 };
            }
        }
        Shader { number: 0, input: 0, constants, buffers: [0, (SIZE / 4) as u8, (SIZE / 4) as u8, 0], code: &[] }
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(5_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn techniques_match(look in look()) {
        const OVER_ALL: u8 = 1;
        const ON_SURFACE: u8 = 2;
        const ON_SURFACE_AND_MIXED: u8 = 3;
        let mut look = look;
        // Those that bend what is behind them are not here, and neither is what takes a pass of its own.
        look.features -= Features::REFRACTION | Features::TEMPORARY_REFRACTION;
        look.features -= Features::INTERFACE_MASK | Features::TINT | Features::GRASS_BILLBOARD;
        let ours = Technique::new(&look);
        let mut game = game();
        let (technique, order) = original_pass(&mut game, &look);
        prop_assert_eq!(ours.bits(), technique);
        prop_assert_eq!(ours.shaders(), original_shaders(&game, ours.bits()));
        let expected = match look.blend {
            Some(_) if ours.contains(Technique::DECAL) => ON_SURFACE_AND_MIXED,
            None if ours.contains(Technique::DECAL) => ON_SURFACE,
            _ if look.is_see_through() => OVER_ALL,
            _ => 0,
        };
        prop_assert_eq!(order, expected);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn constants_match(
        shader in shader(), look in look(), (place, view, lights) in scene(),
    ) {
        // The game sets more for a screen than constants.
        let technique = Technique::new(&look) - Technique::SCREEN - Technique::EYE_REFLECTION;
        let originals = original(&game(), &shader, technique, &look, &place, &view, &lights);
        let ours = [
            material([&shader; 2], technique, &look, &view),
            [
                vertex_geometry(&shader, technique, &place, &view),
                pixel_geometry(&shader, technique, &look, &place, &view, &lights),
            ],
        ];
        check_all(&shader, &ours, &originals)?;
    }
}
