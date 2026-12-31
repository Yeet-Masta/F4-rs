//! Which of the game's shaders fits a surface, compared with the game.

use std::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

use f4_formats::{
    material::{Blend, Effect, Surface},
    nif::shape::{VertexLayout, VertexPart},
};
use f4_oracle::{
    data::check_archived,
    game::{Game, game},
};
use f4_render::{
    Features,
    geometry_pass::{Layout, Shape, Technique, is_decal},
};
use glam::Vec3;
use proptest::prelude::*;

/// An object of the game, whose fields are set by their offsets.
struct Block([u64; 0x80]);

impl Block {
    fn new() -> Box<Self> {
        Box::new(Self([0; 0x80]))
    }

    fn address(&mut self) -> u64 {
        ptr::from_mut(self) as u64
    }

    fn set<T>(&mut self, offset: usize, value: T) {
        assert!(offset + size_of::<T>() <= size_of::<Self>(), "outside of the object");
        // SAFETY: just checked that it is inside, and nothing else uses the object.
        unsafe { ptr::from_mut(self).byte_add(offset).cast::<T>().write_unaligned(value) };
    }
}

/// What the game's own reader and `BSShaderData::SetupShaderFlags` make of a material file.
fn original_features(game: &Game, before: Features, contents: &[u8], is_effect: bool) -> Features {
    const EFFECT: u32 = 0;
    const LIGHTING: u32 = 8;
    // SAFETY: the signatures of the constructor, `LoadBinary`, `SetupShaderFlags` and the destructor.
    let (new, load, set_up, drop): (
        unsafe extern "win64" fn(*mut Block),
        unsafe extern "win64" fn(*mut Block, *mut [u64; 4], u32),
        unsafe extern "win64" fn(*mut Block, *mut Block, *mut c_void, bool, bool),
        unsafe extern "win64" fn(*mut Block),
    ) = unsafe {
        (game.function(0x1427bd630), game.function(0x1427bf030), game.function(0x1427be080), game.function(0x1403901f0))
    };
    let start = contents.as_ptr() as u64;
    let mut stream = [start, contents.len() as u64, start, 0];
    let mut data = Block::new();
    let mut property = Block::new();
    property.set(0x30, before.bits());
    // SAFETY: both blocks are larger than the objects, and the stream holds the whole file.
    unsafe {
        new(&raw mut *data);
        load(&raw mut *data, &raw mut stream, if is_effect { EFFECT } else { LIGHTING });
        set_up(&raw mut *data, &raw mut *property, ptr::null_mut(), false, false);
        drop(&raw mut *data);
    }
    Features::from_bits_retain(property.0[0x30 / 8])
}

#[test]
#[ignore = "needs the game's executable and files"]
fn materials_set_the_same_features() {
    for before in [Features::empty(), Features::all()] {
        // The game does not look at the bones of an object that is not there.
        let expect = |contents: &[u8], is_effect| {
            let after = original_features(&game(), before, contents, is_effect);
            after | (before & Features::SKINNED)
        };
        let is_binary = |contents: &[u8]| contents.first() != Some(&b'{');
        let check = |features: Features, expected: Features| match features == expected {
            true => Ok(()),
            false => Err(format!("{:?} differ", features ^ expected)),
        };
        check_archived(".bgsm", |_, contents| {
            let surface = Surface::read(&contents).map_err(|error| error.to_string())?;
            if !is_binary(&contents) {
                return Ok(());
            }
            check(before.with_surface(&surface), expect(&contents, false))
        });
        check_archived(".bgem", |_, contents| {
            let effect = Effect::read(&contents).map_err(|error| error.to_string())?;
            if !is_binary(&contents) {
                return Ok(());
            }
            check(before.with_effect(&effect), expect(&contents, true))
        });
    }
}

/// Addresses of the game's tables of virtual functions.
const LIGHTING_PROPERTY: u64 = 0x1430859f8;
const GRASS_PROPERTY: u64 = 0x143095b98;
const SHAPE: u64 = 0x142e16ae8;
const MERGED_SHAPE: u64 = 0x142e31c58;
const CLIP_VOLUME: usize = 0x146721d28;

/// The technique that `BSLightingShaderProperty::GetRenderPasses` chooses, and when it is drawn.
fn original_technique(game: &Game, features: Features, shape: &Shape) -> (Technique, u8) {
    const PASSES: usize = 4;
    const PASS_SIZE: usize = 0x58;

    // SAFETY: the signature of the function.
    let get_passes: unsafe extern "win64" fn(*mut Block, *mut Block, u32, *mut Block) -> *const c_void =
        unsafe { game.function(0x1427cd790) };
    let [mut property, mut geometry, mut alpha, mut material] = [(); 4].map(|()| Block::new());
    let [mut fade_node, mut effect, mut accumulator, mut passes] = [(); 4].map(|()| Block::new());

    // The game uses passes again that are there from the last frame.
    for number in 0..PASSES {
        let next = if number + 1 < PASSES { passes.address() + (number as u64 + 1) * PASS_SIZE as u64 } else { 0 };
        passes.set(number * PASS_SIZE + 0x38, next);
    }

    material.set(0x80, if shape.is_see_through { 0.5_f32 } else { 1.0 });
    fade_node.set(0x1a0, [1.0_f32, 1.0]);
    // Blending and testing are one bit each, and between them are the two factors.
    // All files of faint things that do not blend have these factors.
    const NOT_BLENDED: u32 = 6 << 1 | 7 << 5;
    let blend = shape.blend.map_or(NOT_BLENDED, |blend| 1 | blend.source << 1 | blend.destination << 5);
    alpha.set(0x28, blend as u16 | u16::from(shape.has_alpha_test) << 9);
    effect.set(0x20, u64::from(shape.has_effect_mask));

    property.set(0, if shape.is_grass { GRASS_PROPERTY } else { LIGHTING_PROPERTY });
    property.set(0x28, 1.0_f32);
    // Its pass must be made anew.
    property.set(0x2c, i32::MAX);
    property.set(0x30, features.bits());
    property.set(0x38, passes.address());
    property.set(0x48, fade_node.address());
    property.set(0x50, if shape.has_effect_mask { effect.address() } else { 0 });
    property.set(0x58, material.address());
    property.set(0x64, 1.0_f32);

    geometry.set(0, if shape.layout == Layout::Instanced { MERGED_SHAPE } else { SHAPE });
    let has_alpha = shape.blend.is_some() || shape.has_alpha_test;
    geometry.set(0x130, if has_alpha { alpha.address() } else { 0 });
    geometry.set(0x150, u64::from(shape.has_face_data) << 52);
    geometry.set(0x158, if shape.layout == Layout::Combined { 15_u8 } else { 3 });

    // SAFETY: the objects have all fields that the function reads, and the test holds the lock of the game.
    unsafe {
        game.global::<u64>(CLIP_VOLUME).write(u64::from(shape.has_clip_volume));
        HAS_BONE_TINT.store(shape.has_bone_tint, Ordering::Relaxed);
        get_passes(&raw mut *property, &raw mut *geometry, 0x18, &raw mut *accumulator);
        game.global::<u64>(CLIP_VOLUME).write(0);
    }
    let pass = passes.0[0x48 / 8];
    (Technique::from_bits_retain(pass as u32), (pass >> 32) as u8)
}

static HAS_BONE_TINT: AtomicBool = AtomicBool::new(false);

/// Stands for `NiObjectNET::GetExtraData`, which is only asked for the colors of bones.
unsafe extern "win64" fn extra_data(_: *const c_void, _: *const c_void) -> usize {
    usize::from(HAS_BONE_TINT.load(Ordering::Relaxed))
}

/// Stands for `CreateCommandBuffer`, which needs a graphics card.
unsafe extern "win64" fn no_commands(_: *const c_void, _: *const c_void) -> usize {
    0
}

/// Stands for the function that gives back passes that are left over. They are not the game's here.
unsafe extern "win64" fn keep_passes(_: *const c_void, _: *const c_void) {}

/// Stands for `IsTextureCubeMap`, which needs a graphics card.
unsafe extern "win64" fn is_cube(_: *const c_void, _: *const c_void) -> bool {
    true
}

/// The game goes by the place of the colors. Without colors, the place is 0 in all meshes.
fn consistent(bits: u64) -> VertexLayout {
    let layout = VertexLayout { bits };
    let has_colors = layout.offset(VertexPart::Color).is_some();
    VertexLayout { bits: if has_colors { bits } else { bits & !COLOR_PLACE } }
}

const COLOR_PLACE: u64 = 0xf << 24;

fn shape() -> impl Strategy<Value = Shape> {
    let layout = prop_oneof![Just(Layout::Single), Just(Layout::Instanced), Just(Layout::Combined)];
    let blend = (0_u32..10, 0_u32..10).prop_map(|(source, destination)| Blend { source, destination });
    let flags = any::<[bool; 7]>();
    (layout, prop::option::of(blend), flags).prop_map(
        |(layout, blend, [faint, alpha, face, grass, mask, bones, clip])| Shape {
            layout,
            blend,
            is_see_through: faint,
            has_alpha_test: alpha,
            has_face_data: face,
            is_grass: grass,
            has_effect_mask: mask,
            has_bone_tint: bones,
            has_clip_volume: clip,
        },
    )
}

/// Few features at once, half of them, or nearly all.
fn features() -> impl Strategy<Value = Features> {
    // These lead to another pass, or to none.
    const OTHERS: Features = Features::TEMPORARY_REFRACTION.union(Features::REFRACTION).union(Features::HIDE_SECRET);
    prop_oneof![
        (0_u32..64).prop_map(|bit| 1 << bit),
        any::<(u64, u64)>().prop_map(|(a, b)| a & b),
        any::<u64>(),
        any::<(u64, u64)>().prop_map(|(a, b)| a | b),
    ]
    .prop_map(|bits| Features::from_bits_retain(bits) - OTHERS)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(20_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn techniques_match(features in features(), mut shape in shape()) {
        const DECAL: u8 = 2;
        const BLENDED_DECAL: u8 = 3;
        if !features.intersects(Features::DECAL | Features::DYNAMIC_DECAL) {
            // Another pass draws the others that blend.
            shape.blend = None;
        }
        let mut game = game();
        // SAFETY: the signatures of both.
        unsafe {
            game.replace(0x141b97a10, extra_data as *const c_void);
            game.replace(0x1428665f0, no_commands as *const c_void);
            game.replace(0x1427bbad0, keep_passes as *const c_void);
        }
        let technique = Technique::new(features, &shape);
        let (expected, order) = original_technique(&game, features, &shape);
        prop_assert_eq!(technique, expected);
        prop_assert_eq!(technique.contains(Technique::BLEND), order == BLENDED_DECAL);
        prop_assert_eq!(is_decal(features, shape.blend), order == DECAL || order == BLENDED_DECAL);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn impossible_features_are_left_out(
        features in any::<u64>().prop_map(Features::from_bits_retain),
        layout in any::<u64>().prop_map(consistent),
        has_bones: bool,
        color in prop::array::uniform3(prop_oneof![Just(0.0_f32), 0.0_f32..1.0]),
        scale in prop_oneof![Just(0.0_f32), 0.0_f32..2.0],
    ) {
        let mut game = game();
        let [mut property, mut geometry, mut material] = [(); 3].map(|()| Block::new());
        material.set(0x38, color);
        material.set(0x8c, scale);
        property.set(0x30, features.bits());
        property.set(0x58, material.address());
        geometry.set(0, SHAPE);
        geometry.set(0x140, u64::from(has_bones));
        geometry.set(0x150, layout.bits);
        // SAFETY: the signatures of `IsTextureCubeMap` and `MakeValidForRendering`, which uses only these objects.
        unsafe {
            game.replace(0x141d0f800, is_cube as *const c_void);
            let make_valid: unsafe extern "win64" fn(*mut Block, *mut Block) = game.function(0x1427ccb70);
            make_valid(&raw mut *property, &raw mut *geometry);
        }
        let expected = Features::from_bits_retain(property.0[0x30 / 8]);
        prop_assert_eq!(features.fit_to(layout, has_bones, Vec3::from(color) * scale), expected);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn shader_numbers_match(bits: u32) {
        let game = game();
        let technique = Technique::from_bits_retain(bits);
        // SAFETY: the signatures of `BSDFPrePassShaderMacros::GetVertexShaderID` and `GetPixelShaderID`.
        unsafe {
            let vertex: unsafe extern "win64" fn(u32) -> u32 = game.function(0x1428de4c0);
            let pixel: unsafe extern "win64" fn(u32) -> u32 = game.function(0x1428de550);
            prop_assert_eq!(technique.vertex_shader(), vertex(bits));
            prop_assert_eq!(technique.pixel_shader(), pixel(bits));
        }
    }
}
