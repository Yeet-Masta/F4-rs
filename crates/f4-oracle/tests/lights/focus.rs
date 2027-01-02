//! What the shader for sharper shadows of the sun knows, compared with the game.

use f4_core::maths::{Frustum, Sphere};
use f4_oracle::shading::NOTHING;
use f4_render::light::{focus::Focus, sharper_shadow};

use super::*;

/// How many pixels wide the images are.
const IMAGE: u32 = 2048;
/// The shader for sharper shadows.
const SHADER: u32 = 0x25_0202;

/// What `BSShadowFrustumLight::UpdateCameraFocused` and the pass after it set: for the corners of the box that gets
/// darker, and for pixels.
fn original(game: &Game, shader: &Shader, view: &View, rotation: Mat3, thing: Sphere, place: Vec3) -> [Vec<f32>; 2] {
    const TARGET: usize = 6;
    const IMAGE_SIZE: usize = 0x1438_509b0 + TARGET * 0x18;
    const DISTANCE: usize = 0x1467_333dc;
    const BIAS_SCALE: usize = 0x1467_333e0;
    const ACCUMULATOR: usize = 0x1467_21ab0;
    const CAMERA: usize = 0x1467_21fc8;
    static METHODS: [usize; 5] = [0, 0, 0, 0, 0x1428_ca050];
    let [mut sun, mut light, mut focus] = [(); 3].map(|()| Memory::new());
    let [mut eye, mut accumulator, mut geometry, mut pass] = [(); 4].map(|()| Memory::new());
    let [mut thing_in_game, mut camera, mut map, mut maps_of_sun, list] = [(); 5].map(|()| Memory::new());
    let [near, far] = view.depths;
    light.set_transform(0x70, &Transform::IDENTITY);
    sun.set(0xb8, light.address());
    sun.set(0x190, 2_u32);
    maps_of_sun.set(0x50, TARGET as u32);
    sun.set(0x198, maps_of_sun.address());
    eye.set(0x160, [-0.5_f32, 0.5, 0.5, -0.5, near, far]);
    eye.set(0xa0, view.position);
    accumulator.set(0x10, eye.address());
    thing_in_game.set(0xa0, place);
    thing_in_game.set(0xb0, thing.center.extend(thing.radius).to_array());
    // SAFETY: the signature of the constructor of `NiCamera`, which makes all of the object.
    unsafe { game.function::<unsafe extern "win64" fn(*mut Memory) -> usize>(0x1_41ba_c3f0)(&raw mut *camera) };
    // No other limits for how near it sees.
    camera.set(0x180, 1e9_f32);
    map.set(0x40, [camera.address(), list.address()]);
    focus.set(0, METHODS.as_ptr());
    // A box, which it stays.
    focus.set(0x180, 5_u32);
    focus.set(0x198, map.address());
    focus.set(0x208, thing_in_game.address());
    let functions = [nothing as *const c_void; 80];
    geometry.set(0, functions.as_ptr());
    let lights = [sun.address(), focus.address()];
    pass.set(0x18, geometry.address());
    pass.set(0x30, lights.as_ptr());
    pass.set(0x48, SHADER);
    pass.set(0x50, 2_u8);
    let mut state = Memory::new();
    let axes: [_; 4] = std::array::from_fn(|axis| view.view.col(axis));
    state.set(0x1b70 + 0x720, axes);
    state.set(0x1b70 + 0x7a0, axes);
    state.set(0x1b70 + 0x6b0, view.position);
    let objects = [(ACCUMULATOR, &accumulator), (CAMERA, &eye)];
    // SAFETY: the types of the globals and of the functions, and the objects have all that they read. The test holds the
    // game's lock.
    unsafe {
        game.global::<[u32; 2]>(IMAGE_SIZE).write([IMAGE; 2]);
        game.global::<f32>(DISTANCE).write(3000.0);
        game.global::<f32>(BIAS_SCALE).write(1.0);
        let update: unsafe extern "win64" fn(*mut Memory, *const Vec3, *const Vec3, *const Memory) =
            game.function(0x1428_d9820);
        update(&raw mut *focus, &rotation.x_axis, &rotation.y_axis, &raw const *eye);
        map.set(0x50, TARGET as u32);
        // As `BSShadowLight::RenderShadowMap` ends the work on an image.
        let [left, right, top, bottom, near, far]: [f32; 6] = camera.get(0x160);
        let [_, size, ..] = map.get::<[u32; 4]>(0xd0);
        let more = IMAGE as f32 / size as f32;
        let mut frustum = Memory::new();
        frustum.set(0, [left, left + more * (right - left), bottom + more * (top - bottom), bottom, near, far]);
        frustum.set(0x18, true);
        let project: unsafe extern "win64" fn(*const Memory, *mut Memory, *const Memory, *const Memory, bool) =
            game.function(0x1428_5c740);
        project(&raw const *focus, &raw mut *map, &raw const *camera, &raw const *frustum, false);
        for (address, object) in objects {
            game.global::<*const Memory>(address).write(&raw const **object);
        }
        let set = constants(game, (0x1428_c0780, Level::Geometry), shader, SHADER, &pass, state);
        for (address, _) in objects {
            game.global::<*const Memory>(address).write(ptr::null());
        }
        set
    }
}

/// A shader that uses what that for sharper shadows does.
fn shader() -> Shader<'static> {
    let mut constants = [0xff; 32];
    for (constant, place) in [(0, 0), (9, 44), (10, 80), (11, 84), (12, 96), (15, 108)] {
        constants[constant] = place;
    }
    Shader { number: SHADER, input: 0, constants, buffers: [0, 0, (SIZE / 4) as u8, 0], code: &[] }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn sharper_shadows_know_the_same(
        view in view(), rotation in turn(), from_eye in vector(900.0), beside in vector(50.0), radius in 20.0_f32..300.0,
    ) {
        // The game subtracts large numbers, and loses digits then.
        let position = view.position * 1e-2;
        let frustum = Frustum { left: -0.5, right: 0.5, top: 0.5, bottom: -0.5, near: 5.0, far: 1e4, orthographic: false };
        let view = View { position, depths: [frustum.near, frustum.far], ..view };
        let (place, shader) = (position + from_eye, shader());
        let thing = Sphere { center: place + beside, radius };
        let focus = Focus::new(rotation, thing, place, position, IMAGE);
        let [corners, pixels] = original(&game(), &shader, &view, rotation, thing, place);

        let ours = sharper_shadow(&shader, [1280, 720], &view, &focus);
        let of_shadows = ours.iter().zip(&pixels).enumerate().skip(44).take(53);
        // The shader does not read the bias, which the game sets.
        let set = of_shadows.filter(|(place, (_, theirs))| **theirs != NOTHING && *place != 80);
        let set: Vec<_> = set.collect();
        prop_assert!(set.len() >= 12 + 2 + 4 + 1, "{}", set.len());
        let size = focus.image.size[0] as f32;
        for (number, (ours, theirs)) in set {
            // Both may cut the size of the image to another pixel.
            let limit = if number < 56 { 2e-3 + 2.0 / size } else { theirs.abs() * 1e-5 + 1e-3 };
            prop_assert!((ours - theirs).abs() < limit, "{number}: {ours} {theirs}");
        }

        let theirs = Mat4::from_cols_slice(&corners[..16]).transpose();
        let ours = view.combined() * Lamp { shape: focus.area, ..Lamp::default() }.reach(view.position);
        prop_assert!(ours.abs_diff_eq(theirs, 1e-2), "{ours} {theirs}");
    }
}
