//! Cameras and lights for the tests, and how the game keeps them.

use std::ffi::c_void;

use f4_core::maths::Transform;
use f4_formats::shader::Shader;
use f4_oracle::shading::{Memory, is_close, nothing};
use f4_render::{
    View,
    light::{Ambient, Lamp, Lights, Sun},
};
use glam::{Mat3, Mat4, Quat, Vec3};
use proptest::prelude::*;

/// What the game's state has of a camera.
pub fn original_state(view: &View) -> Box<Memory> {
    let mut state = Memory::new();
    state.set(0x1b70 + 0x6b0, view.position);
    // The game keeps the matrix of the camera turned around.
    state.set(0x1b70 + 0x7a0, view.projection * view.view);
    state
}

/// The game's functions for things that have none here. They all give 0.
static FUNCTIONS: [unsafe extern "win64" fn() -> usize; 80] = [NOTHING; 80];
const NOTHING: unsafe extern "win64" fn() -> usize = nothing;

/// The table of [`FUNCTIONS`].
pub fn functions() -> *const c_void {
    FUNCTIONS.as_ptr().cast()
}

/// The sun and then the lamps: first what the scene knows about each, then the light itself.
pub fn original_lights(lights: &Lights) -> Vec<[Box<Memory>; 2]> {
    let mut sun = Memory::new();
    sun.set(0x12c, lights.sun.color);
    sun.set(0x144, lights.sun.strength);
    sun.set(0x170, lights.sun.direction);
    sun.set(0x17c, lights.sun.effect_color);
    let lamps = lights.lamps.iter().map(|lamp| {
        let mut light = Memory::new();
        light.set(0xa0, lamp.position.extend(1.0));
        light.set(0x12c, lamp.color);
        light.set(0x138, [lamp.radius; 3]);
        light.set(0x144, lamp.strength);
        (lamp.fade, light)
    });
    let in_scene = [(1.0, sun)].into_iter().chain(lamps).map(|(fade, light)| {
        let mut in_scene = Memory::new();
        in_scene.set(0, functions());
        in_scene.set(0x10, fade);
        in_scene.set(0xb8, light.address());
        [in_scene, light]
    });
    in_scene.collect()
}

/// Compares the constants for corners and for pixels, first of the material and then of the geometry.
pub fn check_all(
    shader: &Shader,
    ours: &[[Vec<f32>; 2]; 2],
    originals: &[[Vec<f32>; 2]; 2],
) -> Result<(), TestCaseError> {
    for (kind, (ours, original)) in ours.iter().flatten().zip(originals.iter().flatten()).enumerate() {
        for (place, (&ours, &original)) in ours.iter().zip(original).enumerate() {
            let constant = shader.constants.iter().rposition(|&start| start != 0xff && usize::from(start) <= place);
            prop_assert!(is_close(ours, original), "kind {kind}, {constant:?} at {place}: {ours} and {original}");
        }
    }
    Ok(())
}

pub fn vector(range: f32) -> impl Strategy<Value = Vec3> {
    prop::array::uniform3(-range..range).prop_map(Vec3::from)
}

pub fn color() -> impl Strategy<Value = Vec3> {
    prop::array::uniform3(0.0_f32..1.0).prop_map(Vec3::from)
}

pub fn turned() -> impl Strategy<Value = Mat3> {
    (vector(1.0), 0.125_f32..1.0).prop_map(|(axis, w)| Mat3::from_quat(Quat::from_vec4(axis.extend(w)).normalize()))
}

prop_compose! {
    /// A place near the camera. Further away, the numbers are less precise than what the test allows.
    pub fn place()(rotation in turned(), translation in vector(100.0), scale in 0.25_f32..5.0) -> Transform {
        Transform { rotation, translation, scale }
    }
}

prop_compose! {
    pub fn view()(rotation in turned(), position in vector(100.0), near in 1.0_f32..20.0, far in 1e2_f32..1e4) -> View {
        let projection = Mat4::from_cols_array_2d(&[[1.5, 0., 0., 0.], [0., 2., 0., 0.], [0., 0., 1., 1.], [0., 0., -near, 0.]]);
        View { view: Mat4::from_mat3(rotation), projection, position, depths: [near, far] }
    }
}

prop_compose! {
    /// Up to eight lamps, of which effects take the first four.
    pub fn lights()(
        [color, effect_color] in [color(), color()],
        [strength, image_strength] in prop::array::uniform2(0.0_f32..5.0),
        direction in vector(1.0),
        lamps in prop::collection::vec((vector(100.0), color(), prop::array::uniform3(0.125_f32..5.0)), 0..9),
    ) -> Lights {
        let lamps = lamps.into_iter().map(|(position, color, [radius, strength, fade])| {
            Lamp { position, radius: radius * 100.0, color, strength, fade, falloff: [1.0; 3], ..Lamp::default() }
        });
        Lights {
            sun: Sun { direction: direction.normalize_or(Vec3::X), color, effect_color, strength, image_strength, glare: 0.0, fog_power: 1.0, has_shadows: false },
            ambient: Ambient { sides: [[Vec3::ZERO; 2]; 3] },
            lamps: lamps.collect(),
            masks: Vec::new(),
        }
    }
}

/// A place near a camera, the camera, and lights near it.
pub fn scene() -> impl Strategy<Value = (Transform, View, Lights)> {
    (place(), view(), lights()).prop_map(|(place, view, lights)| {
        let place = Transform { translation: view.position + place.translation, ..place };
        let lamps = lights.lamps.iter().map(|lamp| Lamp { position: view.position + lamp.position, ..*lamp }).collect();
        (place, view, Lights { lamps, ..lights })
    })
}
