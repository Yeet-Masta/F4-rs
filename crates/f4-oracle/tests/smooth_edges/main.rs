//! Smooth edges, compared with the game.

mod bending;
mod blurred;
mod card;
mod scene;
mod smoothed;
mod unsharp;

use std::{ffi::c_void, ptr};

use f4_core::maths::{Frustum, Transform};
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, is_close},
};
use f4_render::{
    Frame, View,
    finish_pass::smooth::{self, History, Sharpness, Smoothing},
    frame::Fog,
};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3, Vec4Swizzles};
use proptest::prelude::*;
use unsharp::set_texture;

/// `BSGraphics::gState`, with the picture in which the camera shakes, how far, and the size of the screen.
const STATE: usize = 0x1465_41ef0;
/// Where the game has the sizes of its images. Each has 0x20 bytes.
const IMAGES: usize = 0x1438_4fd30;
/// Which part of them it draws into.
const PARTS: usize = 0x1438_50cb8;

fn same<const N: usize>(ours: [f32; N], original: &[f32]) -> bool {
    ours.iter().zip(original).all(|(&ours, &original)| is_close(ours, original))
}

fn size() -> impl Strategy<Value = [u32; 2]> {
    [16_u32..4000, 16_u32..4000]
}

/// A place and direction of a camera, and what it sees.
fn camera() -> impl Strategy<Value = (Transform, Frustum)> {
    let part = || -1.0_f32..1.0;
    let rotation = ([part(), part(), part()], 0.125_f32..1.0)
        .prop_map(|(axis, w)| Mat3::from_quat(Quat::from_vec4(Vec3::from(axis).extend(w)).normalize()));
    let place = [-64.0_f32..64.0, -64.0_f32..64.0, -64.0_f32..64.0].prop_map(|place| Vec3::from(place) * 1024.0);
    let sides = (0.25_f32..2.0, 0.25_f32..2.0, 1.0_f32..32.0, 1000.0_f32..400_000.0);
    (rotation, place, sides).prop_map(|(rotation, translation, (width, height, near, far))| {
        let (left, right, top, bottom) = (-width, width, height, -height);
        let frustum = Frustum { left, right, top, bottom, near, far, orthographic: false };
        (Transform { rotation, translation, scale: 1.0 }, frustum)
    })
}

/// Lets the game choose the next place of the camera in a pixel, in its own state.
///
/// # Safety
///
/// `state` must be a `BSGraphics::State`, as far as the function reads it.
unsafe fn shake(game: &Game, state: *mut c_void) {
    const UPDATE_TEMPORAL_DATA: usize = 0x141d_22a10;
    // SAFETY: the signature of the function, and the caller vouches for the state.
    unsafe { game.function::<unsafe extern "win64" fn(*mut c_void)>(UPDATE_TEMPORAL_DATA)(state) };
}

/// A `BSGraphics::State` for smooth edges over time.
fn state([width, height]: [u32; 2]) -> Box<Memory> {
    let mut state = Memory::new();
    state.set(0x78, [width, height]);
    state.set(0xa8, 1_u32);
    state
}

proptest! {
    #[test]
    #[ignore = "needs the game's executable"]
    fn cameras_shake_in_the_same_places(size in size()) {
        let game = game();
        let mut state = state(size);
        for picture in 1..20 {
            // SAFETY: the object has all that the function reads.
            unsafe { shake(&game, (&raw mut *state).cast()) };
            // The places are parts of a pixel, and there are up to 4,000 of these.
            let original = Vec2::from(state.get::<[f32; 2]>(4));
            let pixels = Vec2::from(size.map(|pixels| pixels as f32));
            prop_assert!((smooth::shift(picture, size) * pixels).abs_diff_eq(original * pixels, 1e-6), "{picture}");
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn cameras_are_remembered_the_same(cameras in prop::collection::vec(camera(), 2..12), size in size()) {
        const BUILD: usize = 0x141d_22bd0;
        const REMEMBER: usize = 0x141d_23130;
        /// How the camera turns and sees, with and without the shaking, and as it was before.
        const PROJECTION: usize = 0x90;
        const STEADY: usize = 0x150;
        const LAST: usize = 0x190;
        const PLACE: usize = 0x210;
        const LAST_PLACE: usize = 0x228;
        let game = game();
        let (mut state, mut data) = (state(size), Memory::new());
        let mut history = History::default();
        for (number, (transform, frustum)) in cameras.iter().enumerate() {
            let &Frustum { left, right, top, bottom, near, far, .. } = frustum;
            let mut camera = Memory::new();
            camera.set_transform(0x70, transform);
            camera.set(0x160, [left, right, top, bottom, near, far]);
            // SAFETY: the signatures of `BuildCameraStateData` and `UpdatePreviousFrameCameraData`, and the objects have
            // all that they read. The globals are two numbers.
            unsafe {
                game.global::<[f32; 2]>(PARTS).write([1.0; 2]);
                shake(&game, (&raw mut *state).cast());
                type Build = unsafe extern "win64" fn(*mut Memory, *mut Memory, *const Memory, bool);
                game.function::<Build>(BUILD)(&raw mut *state, &raw mut *data, &raw const *camera, true);
                type Remember = unsafe extern "win64" fn(*mut Memory, *mut Memory);
                game.function::<Remember>(REMEMBER)(&raw mut *state, &raw mut *data);
            }
            let still = Frame::still(&View::new(transform, frustum), Fog::default());
            let frame = history.begin(&still, size, Smoothing::OverTime);
            // The game's matrices are for rows. In memory that is the same as ours for columns.
            let matrix = |offset: usize| Mat4::from_cols_array(&data.get(offset));
            let is_same = |ours: Mat4, offset| {
                let original = matrix(offset);
                let scale = original.to_cols_array().into_iter().fold(1.0, |most: f32, part| most.max(part.abs()));
                ours.abs_diff_eq(original, scale * 1e-6)
            };
            // A shift of a thousandth would get lost in the tolerance of the whole matrix.
            let shift = |projection: Mat4| projection.z_axis.xy();
            prop_assert!(shift(frame.view.projection).abs_diff_eq(shift(matrix(PROJECTION)), 1e-7), "{number}");
            prop_assert!(is_same(frame.view.projection, PROJECTION), "{number}");
            prop_assert!(is_same(frame.steady_projection * frame.view.view, STEADY), "{number}");
            prop_assert_eq!(frame.view.position, Vec3::from(data.get::<[f32; 3]>(PLACE)));
            if number > 0 {
                prop_assert!(is_same(frame.previous_view.combined(), LAST), "{number}");
                prop_assert_eq!(frame.previous_view.position, Vec3::from(data.get::<[f32; 3]>(LAST_PLACE)));
            }
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn edges_get_smooth_over_time_the_same(seed: u32, size in size(), picture in 0_u32..8, mask in 0_u32..6, is_cut: bool) {
        const UPDATE: usize = 0x1428_742e0;
        const MASK: usize = 0x1467_32944;
        const IS_CUT: usize = 0x1438_c9bc0;
        const SHARPNESS: usize = 0x1438_c9bc4;
        let game = game();
        let mut sharpness: Sharpness = game.settings(seed);
        // Above 2, the pixels around have no part in the color, and the original may divide by zero.
        sharpness.kernel = sharpness.kernel.abs() % 1.5;
        let Sharpness { kernel, fast, still, sharpen, overlay } = sharpness;
        let shift = smooth::shift(picture, size);

        let mut values = [[[UNSET; 4]; 8]; 8];
        let parameters = values.each_mut().map(|values| {
            let mut parameter = Memory::new();
            parameter.set(0x40, values.as_mut_ptr());
            parameter
        });
        let addresses = parameters.each_ref().map(|parameter| parameter.address());
        let mut image = Memory::new();
        image.set(0x10, 1_i32);
        let images = [image.address(); 7];
        let mut this = Memory::new();
        this.set(0x30, addresses.as_ptr());
        this.set(0x48, images.as_ptr());
        this.set(0xb0, [0.1_f32, 0.1, 1.0, 1.0]);
        let parity = picture % 2;
        // SAFETY: the signature of `ImageSpaceEffectTemporalAA::UpdateParams`, and the object has the lists that it uses.
        // The globals have these types.
        let values = unsafe {
            game.global::<[u32; 2]>(IMAGES + 0x20).write(size);
            game.global::<[f32; 2]>(PARTS).write([1.0; 2]);
            game.global::<[f32; 2]>(STATE + 4).write(shift.to_array());
            game.global::<u32>(STATE + 0xc).write(parity);
            game.global::<u32>(MASK).write(mask);
            game.global::<bool>(IS_CUT).write(is_cut);
            game.global::<[f32; 5]>(SHARPNESS).write([kernel, fast, still, sharpen, overlay]);
            let update: unsafe extern "win64" fn(*const Memory, *const c_void) -> bool = game.function(UPDATE);
            update(&raw const *this, ptr::null());
            game.global::<[f32; 3]>(STATE + 4).write([0.0; 3]);
            game.global::<u32>(MASK).write(0);
            game.global::<bool>(IS_CUT).write(false);
            (&raw const values).read_volatile()
        };
        // Each two of the eight have the same shader, and take turns with the images for the next picture.
        let pair = match mask {
            _ if is_cut => 2,
            1 | 2 => 1,
            3 | 4 => 2,
            _ => 0,
        };
        let used = values.iter().position(|values| values[0] != [UNSET; 4]);
        prop_assert_eq!(used, Some(pair * 2 + parity as usize));
        let original = values[pair * 2 + parity as usize];
        let ours = smooth::over_time(size, shift, &sharpness);
        for (index, (ours, original)) in ours.into_iter().zip(original).enumerate() {
            // No shader reads the first two of the last, see `shaders_read_what_they_get`.
            let first = if index == 5 { 2 } else { 0 };
            let is_same = ours[first..].iter().zip(&original[first..]).all(|(&ours, &original)| is_close(ours, original));
            prop_assert!(is_same, "{index}: {ours:?} is not {original:?}");
        }
        prop_assert_eq!(original[6], [UNSET; 4]);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn edges_get_smooth_alone_the_same(size in size()) {
        const RENDER: usize = 0x1428_04b10;
        /// `ImageSpaceTexture::SetFilterMode`, `ImageSpaceEffect::SetTexture` and `BSImagespaceShader::Render`.
        const SET_FILTER: usize = 0x1428_cdab0;
        const SET_TEXTURE: usize = 0x1428_cf2d0;
        const RENDER_SHADER: usize = 0x1428_c8b30;
        let mut values = [[UNSET; 4]; 8];
        let images = [0_usize; 4];
        let mut this = Memory::new();
        this.set(0x48, images.as_ptr());
        this.set(0x128 + 0x40, values.as_mut_ptr());
        let mut game = game();
        let nothing = nothing as *const c_void;
        // SAFETY: the signature of the function, and the object has the list and the numbers that it uses. The size of the
        // screen are two numbers. The stand-in takes as many arguments as it gets, and nobody uses a result of these.
        unsafe {
            game.replace(SET_FILTER, nothing);
            game.replace(SET_TEXTURE, set_texture as *const c_void);
            game.replace(RENDER_SHADER, nothing);
            game.global::<[u32; 2]>(STATE + 0x78).write(size);
            game.function::<unsafe extern "win64" fn(*mut Memory, *const c_void)>(RENDER)(&raw mut *this, ptr::null());
            game.global::<[u32; 2]>(STATE + 0x78).write([0; 2]);
        }
        // SAFETY: the numbers are still there, and the game has written them behind the back of the compiler.
        let values = unsafe { (&raw const values).read_volatile() };
        for (index, (ours, original)) in smooth::alone(size).into_iter().zip(values).enumerate() {
            prop_assert!(same(ours, &original), "{index}: {ours:?} is not {original:?}");
        }
        prop_assert_eq!(values[4], [UNSET; 4]);
    }
}

/// What a constant has that nobody sets.
const UNSET: f32 = 12_345.0;

/// Stands for functions without a result.
extern "win64" fn nothing() {}

#[test]
#[ignore = "needs the game's executable"]
fn settings_are_those_of_the_game() {
    let _: Sharpness = game().settings(0);
}
