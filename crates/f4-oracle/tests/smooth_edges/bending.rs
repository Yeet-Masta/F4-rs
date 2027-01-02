//! What bends pictures, compared with the game.

use std::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicPtr, Ordering},
};

use f4_core::maths::Transform;
use f4_formats::{
    material::{Effect, Surface},
    shader::Shader,
};
use f4_oracle::{
    game::{Game, game},
    shading::{Level, Memory, constants, is_close, nothing},
};
use f4_render::{
    Features, View, effect_pass,
    finish_pass::bend::{self, Look},
    mesh::Pose,
};
use glam::Vec2;
use proptest::prelude::*;

use super::camera;

/// The game's tables of virtual functions for properties of surfaces and of effects.
const LIGHTING_PROPERTY: usize = 0x1430_859f8;
const EFFECT_PROPERTY: usize = 0x1430_857c8;

/// The pass that the game gets from `add_pass`.
static PASS: AtomicPtr<Memory> = AtomicPtr::new(ptr::null_mut());

/// Stands for `RenderPassArray::Add`, which needs the game's memory. There is one pass, and the last one counts.
unsafe extern "win64" fn add_pass(_: usize, _: usize, _: usize, _: usize, technique: u32) -> *mut Memory {
    let pass = PASS.load(Ordering::Relaxed);
    // SAFETY: the test has set it to a pass that is still there.
    unsafe { (*pass).set(0x48, technique) };
    pass
}

/// The technique that the game chooses for a surface or an effect, and when it is drawn. 0 stands for never.
fn original_technique(game: &mut Game, features: Features, is_effect: bool) -> (u32, u8) {
    const GET_PASSES: [usize; 2] = [0x1427_cd790, 0x1427_cae10];
    const ADD_PASS: usize = 0x1427_bbb70;
    /// How many bytes a pass has, and where it has the next one.
    const SIZE: usize = 0x58;
    const NEXT: usize = 0x38;
    /// The object whose function makes commands for a graphics card.
    const UTILITY_SHADER: usize = 0x1467_331b0;
    let [mut property, mut geometry, mut material, mut fade_node] = [(); 4].map(|()| Memory::new());
    let [mut accumulator, scene_node, mut pass, mut shader] = [(); 4].map(|()| Memory::new());
    let functions = [nothing as *const c_void; 128];
    shader.set(0, functions.as_ptr());
    accumulator.set(0x558, scene_node.address());
    if !is_effect {
        // Surfaces can have several. The game uses those again that are there from the last picture.
        (0..3).for_each(|number| pass.set(number * SIZE + NEXT, pass.address() + (number + 1) * SIZE));
    }
    material.set(if is_effect { 0x54 } else { 0x80 }, 1.0_f32);
    fade_node.set(0x1a0, [1.0_f32, 1.0]);
    property.set(0, if is_effect { EFFECT_PROPERTY } else { LIGHTING_PROPERTY });
    property.set(0x28, 1.0_f32);
    property.set(0x2c, i32::MAX);
    property.set(0x30, features.bits());
    property.set(0x38, if is_effect { 0 } else { pass.address() });
    PASS.store(&raw mut *pass, Ordering::Relaxed);
    property.set(0x48, fade_node.address());
    property.set(0x58, material.address());
    property.set(0x64, 1.0_f32);
    geometry.set(0, functions.as_ptr());
    geometry.set(0x138, property.address());
    let mut choose = |game: &Game| {
        // SAFETY: the signature, and the objects have all that the functions read.
        unsafe {
            let old: usize = game.global::<usize>(UTILITY_SHADER).replace(shader.address());
            let get_passes: unsafe extern "win64" fn(*mut Memory, *const Memory, u32, *const Memory) -> usize =
                game.function(GET_PASSES[usize::from(is_effect)]);
            get_passes(&raw mut *property, &raw const *geometry, 0x18, &raw const *accumulator);
            game.global::<usize>(UTILITY_SHADER).write(old);
        }
    };
    // SAFETY: the stand-ins have the signatures of the originals, as far as they use them. Those without a result count
    // lights, look for colors of bones, make commands, and give passes back.
    unsafe {
        for without_result in [0x1428_7d480, 0x141b_97a10, 0x1428_665f0, 0x1427_bbad0] {
            game.replace(without_result, nothing as *const c_void);
        }
    }
    if is_effect {
        // SAFETY: as above.
        unsafe { game.with_replaced(ADD_PASS, add_pass as *const c_void, choose) };
    } else {
        choose(game);
    }
    (pass.get(0x48), pass.get(0x4c))
}

fn look() -> impl Strategy<Value = Look> {
    (any::<u64>(), prop::array::uniform6(0.0_f32..5.0)).prop_map(|(features, [strength, fade, a, b, c, d])| Look {
        features: Features::from_bits_retain(features),
        strength,
        fade,
        uv_offset: Vec2::new(a, b),
        uv_scale: Vec2::new(c, d),
    })
}

proptest! {
    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_things_bend_pictures(features: u64, is_effect: bool, bends: bool, is_hidden: bool) {
        /// When the game draws it.
        const WITH_WHAT_BENDS: u8 = 5;
        let mut features = Features::from_bits_retain(features) - Look::BENDS - Features::EFFECT_LIGHTING;
        features.set(Features::REFRACTION, bends);
        // Somebody who is hidden has this. Their effects are not there at all.
        features.set(Features::TEMPORARY_REFRACTION, is_hidden && !bends);
        // The first is another exception for what is hidden. The second needs memory for one more pass, and things with
        // the third are only there for somebody who looks for them.
        features -= Features::PIPBOY_SCREEN | Features::TINT | Features::HIDE_SECRET;
        let (technique, when) = original_technique(&mut game(), features, is_effect);
        let ours = if is_effect { features - Features::VERTEX_COLORS - Features::MODEL_SPACE_NORMALS } else { features };
        if is_effect && !bends {
            prop_assert!(when != WITH_WHAT_BENDS);
            prop_assert!(!is_hidden || technique == 0, "{technique:#x}");
        } else if features.intersects(Look::BENDS) {
            prop_assert_eq!((technique, when), (bend::technique(ours), WITH_WHAT_BENDS));
        } else {
            prop_assert!(when != WITH_WHAT_BENDS);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn they_bend_as_much(
        look in look(), (place, _) in camera(), (eye, frustum) in camera(), is_effect: bool,
        order in Just([0_u8, 1, 2]).prop_shuffle(),
    ) {
        const SET_UP_MATERIAL: usize = 0x1428_ba800;
        const SET_UP_GEOMETRY: usize = 0x1428_bab50;
        /// What everything is drawn for, which knows where the camera is.
        const ACCUMULATOR: usize = 0x1467_21ab0;
        /// The kind of a material, which its fourth and sixth functions say.
        extern "win64" fn kind_of_surface() -> u32 { 2 }
        extern "win64" fn kind_of_effect() -> u32 { 1 }
        // Places near the camera: a shader computes with what is left of them.
        let place = Transform { translation: eye.translation + place.translation / 512.0, scale: 1.5, ..place };
        let view = View::new(&eye, &frustum);
        let [mut property, mut geometry, mut pass, mut material, mut accumulator] = [(); 5].map(|()| Memory::new());
        let kind = if is_effect { kind_of_effect as *const c_void } else { kind_of_surface as *const c_void };
        let functions_of_material = [kind; 16];
        material.set(0, functions_of_material.as_ptr());
        material.set(0x0c, look.uv_offset);
        material.set(0x1c, look.uv_scale);
        material.set(if is_effect { 0xb0 } else { 0x84 }, look.strength);
        property.set(0, if is_effect { EFFECT_PROPERTY } else { LIGHTING_PROPERTY });
        property.set(0x30, look.features.bits());
        property.set(0x58, material.address());
        property.set(0xd4, look.fade);
        let functions = [nothing as *const c_void; 128];
        geometry.set(0, functions.as_ptr());
        geometry.set_transform(0x70, &place);
        geometry.set(0x138, property.address());
        accumulator.set(0x570, view.position);
        pass.set(0x10, property.address());
        pass.set(0x18, geometry.address());
        let number = bend::technique(look.features);
        // Shaders have constants in different orders. Each has room for a matrix here.
        let mut constants_of_shader = [0xff; 32];
        constants_of_shader.iter_mut().zip(order).for_each(|(place, order)| *place = order * 16);
        let shader = Shader { number, input: 0, constants: constants_of_shader, buffers: [32; 4], code: &[] };
        let game = game();
        // SAFETY: both functions read nothing that is not set, and the global is a pointer.
        let [material, geometry] = unsafe {
            game.global::<usize>(ACCUMULATOR).write(accumulator.address());
            let material = constants(&game, (SET_UP_MATERIAL, Level::Material), &shader, number, &material, Memory::new());
            let geometry = constants(&game, (SET_UP_GEOMETRY, Level::Geometry), &shader, number, &pass, Memory::new());
            game.global::<usize>(ACCUMULATOR).write(0);
            [material, geometry]
        };
        // The same numbers from where a mesh has them. The others say something else.
        let ours = if is_effect {
            let effect = effect_pass::Look::new(Features::empty(), &Effect::read(b"{}").unwrap());
            let environment_scale = look.strength;
            Look::of_effect(&effect_pass::Look {
                environment_scale, alpha: 7.0, uv_offset: look.uv_offset, uv_scale: look.uv_scale, ..effect
            })
        } else {
            let mut surface = Surface::read(b"{}").unwrap();
            let common = &mut surface.common;
            (common.refraction_power, common.environment_scale) = (look.strength, 7.0);
            (common.uv_offset, common.uv_scale) = (look.uv_offset, look.uv_scale);
            Look::of_surface(Features::empty(), &surface)
        };
        for (ours, original) in bend::of_material([&shader; 2], &ours).iter().zip(&material) {
            prop_assert!(ours.iter().zip(original).all(|(&ours, &original)| is_close(ours, original)));
        }
        // Effects bend as much far away.
        let look = Look { fade: if is_effect { 1.0 } else { look.fade }, ..look };
        let ours = bend::of_geometry(&shader, &look, Pose::from(&place), &view);
        let eye = usize::from(shader.constants[2]);
        for (place, (ours, original)) in ours.iter().zip(&geometry[0]).enumerate() {
            let original = if *original == f4_oracle::shading::NOTHING { 0.0 } else { *original };
            // The camera is far from the origin, and places relative to something lose what numbers cannot hold there.
            let tolerance = if (eye..eye + 3).contains(&place) { 0.1 } else { original.abs().max(1.0) * 1e-4 };
            prop_assert!((ours - original).abs() <= tolerance, "{place}: {ours} is not {original}");
        }
    }
}
