//! What shaders for light know about it, compared with the game.

use std::{ffi::c_void, ptr};

use f4_core::maths::Transform;
use f4_formats::shader::Shader;
use f4_oracle::{
    game::{Game, game},
    shading::{Level, Memory, SIZE, constants, is_close, nothing},
};
use f4_render::{
    View,
    light::{Ambient, Lamp, LampFeatures, LampShape, Sun, composite, lamp, sun},
    shadow_pass::Shadow,
};
use glam::{Mat3, Mat4, Quat, Vec3};
use proptest::prelude::*;

mod sun;

/// What the passes for the sun and for a lamp set for pixels, what the final pass sets, and what is set for the corners of
/// a lamp's volume.
fn original(
    game: &Game,
    shader: &Shader,
    size: [u32; 2],
    view: &View,
    sun: &Sun,
    ambient: &Ambient,
    lamp: &Lamp,
) -> [Vec<f32>; 4] {
    const TARGETS: usize = 0x1438_4fd30;
    const RATIOS: usize = 0x1438_50cb8;
    const SCENE: usize = 0x1467_21b70;
    const CAMERA: usize = 0x1467_21fc8;
    const IMAGE_SPACE: usize = 0x1467_220e8;
    const GLARE: usize = 0x1467_22d2c;
    const FOG_POWER: usize = 0x1438_c9d78;

    let state = || {
        let mut state = Memory::new();
        let axes: [_; 4] = std::array::from_fn(|axis| view.view.col(axis));
        state.set(0x1b70 + 0x720, axes);
        state.set(0x1b70 + 0x7a0, axes);
        state.set(0x1b70 + 0x6b0, view.position);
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
    let [mut lamp_light, mut lamp_scene_light] = [(); 2].map(|()| Memory::new());
    let Lamp { position: translation, rotation, scale, .. } = *lamp;
    lamp_light.set_transform(0x70, &Transform { rotation, translation, scale });
    lamp_light.set(0x12c, lamp.color);
    lamp_light.set(0x138, [lamp.radius; 3]);
    lamp_light.set(0x144, lamp.strength);
    lamp_light.set(0x170, lamp.falloff);
    lamp_scene_light.set(0x10, lamp.fade);
    lamp_scene_light.set(0xb8, lamp_light.address());
    let mut masked = set_shape(game, lamp, &mut lamp_scene_light);
    let picture = Memory::new();
    if masked != 0 {
        lamp_scene_light.set(0x158, picture.address());
    }
    let shadows = lamp.shadow.map(|shadow| set_shadow(game, lamp, shadow, view.position, &mut lamp_scene_light));
    let functions = [nothing as *const c_void; 80];
    geometry.set(0, functions.as_ptr());
    let lights = [scene_light.address()];
    let lamps = [lamp_scene_light.address()];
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
        pass.set(0x48, 0x20201_u32);
        let [_, lit] = constants(game, (0x1428c0780, Level::Geometry), shader, 0x20201, &pass, state());
        pass.set(0x48, 0x68_u32);
        let [_, composed] = constants(game, (0x1428770a0, Level::Geometry), shader, 0x68, &pass, state());
        pass.set(0x30, lamps.as_ptr());
        masked |= match (lamp.shape, &shadows) {
            (LampShape::Cone { .. }, None) => 0x400,
            (_, None) => 4,
            (LampShape::Cone { .. }, _) => 0x20_0020,
            (LampShape::HalfBall, _) => 0x20_0010,
            _ => 0x20_0008,
        };
        let technique = masked;
        pass.set(0x48, technique);
        let [lamp_volume, lamp_lit] =
            constants(game, (0x1428c0780, Level::Geometry), shader, technique, &pass, state());
        for (address, _) in objects {
            game.global::<*const Memory>(address).write(ptr::null());
        }
        [lit, lamp_lit, composed, lamp_volume]
    }
}

/// Gives the game's object the shape of a lamp and its picture. Returns the bit of the shader for the picture.
fn set_shape(game: &Game, lamp: &Lamp, scene_light: &mut Memory) -> u32 {
    /// The methods of lights, of which only `GetProjection` is called.
    static METHODS: [usize; 5] = [0, 0, 0, 0, 0x1428_5f1e0];
    let shape = match lamp.shape {
        LampShape::Ball => 2_u32,
        LampShape::HalfBall => 3,
        LampShape::Box { middle, half_size, rotation } => {
            scene_light.set_transform(0x60, &Transform { rotation, ..Transform::IDENTITY });
            scene_light.set(0xa0, [middle, half_size]);
            5
        }
        LampShape::Cone { angle, power } => {
            scene_light.set(0xa0, [power, (angle * 0.5).cos()]);
            6
        }
    };
    scene_light.set(0x180, shape);
    if lamp.mask.is_none() {
        return 0;
    }
    let mut camera = Memory::new();
    // No other limits for how near it sees, and what it sees without a cone.
    camera.set(0x180, 1e9_f32);
    camera.set(0x160, [-1.0_f32, 1.0, 1.0, -1.0, 0.0, 1.0]);
    camera.set(0x178, true);
    scene_light.set(0x150, camera.address());
    // SAFETY: the types of the two functions, and the objects have all that they read. This has no other method.
    unsafe {
        let light = ptr::from_mut(&mut *scene_light);
        if let LampShape::Cone { angle, .. } = lamp.shape {
            camera.set(0x178, false);
            let see: unsafe extern "win64" fn(*mut Memory, f32, f32, *mut Memory, f32, f32) =
                game.function(0x1428_5c570);
            see(light, angle, angle, &raw mut *camera, 1.0, 256.0);
        }
        let project: unsafe extern "win64" fn(*mut Memory) = game.function(0x1428_5d000);
        project(light);
        scene_light.set(0, METHODS.as_ptr());
    }
    0x1000
}

/// Gives the game's object what `BSShadowLight::RenderShadowMap` leaves there for the shadows of a lamp. The result must
/// live as long as that object is used.
fn set_shadow(game: &Game, lamp: &Lamp, shadow: Shadow, from: Vec3, scene_light: &mut Memory) -> Box<Memory> {
    static METHODS: [usize; 5] = [0, 0, 0, 0, 0x1428_ca050];
    const DEPTH_TARGETS: usize = 0x1438_509b0;
    const TARGET: usize = 6;
    const SIZE: u32 = 2048;
    const BIAS_SCALES: [usize; 2] = [0x1467_333e0, 0x1438_cb3ec];
    const REACH_SQUARED: usize = 0x1467_333d8;
    let mut camera = Memory::new();
    camera.set(0x180, 1e9_f32);
    camera.set_transform(0x70, &Transform { rotation: lamp.rotation, translation: lamp.position, scale: 1.0 });
    camera.set(0x160, [-1.0_f32, 1.0, 1.0, -1.0, 0.0, 1.0]);
    camera.set(0x178, true);
    let mut map = Memory::new();
    let size = lamp.shadow_size(from);
    map.set(0x50, TARGET as u32);
    map.set(0xd0, [0, size, size, 0]);
    scene_light.set(0, METHODS.as_ptr());
    scene_light.set(0x177, !shadow.never_fades);
    scene_light.set(0x198, map.address());
    scene_light.set(0x1d0, shadow.bias);
    let light = ptr::from_mut(&mut *scene_light);
    // SAFETY: the types of the two functions and of the globals, and the objects have all that they read.
    unsafe {
        game.global::<[u32; 2]>(DEPTH_TARGETS + TARGET * 0x18).write([SIZE; 2]);
        for scale in BIAS_SCALES {
            game.global::<f32>(scale).write(1.0);
        }
        // `fShadowDistance` has this value if no file changes it.
        game.global::<f32>(REACH_SQUARED).write(3000.0 * 3000.0);
        let is_round = !matches!(lamp.shape, LampShape::Cone { .. });
        if let LampShape::Cone { angle, .. } = lamp.shape {
            camera.set(0x178, false);
            let see: unsafe extern "win64" fn(*mut Memory, f32, f32, *mut Memory, f32, f32) =
                game.function(0x1428_5c570);
            see(light, angle, angle, &raw mut *camera, shadow.near, lamp.radius);
        }
        let mut frustum = Memory::new();
        let [mut left_to_bottom, depths]: [[f32; 4]; 2] = [camera.get(0x160), camera.get(0x170)];
        if !is_round {
            // Only the part of the image that the lamp uses is what it sees.
            let [left, right, top, bottom] = left_to_bottom;
            let more = SIZE as f32 / size as f32;
            left_to_bottom = [left, left + more * (right - left), bottom + more * (top - bottom), bottom];
        }
        frustum.set(0, left_to_bottom);
        frustum.set(0x10, [depths[0], depths[1]]);
        frustum.set(0x18, is_round);
        let project: unsafe extern "win64" fn(*mut Memory, *mut Memory, *const Memory, *const Memory, bool) =
            game.function(0x1428_5c740);
        project(light, &raw mut *map, &raw const *camera, &raw const *frustum, is_round);
    }
    map
}

fn vector(range: f32) -> impl Strategy<Value = Vec3> {
    prop::array::uniform3(-range..range).prop_map(Vec3::from)
}

fn color() -> impl Strategy<Value = Vec3> {
    prop::array::uniform3(0.0_f32..1.0).prop_map(Vec3::from)
}

prop_compose! {
    fn view()(axis in vector(1.0), w in 0.125_f32..1.0, position in vector(1e5)) -> View {
        let view = Mat4::from_mat3(Mat3::from_quat(Quat::from_vec4(axis.extend(w)).normalize()));
        View { view, projection: Mat4::IDENTITY, position, depths: [1.0, 100.0] }
    }
}

prop_compose! {
    fn light()(
        direction in vector(1.0),
        color in color(),
        [strength, image_strength, glare, fog_power] in prop::array::uniform4(0.0_f32..5.0),
    ) -> Sun {
        Sun { direction: direction.normalize_or(Vec3::X), color, effect_color: Vec3::ZERO, strength, image_strength, glare, fog_power, has_shadows: false }
    }
}

prop_compose! {
    fn lamp_at()(
        // From the camera. Further away, the numbers are less precise than what the test allows.
        position in vector(100.0),
        color in color(),
        [radius, strength, fade] in prop::array::uniform3(0.0_f32..5.0),
        falloff in prop::array::uniform3(0.0_f32..3.0),
        rotation in turn(),
        scale in 0.125_f32..2.0,
        shape in lamp_shape(),
        mask in prop::option::of(Just(0)),
        shadow in prop::option::of((1.0_f32..8.0, 0.0_f32..5.0, any::<bool>())),
    ) -> Lamp {
        let radius = 10.0 + radius * 500.0;
        let features = LampFeatures::empty();
        let shadow = shadow.map(|(near, bias, never_fades)| Shadow { near, bias, never_fades });
        Lamp { position, rotation, scale, radius, color, strength, fade, falloff, shape, features, mask, shadow, ..Lamp::default() }
    }
}

fn turn() -> impl Strategy<Value = Mat3> {
    (vector(1.0), 0.125_f32..1.0).prop_map(|(axis, w)| Mat3::from_quat(Quat::from_vec4(axis.extend(w)).normalize()))
}

fn lamp_shape() -> impl Strategy<Value = LampShape> {
    let sizes = prop::array::uniform3(1.0_f32..200.0).prop_map(Vec3::from);
    let boxes = (vector(100.0), sizes, turn());
    prop_oneof![
        Just(LampShape::Ball),
        Just(LampShape::HalfBall),
        boxes.prop_map(|(middle, half_size, rotation)| LampShape::Box { middle, half_size, rotation }),
        // Near half of all directions, where cones have no end, the numbers are less precise than what the test allows.
        (prop_oneof![0.0_f32..170.0, 190.0_f32..359.0], 1.0_f32..5.0)
            .prop_map(|(angle, power)| LampShape::Cone { angle: angle.to_radians(), power }),
    ]
}

/// The corners of the cube around a lamp, in the numbers of the game's own shape for it.
fn corners(lamp: &Lamp) -> impl Iterator<Item = (Vec3, Vec3)> {
    let shape = lamp.shape;
    let radius = lamp.radius;
    (0..8).map(move |number| {
        let corner = Vec3::from([1, 2, 4].map(|side| if number & side == 0 { -1.0 } else { 1.0 }));
        let along = (corner.x + 1.0) / 2.0;
        let theirs = match shape {
            LampShape::Ball | LampShape::Box { .. } => corner,
            LampShape::HalfBall => Vec3 { x: along, ..corner },
            // As `ShadowSceneNode::AddLight` computes the numbers for `BSShaderUtil::GenerateCone`.
            LampShape::Cone { angle, .. } => {
                let side = (angle / 2.0).max(1_f32.to_radians()).min(160_f32.to_radians()).tan();
                let width = (side * side * 2.0).sqrt() * 1.22077 * if along == 0.0 { 1.0 } else { radius };
                Vec3::new(along * radius, corner.y * width, corner.z * width)
            }
        };
        (corner, theirs)
    })
}

prop_compose! {
    fn ambient()(sides in prop::array::uniform3(prop::array::uniform2(color()))) -> Ambient {
        Ambient { sides }
    }
}

/// The constant with where a picture in front of a lamp is.
const MASK: usize = 9;
/// The constant with how far away from its shadow a surface is taken to be.
const BIAS: usize = 10;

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
                place += if matches!(number, AMBIENT | MASK) { 16 } else { 4 };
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
        shader in shader(), size in prop::array::uniform2(1_u32..5000), view in view(),
        light in light(), ambient in ambient(), lamp_at in lamp_at(),
    ) {
        // All of the game's shaders for shadows know what the lamp sees, and the game counts on that.
        let shadow = lamp_at.shadow.filter(|_| shader.constants[MASK] != 0xff);
        let lamp_at = Lamp { shadow, ..lamp_at };
        // The game subtracts large numbers for pictures in front of lamps, and loses digits then.
        let nearer = if lamp_at.mask.is_some() || lamp_at.shadow.is_some() { 1e-3 } else { 1.0 };
        let view = View { position: view.position * nearer, ..view };
        let shape = match lamp_at.shape {
            LampShape::Box { middle, half_size, rotation } => {
                LampShape::Box { middle: view.position + middle, half_size, rotation }
            }
            other => other,
        };
        let lamp_at = Lamp { position: view.position + lamp_at.position, shape, ..lamp_at };
        let [originals @ .., volume] = original(&game(), &shader, size, &view, &light, &ambient, &lamp_at);
        let ours = [
            sun(&shader, size, &view, &light, &ambient),
            lamp(&shader, size, &view, &lamp_at),
            composite(&shader, size, &view, &light),
        ];
        for (pass, (ours, original)) in ours.iter().zip(originals).enumerate() {
            for (place, (&ours, original)) in ours.iter().zip(original).enumerate() {
                let constant = shader.constants.iter().rposition(|&start| start != 0xff && usize::from(start) <= place);
                // Shaders for lamps do not read the second number of the bias.
                let start = constant.map_or(0, |constant| usize::from(shader.constants[constant]));
                if constant == Some(BIAS) && place == start + 1 {
                    continue;
                }
                let is_equal = is_close(ours, original) || constant == Some(MASK) && (ours - original).abs() < 5e-3;
                prop_assert!(is_equal, "pass {pass}, {constant:?} at {place}: {ours} and {original}");
            }
        }

        // The place of the lamp's volume is the first constant.
        let start = shader.constants[0];
        if start != 0xff {
            let theirs = Mat4::from_cols_slice(&volume[start.into()..][..16]).transpose();
            let ours = view.combined() * lamp_at.reach(view.position);
            for (corner, theirs_corner) in corners(&lamp_at) {
                let [ours, theirs] = [ours.project_point3(corner), theirs.project_point3(theirs_corner)];
                let limit = theirs.length().max(1.0) * 1e-3;
                prop_assert!(ours.abs_diff_eq(theirs, limit), "{corner}: {ours} and {theirs}");
            }
        }
    }
}
