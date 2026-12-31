//! What shaders for light know about it, compared with the game.

use std::{ffi::c_void, ptr};

use f4_formats::shader::Shader;
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, SIZE, constants, is_close, nothing},
};
use f4_render::{
    View,
    light::{Ambient, Sun, composite, sun},
};
use glam::{Mat3, Mat4, Quat, Vec3};
use proptest::prelude::*;

/// What the final pass and the pass for the sun set, for pixels.
fn original(game: &Game, shader: &Shader, size: [u32; 2], view: &View, sun: &Sun, ambient: &Ambient) -> [Vec<f32>; 2] {
    const TARGETS: usize = 0x1438_4fd30;
    const RATIOS: usize = 0x1438_50cb8;
    const SCENE: usize = 0x1467_21b70;
    const CAMERA: usize = 0x1467_21fc8;
    const IMAGE_SPACE: usize = 0x1467_220e8;
    const GLARE: usize = 0x1467_22d2c;
    const FOG_POWER: usize = 0x1438_c9d78;

    let state = || {
        let mut state = Memory::new();
        let view: [_; 4] = std::array::from_fn(|axis| view.view.col(axis));
        state.set(0x1b70 + 0x720, view);
        state
    };
    let [mut light, mut scene_light, mut scene, mut camera, mut image_space, mut geometry, mut pass] =
        [(); 7].map(|()| Memory::new());
    light.set(0x12c, sun.color);
    light.set(0x144, sun.strength);
    light.set(0x170, sun.direction);
    scene_light.set(0xb8, light.address());
    scene.set(0x1f8, scene_light.address());
    camera.set(0x170, [1.0_f32, 1000.0]);
    image_space.set(0x98, sun.image_strength);
    let functions = [nothing as *const c_void; 80];
    geometry.set(0, functions.as_ptr());
    let lights = [scene_light.address()];
    pass.set(0x18, geometry.address());
    pass.set(0x30, lights.as_ptr());
    pass.set(0x50, 1_u8);
    let objects = [(SCENE, &scene), (CAMERA, &camera), (IMAGE_SPACE, &image_space)];

    // SAFETY: the types of the globals and of `SetDirectionalAmbientColors`, and the two `SetupGeometry` read nothing that
    // is not set. The test holds the game's lock.
    unsafe {
        for (address, object) in objects {
            game.global::<*const Memory>(address).write(&raw const **object);
        }
        game.global::<[u32; 2]>(TARGETS).write(size);
        game.global::<[f32; 2]>(RATIOS).write([1.0; 2]);
        game.global::<f32>(GLARE).write(sun.glare);
        game.global::<f32>(FOG_POWER).write(sun.fog_power);
        let set_ambient: unsafe extern "win64" fn(*const [[Vec3; 2]; 3], *const Vec3, f32) = game.function(0x1427d64e0);
        set_ambient(&raw const ambient.sides, &Vec3::ZERO, 1.0);
        let [_, lit] = constants(game, 0x1428c0780, shader, 0x20201, &mut pass, state());
        let [_, composed] = constants(game, 0x1428770a0, shader, 0x68, &mut pass, state());
        for (address, _) in objects {
            game.global::<*const Memory>(address).write(ptr::null());
        }
        [lit, composed]
    }
}

fn vector(range: f32) -> impl Strategy<Value = Vec3> {
    prop::array::uniform3(-range..range).prop_map(Vec3::from)
}

fn color() -> impl Strategy<Value = Vec3> {
    prop::array::uniform3(0.0_f32..1.0).prop_map(Vec3::from)
}

prop_compose! {
    fn view()(axis in vector(1.0), w in 0.1_f32..1.0, position in vector(1e5)) -> View {
        let view = Mat4::from_mat3(Mat3::from_quat(Quat::from_vec4(axis.extend(w)).normalize()));
        View { view, projection: Mat4::IDENTITY, position }
    }
}

prop_compose! {
    fn light()(
        direction in vector(1.0),
        color in color(),
        [strength, image_strength, glare, fog_power] in prop::array::uniform4(0.0_f32..5.0),
    ) -> Sun {
        Sun { direction: direction.normalize_or(Vec3::X), color, strength, image_strength, glare, fog_power }
    }
}

prop_compose! {
    fn ambient()(sides in prop::array::uniform3(prop::array::uniform2(color()))) -> Ambient {
        Ambient { sides }
    }
}

/// A shader that uses all constants, but some of them. Those that we use do not have the projected direction and the light
/// for characters.
fn shader() -> impl Strategy<Value = Shader<'static>> {
    const AMBIENT: usize = 6;
    const PROJECTED: usize = 4;
    const CHARACTERS: usize = 14;
    // The final pass only sets the sun's color if the shader also has its direction.
    const DIRECTION: usize = 2;
    any::<u32>().prop_map(|unused| {
        let mut constants = [0xff; 32];
        let mut place = 0;
        for (number, constant) in constants[..16].iter_mut().enumerate() {
            let used = unused >> number & 1 == 0 || number == DIRECTION;
            if used && number != PROJECTED && number != CHARACTERS {
                *constant = place;
                place += if number == AMBIENT { 16 } else { 4 };
            }
        }
        Shader { number: 0, input: 0, constants, buffers: [0, 0, (SIZE / 4) as u8, 0], code: &[] }
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(5_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn constants_match(
        shader in shader(), size in prop::array::uniform2(1_u32..5000), view in view(), light in light(), ambient in ambient(),
    ) {
        let originals = original(&game(), &shader, size, &view, &light, &ambient);
        let ours = [sun(&shader, size, &view, &light, &ambient), composite(&shader, size, &view, &light)];
        for (pass, (ours, original)) in ours.iter().zip(originals).enumerate() {
            for (place, (&ours, original)) in ours.iter().zip(original).enumerate() {
                let constant = shader.constants.iter().rposition(|&start| start != 0xff && usize::from(start) <= place);
                prop_assert!(is_close(ours, original), "pass {pass}, {constant:?} at {place}: {ours} and {original}");
            }
        }
    }
}
