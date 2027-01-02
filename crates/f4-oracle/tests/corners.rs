//! Dark corners, flares of a lens, and what lies over the whole picture, compared with the game.

use std::{ffi::c_void, ptr, sync::Mutex};

use f4_core::maths::{Frustum, Transform};
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, is_close},
};
use f4_render::{
    View,
    finish_pass::corners::{self, CornerLook},
};
use proptest::prelude::*;

/// Constants for a shader, with four numbers each.
type Constants = [[f32; 4]; 32];

/// What a constant has that nobody sets.
const UNSET: f32 = 12_345.0;

/// Where the game has the camera that it draws with.
const CAMERA: usize = 0x1467_21ae0;
/// Where it has the sizes of its images. Each has 0x20 bytes.
const IMAGES: usize = 0x1438_4fd30;
/// Which part of them it draws into.
const PARTS: usize = 0x1438_50cb8;

fn same<const N: usize>(ours: [f32; N], original: &[f32]) -> bool {
    ours.iter().zip(original).all(|(&ours, &original)| is_close(ours, original))
}

fn size() -> impl Strategy<Value = [u32; 2]> {
    [16_u32..4000, 16_u32..4000]
}

fn frustum() -> impl Strategy<Value = Frustum> {
    (0.25_f32..2.0, 0.25_f32..2.0, -0.125_f32..0.125, 1.0_f32..32.0, 1000.0_f32..400_000.0).prop_map(
        |(width, height, aside, near, far)| Frustum {
            left: aside - width,
            right: aside + width,
            top: height,
            bottom: -height,
            near,
            far,
            orthographic: false,
        },
    )
}

/// A `NiCamera`.
fn camera(transform: &Transform, frustum: &Frustum) -> Box<Memory> {
    let &Frustum { left, right, top, bottom, near, far, .. } = frustum;
    let mut camera = Memory::new();
    camera.set_transform(0x70, transform);
    camera.set(0x160, [left, right, top, bottom, near, far]);
    camera.set(0x184, [0.0_f32, 1.0, 1.0, 0.0]);
    camera
}

/// Which pass of an effect the game runs.
static PASSES: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// Stands for `ImageSpaceEffect::ApplyEffectTextures`.
extern "win64" fn next_pass(_: *const c_void, pass: u32) {
    PASSES.lock().unwrap().push(pass);
}

/// Stands for functions without a result.
extern "win64" fn nothing() {}

proptest! {
    #[test]
    #[ignore = "needs the game's executable"]
    fn corners_are_as_dark(
        size in size(), frustum in frustum(), radius in 1.0_f32..500.0, bias in 0.0_f32..4.0, strength in 0.0_f32..16.0,
        is_second: bool,
    ) {
        /// `UpdateParams` and `Render` of `ImageSpaceEffectScalableAmbientObscuranceCS`.
        const UPDATE: usize = 0x1428_6c140;
        const LOOK: usize = 0x1467_32934;
        const LEVELS: usize = 0x1467_32e48;
        let camera = camera(&Transform::IDENTITY, &frustum);
        let passes: [Box<Memory>; 10] = [(); 10].map(|()| Memory::new());
        let addresses = passes.each_ref().map(|pass| pass.address());
        let mut this = Memory::new();
        this.set(0x30, addresses.as_ptr());
        this.set(0x110, i32::from(is_second));
        this.set(0x118, [1.0_f32; 2]);
        let game = game();
        // SAFETY: the signature of the function, whose object has the lists that it uses. The globals have these types.
        unsafe {
            game.global::<usize>(CAMERA).write(camera.address());
            game.global::<[u32; 2]>(IMAGES + 0x20).write(size);
            game.global::<[f32; 2]>(PARTS).write([1.0; 2]);
            game.global::<[f32; 3]>(LOOK).write([radius, strength, bias]);
            game.global::<u32>(LEVELS).write(5);
            let update: unsafe extern "win64" fn(*const Memory, *const c_void) -> bool = game.function(UPDATE);
            update(&raw const *this, ptr::null());
            game.global::<usize>(CAMERA).write(0);
        }
        let original = |offset| this.get::<[f32; 4]>(offset);

        let view = View::new(&Transform::IDENTITY, &frustum);
        let look = CornerLook { radius, bias, strength, ..CornerLook::default() };
        prop_assert!(same(corners::distances(&view), &original(0xf0)));
        let angle = original(0xc0)[0];
        prop_assert!((0.0..=std::f32::consts::PI).contains(&angle), "{angle}");
        for (index, ours) in corners::corners(size, &view, &look, angle).into_iter().enumerate() {
            let original = original(0xb0 + index * 0x10);
            prop_assert!(same(ours, &original), "{index}: {ours:?} is not {original:?}");
        }
        prop_assert!(same(corners::blur(size), &original(0x100)));

        let [distances, smaller, dark, sides, up_and_down] = corners::threads(size);
        let ours = [(0, distances), (1, smaller), (5, dark), (7, sides), (9, up_and_down)];
        for (pass, ours) in ours {
            let pass = if is_second && [5, 7].contains(&pass) { pass + 1 } else { pass };
            prop_assert_eq!(ours, passes[pass].get::<[u32; 2]>(0x80), "{}", pass);
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn corners_take_the_same_steps() {
    const RENDER: usize = 0x1428_6c600;
    const LEVELS: usize = 0x1467_32e48;
    let mut game = game();
    // Nothing of the objects is used but their functions, which do nothing.
    let functions = [nothing as *const c_void; 32];
    let mut pass = Memory::new();
    pass.set(0, functions.as_ptr());
    pass.set(0xa0, true);
    let passes = [pass.address(); 10];
    let mut this = Memory::new();
    this.set(0, functions.as_ptr());
    this.set(0x18, passes.as_ptr());
    this.set(0x20, [10_u16; 4]);
    this.set(0x30, passes.as_ptr());
    this.set(0x120, [1_u8, 1]);
    let run = |game: &Game| {
        // SAFETY: the signature of the function.
        unsafe {
            let render: unsafe extern "win64" fn(*const Memory, *const c_void, *const c_void) = game.function(RENDER);
            render(&raw const *this, ptr::null(), ptr::null());
        }
        std::mem::take(&mut *PASSES.lock().unwrap())
    };
    // SAFETY: the stand-ins have the signatures of the originals, as far as they use them, and the number is one.
    let [one, other] = unsafe {
        game.global::<u32>(LEVELS).write(5);
        game.replace(0x1428_ce670, next_pass as *const c_void);
        game.replace(0x1428_ce4e0, nothing as *const c_void);
        game.replace(0x1428_ce5d0, nothing as *const c_void);
        [run(&game), run(&game)]
    };
    // Distances, smaller images, corners, and blur in two directions. The images for corners change places.
    assert_eq!([one, other], [vec![0, 1, 6, 8, 9], vec![0, 1, 5, 7, 9]]);
}

#[test]
#[ignore = "needs the game's executable"]
fn settings_are_those_of_the_game() {
    let _: CornerLook = game().settings(0);
}
