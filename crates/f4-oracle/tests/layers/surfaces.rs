//! Surfaces that one can see through.

use std::{ffi::c_void, ptr};

use f4_core::maths::Transform;
use f4_formats::{
    material::{Blend, Surface},
    shader::Shader,
};
use f4_oracle::{
    game::{Game, game},
    shading::{Level, Memory, SIZE, constants, nothing},
};
use f4_render::{
    Features, View,
    forward_pass::{Technique, pixel_geometry, pixel_material, vertex_geometry},
    light::Lights,
    surface::{Environment, Look, Special, vertex_material},
};
use glam::Vec2;
use proptest::prelude::*;

use crate::scene::{check_all, color, functions, original_lights, original_state, scene};

/// The table of virtual functions of `BSLightingShaderProperty`.
const LIGHTING_PROPERTY: usize = 0x1430_859f8;
/// The game's accumulator, from which it takes the place of the camera.
const ACCUMULATOR: usize = 0x1467_21ab0;
/// The weather and so on.
const SCENE: usize = 0x1467_21b70;

/// What `BSLightingShaderProperty::GetRenderPasses_Forward` chooses.
fn original_technique(game: &Game, features: Features, blend: Option<Blend>) -> u32 {
    let [mut property, mut geometry, mut alpha, mut material] = [(); 4].map(|()| Memory::new());
    let [mut fade_node, mut accumulator, scene_node, mut passes] = [(); 4].map(|()| Memory::new());
    accumulator.set(0x558, scene_node.address());
    // The game uses passes again that are there from the last frame.
    passes.set(0x38, passes.address() + 0x58);
    material.set(0x80, 1.0_f32);
    fade_node.set(0x1a0, [1.0_f32, 1.0]);
    alpha.set(0x28, blend.map_or(0, |Blend { source, destination }| 1 | source << 1 | destination << 5) as u16);
    property.set(0, LIGHTING_PROPERTY);
    property.set(0x28, 1.0_f32);
    property.set(0x2c, i32::MAX);
    property.set(0x30, features.bits());
    property.set(0x48, fade_node.address());
    property.set(0x58, material.address());
    property.set(0x64, 1.0_f32);
    property.set(0xb0, passes.address());
    geometry.set(0, functions());
    geometry.set(0x130, alpha.address());
    geometry.set(0x138, property.address());
    // SAFETY: the signatures, and the objects have all fields that the function reads.
    unsafe {
        let get_passes: unsafe extern "win64" fn(*const Memory, *const Memory, u32, *const Memory) =
            game.function(0x1427ce4e0);
        get_passes(&raw const *property, &raw const *geometry, 0, &raw const *accumulator);
    }
    passes.get(0x48)
}

/// Stands for the function that turns a material into one with an environment, if it is one.
unsafe extern "win64" fn itself(material: *const Memory) -> *const Memory {
    material
}

/// What `BSLightingShader::SetupMaterial` and `SetupGeometry` write for corners and for pixels.
fn original(
    game: &Game,
    shader: &Shader,
    technique: Technique,
    look: &Look,
    (place, view, lights): (&Transform, &View, &Lights),
) -> [[Vec<f32>; 2]; 2] {
    const LIGHT_OFFSET: usize = 0x1467_21d00;
    const IMAGE_SPACE: usize = 0x1467_220e8;
    const SET_UP_MATERIAL: usize = 0x14289d410;
    const SET_UP_GEOMETRY: usize = 0x14289dd10;

    let [mut property, mut geometry, mut pass, mut image_space, mut accumulator] = [(); 5].map(|()| Memory::new());
    let [mut alpha, mut material, weather] = [(); 3].map(|()| Memory::new());
    alpha.set(0x28, 1_u16);
    alpha.set(0x2a, look.alpha_threshold);
    material.set(0x0c, look.uv_offset);
    material.set(0x1c, look.uv_scale);
    material.set(0x88, [look.smoothness, look.specular_scale]);
    material.set(0xac, [look.subsurface_rolloff, 0.0, look.back_light_power, look.palette_scale]);
    let functions_of_material = [itself as *const c_void; 16];
    material.set(0, functions_of_material.as_ptr());
    match look.special {
        // Clear surfaces are never land.
        Special::Nothing | Special::Land(_) => {}
        Special::Environment(environment) => material.set(0xd0, environment.scale),
        Special::Skin(tint) => material.set(0xc0, tint),
    }
    let emissive = look.emissive;
    property.set(0, LIGHTING_PROPERTY);
    property.set(0x28, look.alpha);
    property.set(0x30, look.features.bits());
    property.set(0x58, material.address());
    property.set(0xb8, &raw const emissive);
    property.set(0xc8, 1.0_f32);
    geometry.set(0, functions());
    geometry.set_transform(0x70, place);
    geometry.set(0x130, alpha.address());
    geometry.set(0x138, property.address());
    accumulator.set(0x570, view.position);
    image_space.set(0x98, lights.sun.image_strength);
    let scene_lights = original_lights(lights);
    let addresses: Vec<_> = scene_lights.iter().map(|[scene_light, _]| scene_light.address()).collect();
    pass.set(0x10, property.address());
    pass.set(0x18, geometry.address());
    pass.set(0x30, addresses.as_ptr());
    pass.set(0x48, technique.number());
    pass.set(0x50, addresses.len() as u8);

    // SAFETY: the types of the globals, and both functions read nothing that is not set. The test holds the game's lock.
    unsafe {
        game.global::<glam::Vec3>(LIGHT_OFFSET).write(glam::Vec3::ZERO);
        game.global::<*const Memory>(ACCUMULATOR).write(&raw const *accumulator);
        game.global::<*const Memory>(IMAGE_SPACE).write(&raw const *image_space);
        game.global::<*const Memory>(SCENE).write(&raw const *weather);
        let number = technique.number();
        let state = || original_state(view);
        let of_material = constants(game, (SET_UP_MATERIAL, Level::Material), shader, number, &material, state());
        let of_geometry = constants(game, (SET_UP_GEOMETRY, Level::Geometry), shader, number, &pass, state());
        for address in [ACCUMULATOR, IMAGE_SPACE, SCENE] {
            game.global::<*const Memory>(address).write(ptr::null());
        }
        [of_material, of_geometry]
    }
}

prop_compose! {
    fn look()(
        features: u64,
        numbers in prop::array::uniform9(0.0_f32..5.0),
        emissive in color(),
        [tint, _] in [color(), color()],
        alpha_threshold: u8,
        kind in 0..3,
    ) -> Look {
        const KINDS: Features = Features::all().difference(Features::from_bits_retain(!KIND_BITS));
        let [a, b, c, d, alpha, smoothness, specular_scale, power, scale] = numbers;
        let special = match kind {
            0 => Special::Nothing,
            1 => Special::Environment(Environment { scale, ..Environment::default() }),
            _ => Special::Skin(tint.extend(scale)),
        };
        let mut features = Features::from_bits_retain(features) - KINDS;
        features.set(Features::ENVIRONMENT, kind == 1);
        features.set(Features::SKIN_TINT, kind == 2);
        Look {
            features,
            uv_offset: Vec2::new(a, b),
            uv_scale: Vec2::new(c, d),
            alpha,
            alpha_threshold,
            emissive,
            smoothness,
            specular_scale,
            back_light_power: power,
            subsurface_rolloff: scale + 1.0,
            special,
            palette_scale: power + 1.0,
            ..Look::new(Features::empty(), &Surface::read(b"{}").expect("a surface with all defaults"))
        }
    }
}

/// The features that lead to another kind, for each of which the material has other numbers.
const KIND_BITS: u64 = Features::ENVIRONMENT
    .union(Features::GLOW_MAP)
    .union(Features::FACE)
    .union(Features::SKIN_TINT)
    .union(Features::HAIR)
    .union(Features::LANDSCAPE)
    .union(Features::DISTANT_LAND_BLEND)
    .union(Features::DISTANT_LAND)
    .union(Features::DISTANT_OBJECT)
    .union(Features::LAYERS)
    .union(Features::WIND)
    .union(Features::PROJECTED_TEXTURE)
    .union(Features::EYE_REFLECTION)
    .bits();

/// A shader that uses all constants of a group, but some of them.
fn shader() -> impl Strategy<Value = Shader<'static>> {
    any::<u32>().prop_map(|unused| {
        /// These need more room than four numbers: matrices for corners and lamps for pixels.
        const LARGE: usize = 24;
        /// The game sets it, but none of its shaders wants it.
        const SPECULAR_COLOR: usize = 25;
        let mut constants = [0xff; 32];
        let mut place = 0;
        for (number, constant) in constants.iter_mut().enumerate() {
            if number != SPECULAR_COLOR && (unused >> number & 1 == 0 || number < 2) {
                *constant = place;
                place += if number < 2 { LARGE as u8 } else { 4 };
            }
        }
        Shader { number: 0, input: 0, constants, buffers: [0, (SIZE / 4) as u8, (SIZE / 4) as u8, 0], code: &[] }
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(5_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn techniques_match(features in any::<(u64, u64)>(), all: bool) {
        let bits = if all { features.0 } else { features.0 & features.1 };
        // Those that blend and are on something else are not in this pass, and neither are secrets and those that
        // bend what is behind them.
        let others = Features::DECAL
            | Features::DYNAMIC_DECAL
            | Features::HIDE_SECRET
            | Features::REFRACTION
            | Features::TEMPORARY_REFRACTION;
        let features = Features::from_bits_retain(bits) - others;
        let ours = Technique::new(features);
        let mut game = game();
        // SAFETY: stands for `BSRenderPass::SetLights`, which counts who uses them, and for the function that gives back
        // passes that are left over. They are not the game's here.
        unsafe {
            game.replace(0x14287d480, nothing as *const c_void);
            game.replace(0x1427bbad0, nothing as *const c_void);
        }
        let blend = Some(Blend { source: 6, destination: 7 });
        prop_assert_eq!(ours.number(), original_technique(&game, features, blend));
        // SAFETY: the signatures of `BSLightingShaderMacros::GetVertexShaderID` and `GetPixelShaderID`.
        let shaders = [0x1428_bda90, 0x1428_bdac0]
            .map(|address| unsafe { game.function::<unsafe extern "win64" fn(u32) -> u32>(address)(ours.number()) });
        prop_assert_eq!(ours.shaders(), shaders);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn constants_match(shader in shader(), look in look(), (place, view, lights) in scene()) {
        // The game sets more for these than constants.
        let others = Features::MENU_SCREEN | Features::PIPBOY_SCREEN;
        let technique = Technique::new(look.features - others);
        // With more than six lamps, the game sets six, but tells the shader of all.
        let first = Lights { lamps: lights.lamps.iter().take(6).copied().collect(), ..lights.clone() };
        let originals = original(&game(), &shader, technique, &look, (&place, &view, &first));
        let ours = [
            [vertex_material(&shader, &look), pixel_material(&shader, technique, &look)],
            [
                vertex_geometry(&shader, technique, &place, &view),
                pixel_geometry(&shader, technique, &look, &place, &view, &lights),
            ],
        ];
        check_all(&shader, &ours, &originals)?;
    }
}
