//! Effects.

use std::{
    ffi::c_void,
    ptr,
    sync::{
        Once,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_core::maths::Transform;
use f4_formats::{
    material::{Blend, Effect, Falloff},
    nif::{Block, Nif, animation::Keys},
    shader::Shader,
};
use f4_oracle::{
    data::check_archived,
    game::{Game, game},
    scenes::SceneObject,
    shading::{Level, Memory, SIZE, constants, keep_material, nothing},
};
use f4_render::{
    Features, View,
    effect_pass::{
        DistanceFade, Look, Orientation, Sprite, Sprites, Stretch, Technique, material, pixel_geometry, vertex_geometry,
    },
    light::Lights,
};
use f4_scene::particles::LookChanges;
use glam::{Vec2, Vec3, Vec4};
use proptest::prelude::*;

use crate::scene::{check_all, color, functions, original_lights, original_state, scene, vector};

/// Where a `BSGeometry` has the middle of the sphere around it, in its own space.
const MIDDLE: usize = 0x120;
/// Where a `NiParticles` has its particles.
const PARTICLES: usize = 0x160;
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
    (place, middle): (&Transform, Vec3),
    view: &View,
    lights: &Lights,
) -> [[Vec<f32>; 2]; 2] {
    const DEPTHS: usize = 0x1467_21cd0;
    const EYE: usize = 0x1467_21ab0;
    const LIGHT_OFFSET: usize = 0x1467_21d00;
    const IMAGE_SPACE: usize = 0x1467_220e8;
    const SET_UP_MATERIAL: usize = 0x142885b20;
    const SET_UP_GEOMETRY: usize = 0x142886600;

    // The game has a buffer for each number of frames.
    let frames = look.sprites.as_ref().map_or(&[][..], |sprites| &sprites.frames);
    let mut frames_for_shader = vec![Vec4::NAN; frames.len()];
    let buffer = frames_for_shader.as_mut_ptr();
    let state = || {
        let mut state = original_state(view);
        state.set(8 + frames.len() * 8, buffer);
        state
    };
    let mut particles = Memory::new();
    particles.set(0x68, frames.as_ptr());
    particles.set(0x78, frames.len() as u32);
    let alpha = original_alpha(look);
    let [mut property, mut geometry, mut pass, mut image_space, mut accumulator] = [(); 5].map(|()| Memory::new());
    property.set(0x28, look.alpha * look.fade);
    property.set(0x30, look.features.bits());
    geometry.set(0, functions());
    geometry.set_transform(0x70, place);
    geometry.set(MIDDLE, middle);
    geometry.set(PARTICLES, particles.address());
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
    let constants = unsafe {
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
    };
    if technique.contains(Technique::FRAMES) {
        assert_eq!(frames_for_shader, frames);
    }
    constants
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

/// The object itself, for functions that ask whether it is of a class.
extern "win64" fn itself(object: usize) -> usize {
    object
}

/// The virtual functions of particles that have none here. They only say that they are particles.
fn functions_of_particles() -> [*const c_void; 80] {
    const IS_PARTICLES: usize = 17;
    let mut functions = [nothing as *const c_void; 80];
    functions[IS_PARTICLES] = itself as *const c_void;
    functions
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
    material.set(0xa0, if look.has_reflection_textures { name } else { 0 });
    material.set(0xa8, if look.has_reflection_textures { name } else { 0 });
    fade_node.set(0x1a0, look.fade);
    accumulator.set(0x558, scene_node.address());
    property.set(0, EFFECT_PROPERTY);
    property.set(0x2c, i32::MAX);
    property.set(0x30, look.features.bits());
    property.set(0x38, pass.address());
    property.set(0x48, fade_node.address());
    property.set(0x58, material.address());
    let alpha = original_alpha(look);
    let (mut particles, of_particles) = (Memory::new(), functions_of_particles());
    if let Some(sprites) = &look.sprites {
        particles.set(0x78, sprites.frames.len() as u32);
        geometry.set(PARTICLES, particles.address());
    }
    geometry.set(0, if look.sprites.is_some() { of_particles.as_ptr().cast() } else { functions() });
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
    fn sprites()(
        frames in prop::collection::vec(prop::array::uniform4(0.0_f32..1.0).prop_map(Vec4::from), 0..4),
        aspect in 0.25_f32..4.0,
        stretch in prop::option::of((0.25_f32..4.0, 0.0_f32..20.0, 1.0_f32..40.0)),
        orientation in prop::sample::select(vec![Orientation::Upright, Orientation::Turned, Orientation::AlongFlight]),
        distances in prop::array::uniform4(0_u16..100),
    ) -> Sprites {
        let stretch = stretch.map(|(aspect, slow, more)| Stretch { aspect, speeds: [slow, slow + more] });
        // Near ones from 0 to 200 and far ones from 1 to 300, each in both orders. Some do not fade at all.
        let [near_end, near, far_start, far] = distances.map(f32::from);
        let far_start = if far_start < 30.0 { 0.0 } else { far_start + 50.0 };
        let fade =
            DistanceFade { far_end: far_start + far + 1.0, far_start, near_start: near_end + near, near_end };
        Sprites { frames, aspect, stretch, orientation, fade }
    }
}

prop_compose! {
    fn look()(
        features: u64,
        [has_texture, has_palette, has_reflection_textures] in any::<[bool; 3]>(),
        sprites in prop::option::of(sprites()),
        numbers in prop::array::uniform11(0.0_f32..5.0),
        color in color(),
        [alpha, fade] in prop::array::uniform2(prop_oneof![3 => Just(1.0_f32), 1 => 0.0_f32..1.0]),
        blend in prop::option::of((0_u32..11, 0_u32..11)),
        alpha_threshold in prop::option::of(any::<u8>()),
        lighting_influence: u8,
    ) -> Look {
        let [a, b, c, d, color_scale, start, stop, start_alpha, stop_alpha, soft_depth, environment_scale] = numbers;
        let look = Look {
            features: Features::from_bits_retain(features),
            has_texture,
            has_palette,
            has_reflection_textures,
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
            sprites: None,
        };
        match sprites {
            Some(sprites) => look.with_sprites(sprites),
            None => look,
        }
    }
}

/// Particles that are near a camera at `view.position`, with some that do not move.
fn flying() -> impl Strategy<Value = Vec<Sprite>> {
    let velocity = prop_oneof![7 => vector(20.0), 1 => Just(Vec3::ZERO)];
    let size = (0.125_f32..10.0, -7.0_f32..7.0, any::<u8>(), 0.0_f32..1.0);
    let sprite = (vector(50.0), velocity, prop::array::uniform4(0.0_f32..1.0), size);
    let sprite = sprite.prop_map(|(position, velocity, color, (size, angle, frame, part_of_life))| Sprite {
        position,
        velocity,
        color: color.into(),
        size,
        angle,
        frame,
        part_of_life,
    });
    prop::collection::vec(sprite, 1..20)
}

/// A corner of a particle: the position with the number of the frame, the color, and the part of its life that is over.
type Corner = (Vec4, [u8; 4], f32);

fn corner(bytes: &[u8]) -> Corner {
    let (numbers, rest) = bytes.split_at(8);
    let numbers = numbers.as_chunks().0.iter().map(|&bytes| from_half(u16::from_le_bytes(bytes)));
    let (color, age) = (rest[..4].try_into().unwrap(), rest[4..8].try_into().unwrap());
    (Vec4::from_slice(&numbers.collect::<Vec<_>>()), color, f32::from_le_bytes(age))
}

fn from_half(bits: u16) -> f32 {
    let sign = if bits >> 15 == 0 { 1.0 } else { -1.0 };
    let (exponent, fraction) = (i32::from(bits >> 10 & 0x1f), f32::from(bits & 0x3ff) / 1024.0);
    let value = if exponent == 0 { fraction / 16384.0 } else { (1.0 + fraction) * 2.0_f32.powi(exponent - 15) };
    sign * value
}

/// Made-up particles as the game has them, in lists of their own.
struct Flying {
    positions: Vec<Vec3>,
    colors: Vec<Vec4>,
    radii: Vec<f32>,
    sizes: Vec<f32>,
    angles: Vec<f32>,
    frames: Vec<u8>,
    /// The velocity, the age, the life span, and three numbers that do not matter here.
    lives: Vec<[f32; 8]>,
}

impl Flying {
    fn new(sprites: &[Sprite]) -> Self {
        const RADIUS: f32 = 0.5;
        const LIFE_SPAN: f32 = 4.0;
        let life = |&Sprite { velocity: Vec3 { x, y, z }, part_of_life, .. }: &Sprite| {
            [x, y, z, part_of_life * LIFE_SPAN, LIFE_SPAN, 0.0, 0.0, 0.0]
        };
        Self {
            positions: sprites.iter().map(|sprite| sprite.position).collect(),
            colors: sprites.iter().map(|sprite| sprite.color).collect(),
            radii: vec![RADIUS; sprites.len()],
            sizes: sprites.iter().map(|sprite| sprite.size / RADIUS).collect(),
            angles: sprites.iter().map(|sprite| sprite.angle).collect(),
            frames: sprites.iter().map(|sprite| sprite.frame).collect(),
            lives: sprites.iter().map(life).collect(),
        }
    }

    /// A `NiPSysData`. It refers to these lists.
    fn original(&self, sprites: &Sprites) -> Box<Memory> {
        let mut data = Memory::new();
        data.set(0x38, self.positions.as_ptr());
        data.set(0x40, self.colors.as_ptr());
        data.set(0x48, self.radii.as_ptr());
        data.set(0x50, self.sizes.as_ptr());
        if sprites.orientation == Orientation::Turned {
            data.set(0x58, self.angles.as_ptr());
        }
        data.set(0x70, self.frames.as_ptr());
        data.set(0x7c, sprites.aspect);
        let along_flight = u16::from(sprites.orientation == Orientation::AlongFlight);
        if let Some(Stretch { aspect, speeds }) = sprites.stretch {
            data.set(0x80, aspect);
            data.set(0x84, speeds);
        }
        data.set(0x8c, along_flight | u16::from(sprites.stretch.is_some()) << 8);
        data.set(0x90, self.lives.as_ptr());
        data
    }
}

/// What `BSGraphics::Utility::PackDynamicParticleData` writes: four corners for each particle.
fn original_corners(
    game: &Game,
    sprites: &Sprites,
    flying: &[Sprite],
    (place, middle): (&Transform, Vec3),
    view: &View,
) -> Vec<Corner> {
    const PACK: usize = 0x1_41d2_4ad0;
    const STATE: usize = 0xb20;
    const SIZE_OF_CORNER: usize = 16;
    let lists = Flying::new(flying);
    let data = lists.original(sprites);
    let mut particles = Memory::new();
    particles.set_transform(0x70, place);
    particles.set(MIDDLE, middle);
    particles.set(PARTICLES, data.address());
    let DistanceFade { far_end, far_start, near_start, near_end } = sprites.fade;
    particles.set(0x168, [far_end, far_start, near_start, near_end].map(|distance| distance as u16));
    let mut state = original_state(view);
    let [right, up, forward] = [0, 1, 2].map(|row| view.view.row(row));
    state.set(0x1b70 + 0x6f0, [up, right, forward]);
    let mut corners = vec![0; flying.len() * 4 * SIZE_OF_CORNER];
    // SAFETY: the signature, and all objects have what the function reads. It writes four corners for each particle.
    unsafe {
        game.thread_local::<*const Memory>(STATE).write(&raw const *state);
        let pack: unsafe extern "win64" fn(u32, *const Memory, *mut u8) = game.function(PACK);
        pack(flying.len() as u32, &raw const *particles, corners.as_mut_ptr());
        game.thread_local::<*const Memory>(STATE).write(ptr::null());
    }
    corners.chunks(SIZE_OF_CORNER).map(corner).collect()
}

/// The classes that the game has to load to know how particles look. It loads no system without all of its modifiers.
fn is_needed(class: &str) -> bool {
    const OTHERS: [&str; 8] = [
        "NiNode",
        "NiParticleSystem",
        "BSWindModifier",
        "BSPSysInheritVelocityModifier",
        "BSPSysLODModifier",
        "BSPSysScaleModifier",
        "BSPSysSimpleColorModifier",
        "BSPSysSubTexModifier",
    ];
    class.starts_with("NiPSys") || OTHERS.contains(&class) || ["NiAlphaProperty", EFFECT_LOOK].contains(&class)
}

/// The class for the look of effects.
const EFFECT_LOOK: &str = "BSEffectShaderProperty";

/// Lets the game know the classes for the look of effects and what changes it. `mesh` is any that it can load without.
fn register_effect_look(game: &Game, mesh: &[u8]) {
    static READY: Once = Once::new();
    READY.call_once(|| {
        // This prepares the list of classes.
        game.load_scene(mesh.to_vec(), |class| is_needed(class) && class != EFFECT_LOOK);
        // SAFETY: the signature of `NiStream::RegisterLoader`, and the addresses of what makes an object of each class.
        // The last two functions set up which numbers the controllers change, as when the game starts.
        unsafe {
            let register: unsafe extern "win64" fn(*const i8, usize) = game.function(0x1_41bb_a390);
            register(c"BSEffectShaderProperty".as_ptr(), 0x1_427c_a9e0);
            register(c"BSEffectShaderPropertyFloatController".as_ptr(), 0x1_428c_6030);
            register(c"BSEffectShaderPropertyColorController".as_ptr(), 0x1_428c_6600);
            for start in [0x1_428c_5f40, 0x1_428c_6560] {
                game.function::<unsafe extern "win64" fn()>(start)();
            }
        }
    });
}

/// Stands for `BSShaderProperty::SetMaterial`, which would look for an equal one that is known. Each gets a copy here.
unsafe extern "win64" fn copy_material(property: *mut Memory, material: *const u8, _: bool) {
    const SIZE_OF_MATERIAL: usize = 0xb8;
    const MATERIAL: usize = 0x58;
    let mut copy = ptr::null_mut();
    if !material.is_null() {
        copy = Box::into_raw(Memory::new()).cast::<u8>();
        // SAFETY: the game only has materials of effects here, which have this size, and there is room for them.
        unsafe { copy.copy_from(material, SIZE_OF_MATERIAL) };
    }
    // SAFETY: every property of this kind has its material there.
    unsafe { property.byte_add(MATERIAL).cast::<*mut u8>().write_unaligned(copy) };
}

/// Runs something for which the game keeps a material for each look and loads no textures.
fn with_copied_materials<R>(game: &mut Game, run: impl FnOnce(&Game) -> R) -> R {
    const SET_MATERIAL: usize = 0x1_427b_c560;
    /// The functions of `BSEffectShaderMaterial` that load its textures and that free it, which a copy must outlive.
    const LEFT_OUT: [usize; 2] = [0x1_4288_4cc0, 0x1_4288_5350];
    // SAFETY: the signatures of what is replaced. Nobody looks at the results of the two that do nothing, and no other
    // test needs them. Others need `SetMaterial`.
    unsafe {
        for address in LEFT_OUT {
            game.replace(address, nothing as *const c_void);
        }
        game.with_replaced(SET_MATERIAL, copy_material as *const c_void, run)
    }
}

/// Where something that is drawn is in the game's memory, from the list of the node that it is in.
///
/// # Safety
///
/// It must be a `BSGeometry` with a look that is in a node.
unsafe fn address_in_parent(system: SceneObject<'_>) -> usize {
    /// The place of the look, of which each has its own.
    const LOOK: usize = 0x138;
    // SAFETY: an object in a node refers to it, and the node has a list of what is in it. All objects start with the
    // address of their functions, and those with the same ones are of the same class.
    unsafe {
        let parent = system.at(0x28);
        let (children, count) = (parent.get::<*const *const usize>(0x128), parent.get::<u16>(0x132));
        let is_it = |child: &*const usize| {
            !child.is_null() && **child == system.get::<usize>(0) && *child.byte_add(LOOK) == system.get::<usize>(LOOK)
        };
        (0..usize::from(count)).map(|index| *children.add(index)).find(is_it).expect("in its parent") as usize
    }
}

/// What the particles of a system of the game have in common.
fn original_sprites(system: SceneObject<'_>) -> Sprites {
    // SAFETY: a `NiParticleSystem` has its particles there, and all of these numbers.
    unsafe {
        let data = system.at(PARTICLES);
        let frames = data.get::<*const Vec4>(0x68);
        let frames = (0..data.get::<u32>(0x78) as usize).map(|index| frames.add(index).read_unaligned());
        let (aspect_flags, has_angles) = (data.get::<u16>(0x8c), data.get::<usize>(0x58) != 0);
        let [far_end, far_start, near_start, near_end] = system.get::<[u16; 4]>(0x168).map(f32::from);
        Sprites {
            frames: frames.collect(),
            aspect: data.get(0x7c),
            stretch: (aspect_flags >> 8 & 1 != 0).then(|| Stretch { aspect: data.get(0x80), speeds: data.get(0x84) }),
            orientation: match (has_angles, aspect_flags & 1 != 0) {
                (true, _) => Orientation::Turned,
                (_, true) => Orientation::AlongFlight,
                _ => Orientation::Upright,
            },
            fade: DistanceFade { far_end, far_start, near_start, near_end },
        }
    }
}

/// What the game has made of the look of an effect of a mesh, and the technique that it chooses for it.
fn original_effect(game: &Game, effect: SceneObject<'_>, sprites: Option<Sprites>) -> (Look, u32) {
    // SAFETY: a `BSGeometry` has its alpha and its shader at these places, which refer to what the rest of this reads,
    // and the two functions have these signatures.
    unsafe {
        let (alpha, property) = (effect.at(0x130), effect.at(0x138));
        let [alpha_address, property_address] = [0x130, 0x138].map(|place| effect.get::<usize>(place));
        let address = address_in_parent(effect);
        let set_up: unsafe extern "win64" fn(usize, usize) -> bool = game.function(0x1_427c_ab60);
        set_up(property_address, address);
        let determine: unsafe extern "win64" fn(usize, usize, usize) -> u32 = game.function(0x1_427c_b800);
        let technique = determine(property_address, address, alpha_address);

        let (flags, threshold) =
            if alpha_address == 0 { (0, 0) } else { (alpha.get::<u16>(0x28), alpha.get::<u8>(0x2a)) };
        let blend = Blend { source: u32::from(flags >> 1 & 15), destination: u32::from(flags >> 5 & 15) };
        let material = property.at(0x58);
        let [start, stop, start_alpha, stop_alpha] = material.get(0x38);
        let length: unsafe extern "win64" fn(usize) -> u32 = game.function(0x1_41b4_2170);
        let has_name = |place| length(property.get::<usize>(0x58) + place) != 0;
        let found = Look {
            features: Features::from_bits_retain(property.get(0x30)),
            has_texture: has_name(0x88),
            has_palette: has_name(0x90),
            has_reflection_textures: has_name(0xa0) && has_name(0xa8),
            uv_offset: material.get(0x0c),
            uv_scale: material.get(0x1c),
            color: material.get(0x48),
            color_scale: material.get(0x84),
            alpha: material.get(0x54),
            fade: 1.0,
            blend: (flags & 1 != 0).then_some(blend),
            alpha_threshold: (flags >> 9 & 1 != 0).then_some(threshold),
            falloff: Falloff { start, stop, start_alpha, stop_alpha },
            lighting_influence: material.get(0xb5),
            soft_depth: material.get(0x80),
            environment_scale: material.get(0xb0),
            sprites,
        };
        (found, technique)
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
        shader in shader(), look in look(), (place, view, lights) in scene(), middle in vector(50.0),
    ) {
        // The game sets more for a screen than constants.
        let technique = Technique::new(&look) - Technique::SCREEN - Technique::EYE_REFLECTION;
        // No bones move particles.
        let technique = if look.sprites.is_some() { technique - Technique::SKINNED } else { technique };
        let originals = original(&game(), &shader, technique, &look, (&place, middle), &view, &lights);
        // Corners of particles are relative to the middle.
        let to_middle = Transform { translation: middle, ..Transform::IDENTITY };
        let place = if look.sprites.is_some() { place * to_middle } else { place };
        let ours = [
            material([&shader; 2], technique, &look, &view),
            [
                vertex_geometry(&shader, technique, &place, &view),
                pixel_geometry(&shader, technique, &look, &place, &view, &lights),
            ],
        ];
        check_all(&shader, &ours, &originals)?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn corners_of_particles_match(
        sprites in sprites(), flying in flying(), (place, view, _) in scene(), middle in vector(50.0),
    ) {
        let forward = view.view.row(2).truncate();
        // The game compares places in the space of the particles with a direction in the world.
        let order = by_depth(&flying, place.rotation.transpose() * forward);
        let order_of_game = by_depth(&flying, forward);
        prop_assume!(order.is_some() && order_of_game.is_some());
        let (order, order_of_game) = (order.unwrap(), order_of_game.unwrap());

        let game = game();
        let corners = |flying: &[Sprite]| original_corners(&game, &sprites, flying, (&place, middle), &view);
        let ours = sprites.corners(&flying, middle, &place, &view);
        prop_assert_eq!(ours.len(), order.len() * 4 * SIZE_OF_CORNER);
        // Alone, no particle can be in a wrong order or changed by another.
        for (ours, sprite) in ours.chunks(4 * SIZE_OF_CORNER).zip(&order) {
            compare_corners(ours, &corners(&[*sprite]))?;
        }

        // Together, they are as the game has them, but for its two mistakes.
        let mut mistaken = Vec::new();
        let mut are_hidden = false;
        for sprite in &order_of_game {
            // All corners of these are in the middle.
            let size = if are_hidden { 0.0 } else { sprite.size };
            mistaken.extend(sprites.corners(&[Sprite { size, ..*sprite }], middle, &place, &view));
            // It has no direction on the picture, and the game takes that of the one before for the next.
            are_hidden |= sprites.orientation == Orientation::AlongFlight && sprite.velocity == Vec3::ZERO;
        }
        compare_corners(&mistaken, &corners(&flying))?;
    }
}

/// Particles in the order of how far they are in a direction, the farthest first. Nothing if two are about as far.
///
/// The game sorts with `QuickSort`, which puts particles that are equally far away into any order.
fn by_depth(flying: &[Sprite], direction: Vec3) -> Option<Vec<Sprite>> {
    const LEAST: f32 = 0.001;
    let depth = |sprite: &Sprite| direction.dot(sprite.position);
    let mut order = flying.to_vec();
    order.sort_by(|a, b| depth(b).total_cmp(&depth(a)));
    order.is_sorted_by(|a, b| depth(a) - depth(b) > LEAST).then_some(order)
}

const SIZE_OF_CORNER: usize = 20;

/// Compares corners of ours with those of the game.
fn compare_corners(ours: &[u8], originals: &[Corner]) -> Result<(), TestCaseError> {
    const TEXTURE: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    prop_assert_eq!(ours.len(), originals.len() * SIZE_OF_CORNER);
    for (number, (bytes, original)) in ours.chunks(SIZE_OF_CORNER).zip(originals).enumerate() {
        let (place, color, age) = corner(bytes);
        let &(original_place, original_color, original_age) = original;
        // Numbers with 16 bits have 11 of them for the digits.
        let is_close = (place - original_place).abs().cmple(original_place.abs() / 512.0 + 0.01).all();
        prop_assert!(is_close, "corner {number}: {place} and {original_place}");
        prop_assert_eq!(place.w, original_place.w);
        let is_same_color = color.iter().zip(original_color).all(|(&ours, original)| ours.abs_diff(original) <= 1);
        prop_assert!(is_same_color, "corner {number}: {color:?} and {original_color:?}");
        prop_assert!((age - original_age).abs() < 1e-5, "corner {number}: {age} and {original_age}");
        let texture = [16, 18].map(|place| from_half(u16::from_le_bytes([bytes[place], bytes[place + 1]])));
        prop_assert_eq!(texture, TEXTURE[number % 4]);
    }
    Ok(())
}

/// Lets the effects of a mesh not say how much lights change their color.
fn leave_out_influence(mesh: &Nif, contents: &mut [u8]) {
    for block in &mesh.blocks {
        let Block::BSEffectShaderProperty(shader) = block else { continue };
        // The number follows the name of the texture and what is past its edges.
        let name = shader.texture.0.as_bytes();
        if name.is_empty() {
            continue;
        }
        let before = [name, &[shader.texture_clamp, shader.lighting_influence]].concat();
        if let Some(start) = contents.windows(before.len()).position(|bytes| bytes == before) {
            contents[start + name.len() + 1] = 0;
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn effects_of_meshes_have_the_same_look() {
    let [shapes, particles] = [(); 2].map(|()| AtomicUsize::new(0));
    check_archived(".nif", |_, contents| {
        if !contents.windows(EFFECT_LOOK.len()).any(|bytes| bytes == EFFECT_LOOK.as_bytes()) {
            return Ok(());
        }
        // Another test looks at the meshes that cannot be read.
        let Ok(mut mesh) = Nif::read(&contents) else { return Ok(()) };
        // No real mesh leaves this out, so half of them get it here.
        let mut contents = contents;
        if contents.len() % 2 == 0 {
            leave_out_influence(&mesh, &mut contents);
            mesh = Nif::read(&contents).map_err(|error| error.to_string())?;
        }
        if !can_be_loaded(&mesh) {
            return Ok(());
        }
        let compare = |game: &Game| {
            register_effect_look(game, &contents);
            let all = game.load_scene(contents.clone(), is_needed_for_changes).all();
            for block in &mesh.blocks {
                let (geometry, count) = match block {
                    Block::NiParticleSystem(system) => (&system.geometry, &particles),
                    Block::BSTriShape(shape) if shape.geometry.skin.0.is_none() => (&shape.geometry, &shapes),
                    _ => continue,
                };
                let name = &*geometry.placed.object.name;
                let is_it = |effect: &&SceneObject| effect.name() == name && effect.is(block.kind());
                let same_name: Vec<_> = all.iter().filter(is_it).collect();
                let (&[&theirs], Some(Block::BSEffectShaderProperty(shader))) =
                    (&same_name[..], mesh.get(geometry.shader))
                else {
                    continue;
                };
                // The game takes the look from its file then.
                if !shader.shader.object.name.is_empty() {
                    continue;
                }
                let alpha = match mesh.get(geometry.alpha) {
                    Some(Block::NiAlphaProperty(alpha)) => Some(&**alpha),
                    _ => None,
                };
                let ours = Look::of_mesh(shader, alpha);
                let (ours, sprites) = match block {
                    Block::NiParticleSystem(system) => {
                        let Some(Block::NiPSysData(data)) = mesh.get(system.data) else { continue };
                        (ours.with_sprites(Sprites::new(system, data)), Some(original_sprites(theirs)))
                    }
                    _ => (ours.with_layout(geometry.layout, false), None),
                };
                let (expected, technique) = original_effect(game, theirs, sprites);
                // The game adds the part for surfaces later.
                let parts = Technique::new(&ours) - Technique::DECAL;
                if ours != expected || parts.bits() != technique {
                    return Err(format!("{name}: {ours:?}\n{expected:?} with {technique:#x}"));
                }
                count.fetch_add(1, Ordering::Relaxed);
            }
            Ok(())
        };
        with_copied_materials(&mut game(), compare)
    });
    let [shapes, particles] = [shapes, particles].map(AtomicUsize::into_inner);
    println!("{shapes} shapes and {particles} systems of particles");
    assert!(shapes > 2000 && particles > 500, "only {shapes} shapes and {particles} systems");
}

/// Whether the game can load a mesh here: its root has to be simple, and no step of its particles may be missing.
fn can_be_loaded(mesh: &Nif) -> bool {
    let is_loadable = |block: &Block| is_needed(block.kind()) || block.modifier().is_none();
    mesh.get(mesh.roots[0]).is_some_and(|root| root.kind() == "NiNode") && mesh.blocks.iter().all(is_loadable)
}

/// The classes that the game has to load to change looks.
fn is_needed_for_changes(class: &str) -> bool {
    const CLASSES: [&str; 11] = [
        "NiNode",
        "BSTriShape",
        "NiParticleSystem",
        EFFECT_LOOK,
        "BSEffectShaderPropertyFloatController",
        "BSEffectShaderPropertyColorController",
        "NiFloatInterpolator",
        "NiFloatData",
        "NiPoint3Interpolator",
        "NiPosData",
        "NiAlphaProperty",
    ];
    CLASSES.contains(&class) || is_needed(class)
}

/// The numbers of a look that can change, as the game has them for something in a scene.
fn original_numbers(thing: SceneObject<'_>, look: &Look) -> Look {
    // SAFETY: everything that is drawn has its `BSEffectShaderProperty` there, as the caller has checked, which refers to
    // its material with these numbers.
    unsafe {
        let material = thing.at(0x138).at(0x58);
        let [start, stop, start_alpha, stop_alpha] = material.get(0x38);
        Look {
            uv_offset: material.get(0x0c),
            uv_scale: material.get(0x1c),
            falloff: Falloff { start, stop, start_alpha, stop_alpha },
            color: material.get(0x48),
            alpha: material.get(0x54),
            color_scale: material.get(0x84),
            ..look.clone()
        }
    }
}

/// The numbers of a look that can change.
fn changing_numbers(look: &Look) -> [f32; 13] {
    let Look { uv_offset, uv_scale, color, color_scale, alpha, falloff, .. } = look;
    let Falloff { start, stop, start_alpha, stop_alpha } = *falloff;
    let [[u, v], [width, height]] = [uv_offset, uv_scale].map(Vec2::to_array);
    [u, v, width, height, color.x, color.y, color.z, *color_scale, *alpha, start, stop, start_alpha, stop_alpha]
}

/// Gives keys with tension, continuity and bias other numbers for these, as most have 0. Says whether there are any.
fn tighten(mesh: &Nif, contents: &mut [u8]) -> bool {
    /// The time and the value of each key as they are in the file, with the numbers.
    fn keys<T: Copy, const N: usize>(keys: &Keys<T>, numbers: impl Fn(T) -> [f32; N]) -> Vec<(Vec<f32>, [f32; 3])> {
        let keys = keys.keys.iter();
        keys.filter_map(|key| Some(([&[key.time][..], &numbers(key.value)].concat(), key.tcb?))).collect()
    }
    const TCB: [f32; 3] = [0.25, -0.5, 0.375];
    let keys = mesh.blocks.iter().flat_map(|block| match block {
        Block::NiFloatData(data) => keys(data, |value| [value]),
        Block::NiPosData(data) => keys(data, |value| value.to_array()),
        _ => Vec::new(),
    });
    let mut is_any = false;
    for (start, tcb) in keys {
        let bytes =
            |tcb: &[f32; 3]| [&start, &tcb[..]].concat().iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<_>>();
        let (old, new) = (bytes(&tcb), bytes(&TCB));
        // Something else can have the same bytes.
        let places = contents.windows(old.len()).enumerate().filter(|(_, bytes)| *bytes == old);
        let places: Vec<_> = places.map(|(place, _)| place).collect();
        if let [start] = places[..] {
            contents[start..start + old.len()].copy_from_slice(&new);
            is_any = true;
        }
    }
    is_any
}

#[test]
#[ignore = "needs the game's executable and files"]
fn looks_change_as_in_the_game() {
    /// Which of two places the next picture takes the places of textures from. Shaders read the other meanwhile.
    const NEXT_PLACES: usize = 0x1_4672_1cc8;
    let [shapes, particles, tightened] = [(); 3].map(|()| AtomicUsize::new(0));
    check_archived(".nif", |_, contents| {
        if !contents.windows(EFFECT_LOOK.len()).any(|bytes| bytes == EFFECT_LOOK.as_bytes()) {
            return Ok(());
        }
        let mut contents = contents;
        // Another test looks at the meshes that cannot be read.
        let Ok(mut mesh) = Nif::read(&contents) else { return Ok(()) };
        if tighten(&mesh, &mut contents) {
            mesh = Nif::read(&contents).map_err(|error| error.to_string())?;
            tightened.fetch_add(1, Ordering::Relaxed);
        }
        let changing = mesh.blocks.iter().filter_map(|block| {
            let (geometry, count) = match block {
                Block::NiParticleSystem(system) => (&system.geometry, &particles),
                Block::BSTriShape(shape) => (&shape.geometry, &shapes),
                _ => return None,
            };
            let Some(Block::BSEffectShaderProperty(shader)) = mesh.get(geometry.shader) else { return None };
            let changes = LookChanges::new(&mesh, shader);
            (!changes.is_empty()).then(|| (&geometry.placed.object.name, Look::of_mesh(shader, None), changes, count))
        });
        let changing: Vec<_> = changing.collect();
        if changing.is_empty() || !can_be_loaded(&mesh) {
            return Ok(());
        }
        let compare = |game: &Game| {
            register_effect_look(game, &contents);
            let root = game.load_scene(contents.clone(), is_needed_for_changes);
            let all = root.all();
            let fade_node = Memory::new();
            for system in all.iter().filter(|thing| thing.is("NiParticleSystem")) {
                // SAFETY: a system has its shader there, or none, and steps of it ask the node of that for the distance.
                unsafe {
                    if system.get::<usize>(0x138) != 0 {
                        system.at(0x138).set(0x48, fade_node.address());
                    }
                }
            }
            let mut pairs = Vec::new();
            for (name, ours, changes, count) in changing {
                let same_name: Vec<_> = all.iter().filter(|thing| thing.name() == **name).collect();
                if let &[&theirs] = &same_name[..] {
                    pairs.push((ours, changes, theirs));
                    count.fetch_add(1, Ordering::Relaxed);
                }
            }
            for step in 0..100_u16 {
                let time = f32::from(step) * 0.17;
                root.update(Some(time));
                for (ours, changes, theirs) in &mut pairs {
                    changes.apply(time, ours);
                    let expected = original_numbers(*theirs, ours);
                    let [found, expected] = [&*ours, &expected].map(changing_numbers);
                    if found.map(f32::to_bits) != expected.map(f32::to_bits) {
                        return Err(format!("{} at {time}: {found:?} instead of {expected:?}", theirs.name()));
                    }
                }
            }
            Ok(())
        };
        let mut game = game();
        // SAFETY: the type of the global.
        unsafe { game.global::<u32>(NEXT_PLACES).write(0) };
        with_copied_materials(&mut game, compare)
    });
    let [shapes, particles, tightened] = [shapes, particles, tightened].map(AtomicUsize::into_inner);
    println!("{shapes} shapes and {particles} systems of particles, and {tightened} meshes with tension");
    assert!(shapes > 400 && particles > 40 && tightened > 5, "{shapes}, {particles}, {tightened}");
}
