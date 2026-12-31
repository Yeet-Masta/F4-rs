//! What shaders know about the camera and the frame, compared with the game.

use std::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicPtr, Ordering},
};

use f4_core::maths::{Frustum, Transform};
use f4_oracle::game::{Game, game};
use f4_render::{
    View,
    frame::{Fog, Frame, HairShine},
};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3, Vec4};
use proptest::prelude::*;

fn vector(size: f32) -> impl Strategy<Value = Vec3> {
    prop::array::uniform3(-size..size).prop_map(Vec3::from)
}

fn rotation() -> impl Strategy<Value = Mat3> {
    (vector(1.0), 0.125_f32..1.0).prop_map(|(axis, w)| Mat3::from_quat(Quat::from_vec4(axis.extend(w)).normalize()))
}

prop_compose! {
    fn view()(
        rotation in rotation(),
        translation in vector(1e5),
        (left, right, top, bottom) in (-2.0_f32..-0.125, 0.125_f32..2.0, 0.125_f32..2.0, -2.0_f32..-0.125),
        (near, far) in (1.0_f32..30.0, 1e3_f32..4e5),
        orthographic: bool,
    ) -> (Transform, Frustum) {
        let frustum = Frustum { left, right, top, bottom, near, far, orthographic };
        (Transform { rotation, translation, scale: 1.0 }, frustum)
    }
}

prop_compose! {
    fn fog()(
        ranges in prop::array::uniform3(prop_oneof![Just(Vec2::ZERO), (1.0_f32..1e4, 1.0_f32..1e4).prop_map(Vec2::from)]),
        colors in prop::array::uniform4((0.0_f32..1.0, 0.0_f32..1.0, 0.0_f32..1.0).prop_map(Vec3::from)),
        [power, limit, high_density] in prop::array::uniform3(0.0_f32..1.0),
    ) -> Fog {
        let [range, near_height, far_height] = ranges;
        let [near_low, near_high, far_low, far_high] = colors;
        Fog { range, near_low, near_high, far_low, far_high, power, limit, high_density, near_height, far_height }
    }
}

prop_compose! {
    fn frame()(
        [now, before] in prop::array::uniform2(view()),
        shift in (-0.01_f32..0.01, -0.01_f32..0.01),
        [scale, power, shift_of_hair] in prop::array::uniform3((0.0_f32..9.0, 0.0_f32..9.0).prop_map(Vec2::from)),
        (wetness, rain) in (0.0_f32..1.0, 0.0_f32..1.0),
        fog in fog(),
    ) -> Frame {
        let view = View::new(&now.0, &now.1);
        Frame {
            view: View { projection: Mat4::from_translation(Vec2::from(shift).extend(0.0)) * view.projection, ..view },
            steady_projection: view.projection,
            previous_view: View::new(&before.0, &before.1),
            first_person_inverse: view.projection.inverse(),
            hair: HairShine { scale, power, shift: shift_of_hair },
            wetness,
            rain,
            fog,
        }
    }
}

/// Where the game's function puts its result.
static MAPPED: AtomicPtr<Vec4> = AtomicPtr::new(ptr::null_mut());

/// Stands for `ID3D11DeviceContext::Map`.
unsafe extern "win64" fn map(_: *mut c_void, _: *mut c_void, _: u32, _: u32, _: u32, result: *mut *mut Vec4) -> i32 {
    // SAFETY: the game passes a place for the address.
    unsafe { *result = MAPPED.load(Ordering::Relaxed) };
    0
}

/// Stands for `ID3D11DeviceContext::Unmap`.
unsafe extern "win64" fn unmap(_: *mut c_void, _: *mut c_void, _: u32) {}

/// What `BSGraphics::Renderer::SetPerFrameConstants` writes.
fn original(game: &Game, frame: &Frame) -> [Vec4; 47] {
    const CONTEXT: usize = 0xb18;
    const STATE: usize = 0xb20;
    const FOG: usize = 0x1465_41f04;
    const IN_FRAME: usize = 0x1465_41f90;
    const SCENE: usize = 0x1467_21b70;
    const HAIR: [usize; 6] = [0x1438c4d60, 0x1438c4d78, 0x1438c4da8, 0x1438c4dc0, 0x1438c4d90, 0x1438c4dd8];

    let mut functions = [ptr::null::<c_void>(); 16];
    functions[14] = map as *const c_void;
    functions[15] = unmap as *const c_void;
    let device = [functions.as_ptr()];

    // The structure's camera data is aligned to 16 bytes.
    let mut state = vec![Vec4::ZERO; 0x250];
    let mut set = |offset: usize, values: &[Vec4]| {
        let place = (0x1b70 + offset) / 16;
        state[place..place + values.len()].copy_from_slice(values);
    };
    let columns = |matrix: Mat4| [matrix.x_axis, matrix.y_axis, matrix.z_axis, matrix.w_axis];
    set(0x6b0, &[frame.view.position.extend(0.0)]);
    set(0x6c0, &[frame.previous_view.position.extend(0.0)]);
    set(0x720, &columns(frame.view.view));
    set(0x760, &columns(frame.view.projection));
    set(0x7a0, &columns(frame.view.combined()));
    set(0x7e0, &columns(frame.steady_projection * frame.view.view));
    set(0x860, &columns(frame.previous_view.combined()));
    // The game has this one ready for the shaders.
    set(0x8a0, &columns(frame.first_person_inverse.transpose()));

    let mut scene = [0.0_f32; 0xc0];
    (scene[0x2f8 / 4], scene[0x2fc / 4]) = (frame.wetness, frame.rain);
    let fog = &frame.fog;
    let fog = [
        fog.range.extend(0.0).extend(0.0),
        fog.near_low.extend(fog.power),
        fog.near_high.extend(fog.limit),
        fog.far_low.extend(fog.high_density),
        fog.far_high.extend(0.0),
        Vec4::from((fog.near_height, fog.far_height)),
    ];
    let hair = &frame.hair;
    let hair = [hair.scale.x, hair.power.x, hair.scale.y, hair.power.y, hair.shift.x, hair.shift.y];

    let mut result = [Vec4::ZERO; 47];
    MAPPED.store(result.as_mut_ptr(), Ordering::Relaxed);
    // SAFETY: the signature of the function, and the addresses and types of all that it reads.
    unsafe {
        let set_constants: unsafe extern "win64" fn(*mut c_void) = game.function(0x141d11160);
        game.thread_local::<*const *const *const c_void>(CONTEXT).write(device.as_ptr());
        game.thread_local::<*const Vec4>(STATE).write(state.as_ptr());
        game.global::<[Vec4; 6]>(FOG).write_unaligned(fog);
        game.global::<bool>(IN_FRAME).write(true);
        game.global::<*const f32>(SCENE).write(scene.as_ptr());
        HAIR.iter().zip(hair).for_each(|(&address, value)| game.global::<f32>(address).write(value));
        set_constants(ptr::null_mut());
        game.global::<*const f32>(SCENE).write(ptr::null());
        game.global::<bool>(IN_FRAME).write(false);
        game.thread_local::<*const c_void>(CONTEXT).write(ptr::null());
        game.thread_local::<*const c_void>(STATE).write(ptr::null());
    }
    result
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(5_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn views_match((camera, frustum) in view()) {
        #[repr(C)]
        struct OriginalFrustum([f32; 6], bool);

        type Axis = *const Vec3;
        type Function = unsafe extern "win64" fn(
            *const c_void, *mut Mat4, *mut Mat4, *mut Mat4, Axis, Axis, Axis, *const OriginalFrustum,
        );
        let Frustum { left, right, top, bottom, near, far, orthographic } = frustum;
        let original = OriginalFrustum([left, right, top, bottom, near, far], orthographic);
        let [forward, up, right] = [camera.rotation.x_axis, camera.rotation.y_axis, camera.rotation.z_axis];
        let [mut turn, mut projection, mut combined] = [Mat4::ZERO; 3];
        let game = game();
        // SAFETY: the signature of `BSGraphics::State::CalculateCameraViewProj`, which does not use its object.
        unsafe {
            let calculate: Function = game.function(0x141d216f0);
            calculate(ptr::null(), &mut turn, &mut projection, &mut combined, &forward, &up, &right, &original);
        }
        // The game's matrices are for rows. In memory that is the same as ours for columns.
        let view = View::new(&camera, &frustum);
        prop_assert_eq!(view.view, turn);
        prop_assert!(view.projection.abs_diff_eq(projection, 1e-5), "{} {}", view.projection, projection);
        prop_assert!(view.combined().abs_diff_eq(combined, 1e-3), "{} {}", view.combined(), combined);
        prop_assert_eq!(view.position, camera.translation);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn frame_constants_match(frame in frame()) {
        let original = original(&game(), &frame);
        let constants = frame.constants();
        prop_assert_eq!(constants.len(), original.len());
        for (place, (ours, original)) in constants.into_iter().zip(original).enumerate() {
            let scale = original.abs().max_element().max(1.0);
            prop_assert!(ours.abs_diff_eq(original, scale * 1e-4), "{place}: {ours} and {original}");
        }
    }
}
