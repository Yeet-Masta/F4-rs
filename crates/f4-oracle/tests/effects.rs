//! What shaders of effects know about them, and which of them the game takes, compared with the game.

use std::{ffi::c_void, ptr};

use f4_core::maths::Transform;
use f4_formats::{
    material::{Blend, Effect, Falloff},
    shader::Shader,
};
use f4_oracle::{
    data::check_archived,
    game::{Game, game},
    shading::{Level, Memory, SIZE, constants, is_close, keep_material, nothing},
};
use f4_render::{
    Features, View,
    effect_pass::{Look, Technique, material, pixel_geometry, vertex_geometry},
    light::{Ambient, Lamp, Lights, Sun},
};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use proptest::prelude::*;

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

    let state = || {
        let mut state = Memory::new();
        state.set(0x1b70 + 0x6b0, view.position);
        // The game keeps the matrix of the camera turned around.
        state.set(0x1b70 + 0x7a0, view.projection * view.view);
        state
    };
    let functions = [nothing as *const c_void; 80];
    let alpha = original_alpha(look);
    let [mut property, mut geometry, mut pass, mut image_space, mut accumulator] = [(); 5].map(|()| Memory::new());
    property.set(0x28, look.alpha * look.fade);
    property.set(0x30, look.features.bits());
    geometry.set(0, functions.as_ptr());
    geometry.set_transform(0x70, place);
    geometry.set(0x130, alpha.address());
    geometry.set(0x140, usize::from(technique.contains(Technique::SKINNED)));
    accumulator.set(0x570, view.position);
    image_space.set(0x98, lights.sun.image_strength);

    let mut sun = Memory::new();
    sun.set(0x144, lights.sun.strength);
    sun.set(0x17c, lights.sun.color);
    let lamps: Vec<_> = lights.lamps.iter().map(|lamp| (lamp.fade, original_lamp(lamp))).collect();
    let scene_lights = [(1.0, sun)].into_iter().chain(lamps).map(|(fade, light)| {
        let mut scene_light = Memory::new();
        scene_light.set(0x10, fade);
        scene_light.set(0xb8, light.address());
        (scene_light, light)
    });
    let scene_lights: Vec<_> = scene_lights.collect();
    let addresses: Vec<_> = scene_lights.iter().map(|(scene_light, _)| scene_light.address()).collect();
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

fn original_lamp(lamp: &Lamp) -> Box<Memory> {
    let mut light = Memory::new();
    light.set(0xa0, lamp.position.extend(1.0));
    light.set(0x12c, lamp.color);
    light.set(0x138, [lamp.radius; 3]);
    light.set(0x144, lamp.strength);
    light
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
    unsafe {
        game.replace(0x1427bc560, keep_material as *const c_void);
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
    }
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
        let expected = is_binary.then(|| original_look(&mut game(), &contents, ours.clone()));
        match expected {
            Some(expected) if format!("{ours:?}") != format!("{expected:?}") => Err(format!("{ours:?}\n{expected:?}")),
            _ => Ok(()),
        }
    });
}

/// The technique that `BSEffectShaderProperty::DetermineTechniqueID` finds.
fn original_technique(game: &Game, look: &Look) -> u32 {
    let mut material = Memory::new();
    let text = c"a.dds";
    // SAFETY: the signature of the constructor of `BSFixedString`, which is one pointer.
    let name = unsafe {
        let mut entry = 0_usize;
        game.function::<unsafe extern "win64" fn(&mut usize, *const i8)>(0x141b41d40)(&mut entry, text.as_ptr());
        entry
    };
    material.set(0x88, if look.has_texture { name } else { 0 });
    material.set(0x90, if look.has_palette { name } else { 0 });
    let mut property = Memory::new();
    property.set(0x30, look.features.bits());
    property.set(0x58, material.address());
    let alpha = original_alpha(look);
    let alpha = if look.blend.is_some() { &raw const *alpha } else { ptr::null() };
    // SAFETY: the signature of the function, and the objects have all that it reads.
    unsafe {
        let determine: unsafe extern "win64" fn(*const Memory, *const c_void, *const Memory) -> u32 =
            game.function(0x1427cb800);
        determine(&raw const *property, ptr::null(), alpha)
    }
}

/// The numbers of shaders for all techniques, those that are not here yet too.
fn original_shaders(game: &Game, technique: u32) -> [u32; 2] {
    // SAFETY: the signatures of `BSEffectShaderMacros::GetVertexShaderID` and `GetPixelShaderID`, which only calculate.
    [0x1428_df990, 0x1428_df9a0]
        .map(|address| unsafe { game.function::<unsafe extern "win64" fn(u32) -> u32>(address)(technique) })
}

fn vector(range: f32) -> impl Strategy<Value = Vec3> {
    prop::array::uniform3(-range..range).prop_map(Vec3::from)
}

fn color() -> impl Strategy<Value = Vec3> {
    prop::array::uniform3(0.0_f32..1.0).prop_map(Vec3::from)
}

fn turned() -> impl Strategy<Value = Mat3> {
    (vector(1.0), 0.1_f32..1.0).prop_map(|(axis, w)| Mat3::from_quat(Quat::from_vec4(axis.extend(w)).normalize()))
}

prop_compose! {
    /// A place near the camera. Further away, the numbers are less precise than what the test allows.
    fn place()(rotation in turned(), translation in vector(100.0), scale in 0.2_f32..5.0) -> Transform {
        Transform { rotation, translation, scale }
    }
}

prop_compose! {
    fn view()(rotation in turned(), position in vector(100.0), near in 1.0_f32..20.0, far in 1e2_f32..1e4) -> View {
        let projection = Mat4::from_cols_array_2d(&[[1.5, 0., 0., 0.], [0., 2., 0., 0.], [0., 0., 1., 1.], [0., 0., -near, 0.]]);
        View { view: Mat4::from_mat3(rotation), projection, position, depths: [near, far] }
    }
}

prop_compose! {
    fn look()(
        features: u64,
        [has_texture, has_palette] in any::<[bool; 2]>(),
        numbers in prop::array::uniform11(0.0_f32..5.0),
        color in color(),
        [alpha, fade] in prop::array::uniform2(0.0_f32..1.0),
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

prop_compose! {
    /// Up to six lamps, of which effects only take the first four.
    fn lights()(
        color in color(),
        [strength, image_strength] in prop::array::uniform2(0.0_f32..5.0),
        lamps in prop::collection::vec((vector(100.0), color(), prop::array::uniform3(0.1_f32..5.0)), 0..6),
    ) -> Lights {
        let lamps = lamps.into_iter().map(|(position, color, [radius, strength, fade])| {
            Lamp { position, radius: radius * 100.0, color, strength, fade, falloff: [1.0; 3] }
        });
        Lights {
            sun: Sun { direction: Vec3::X, color, strength, image_strength, glare: 0.0, fog_power: 1.0 },
            ambient: Ambient { sides: [[Vec3::ZERO; 2]; 3] },
            lamps: lamps.collect(),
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
        const DECAL: u32 = Technique::DECAL.bits();
        let ours = Technique::new(&look);
        let game = game();
        // The game adds this part later.
        prop_assert_eq!(ours.bits() & !DECAL, original_technique(&game, &look));
        prop_assert_eq!(ours.shaders(), original_shaders(&game, ours.bits()));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn constants_match(
        shader in shader(), look in look(), place in place(), view in view(), lights in lights(),
    ) {
        // The game sets more for a screen than constants.
        let technique = Technique::new(&look) - Technique::SCREEN - Technique::EYE_REFLECTION;
        let place = Transform { translation: view.position + place.translation, ..place };
        let lamps = lights.lamps.iter().map(|lamp| Lamp { position: view.position + lamp.position, ..*lamp }).collect();
        let lights = Lights { lamps, ..lights };
        let originals = original(&game(), &shader, technique, &look, &place, &view, &lights);
        let ours = [
            material([&shader; 2], technique, &look, &view),
            [
                vertex_geometry(&shader, technique, &place, &view),
                pixel_geometry(&shader, technique, &look, &place, &view, &lights),
            ],
        ];
        for (kind, (ours, original)) in ours.iter().flatten().zip(originals.iter().flatten()).enumerate() {
            for (place, (&ours, &original)) in ours.iter().zip(original).enumerate() {
                let constant = shader.constants.iter().rposition(|&start| start != 0xff && usize::from(start) <= place);
                prop_assert!(is_close(ours, original), "kind {kind}, {constant:?} at {place}: {ours} and {original}");
            }
        }
    }
}
