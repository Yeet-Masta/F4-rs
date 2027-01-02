//! The lock and the pick: they are at the same places for the same angles.

use std::ffi::c_void;

use f4_core::{maths::Transform, random::Random};
use f4_oracle::shading::nothing;
use f4_ui::models::{
    lock::{LOCK, LockSettings, pick_model},
    usual,
    view::CameraSettings,
};
use glam::{Mat3, Vec3};

use super::{
    Address, call, read,
    stages::{self, LOADED, compare, find, name, prepare_nodes, prepared, set_size},
    write, zeros,
};

/// Fields of `LockpickingMenu`.
const PICK_TURN: usize = 0xe0;
const ROOT: usize = 0x178;
const LOCK_ANGLE: usize = 0x18c;

#[test]
#[ignore = "needs the game's executable"]
fn locks_and_picks_are_at_the_same_places() {
    let mut game = prepared();
    /// The list of default objects, in which nothing is.
    extern "win64" fn defaults() -> Address {
        static EMPTY: [u64; 0x200] = [0; 0x200];
        EMPTY.as_ptr().addr()
    }
    // SAFETY: the menu reads one field of it.
    unsafe { game.replace(0x1_4006_b2a0, defaults as *const c_void) };
    for address in [0x1_403f_b480, 0x1_40d0_cdc0, 0x1_41b9_7e00] {
        // SAFETY: nobody has a skeleton key, and the models have no animations.
        unsafe { game.replace(address, nothing as *const c_void) };
    }
    let mut random = Random::new(4);
    for seed in 0..8 {
        let size = [[1920, 1080], [1024, 768], [1280, 800]][seed as usize % 3];
        set_size(&game, size);
        let settings: LockSettings = game.settings(seed);
        let light: usual::LockLight = game.settings(seed);
        prepare_nodes(&game);
        let menu = zeros(0x400);
        let root = zeros(0x1c0);
        call!(game, 0x1_427d_04c0, fn(Address) -> Address, root);
        write(root, 8, 100_u32);
        write(menu, ROOT, root);
        // The constructor of the menu sets how the pick is turned at first.
        write(menu, PICK_TURN, [1.0_f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
        call!(game, 0x1_4129_ccc0, fn(Address), menu);
        let files: Vec<_> = stages::locked_files();
        assert_eq!(files, [pick_model(false), LOCK]);
        let [pick, lock] = [0, 1].map(|number| super::locked(&LOADED)[number].1);
        let camera: CameraSettings = game.settings(0);
        let ours = usual::lock(&light, &camera);
        let theirs = find(&game, &ours.name);
        compare(&game, theirs, &ours, size);
        assert_eq!(read::<Vec3>(lock, 0x60), settings.lock(size));
        let close = |ours: Transform, about: &str| {
            let place: Vec3 = read(pick, 0x60);
            let axes = [0x30, 0x40, 0x50].map(|offset| read::<Vec3>(pick, offset));
            assert!(ours.translation.abs_diff_eq(place, 1e-4), "{about}: {} {place}", ours.translation);
            let turn = Mat3::from_cols(axes[0], axes[1], axes[2]);
            assert!(ours.rotation.abs_diff_eq(turn, 1e-6), "{about}: {:?} {turn:?}", ours.rotation);
        };
        close(settings.pick(0.0, 0.0, size), "at first");
        for _ in 0..40 {
            let pick_angle = random.below(181) as f32 - 90.0;
            let lock_angle = random.below(91) as f32;
            write(menu, LOCK_ANGLE, lock_angle);
            call!(game, 0x1_4129_e490, fn(Address, f32), menu, pick_angle);
            close(settings.pick(pick_angle, lock_angle, size), &format!("{pick_angle} in {lock_angle}"));
        }
        call!(game, 0x1_40ae_5ad0, fn(Address), theirs);
    }
    let _ = name;
}
