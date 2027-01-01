//! The player of the game, whom its own constructor makes.

use std::{ffi::c_void, sync::OnceLock};

use f4_forms::{FormId, FormType, person::Person};

use super::town::{Object, PLAYER, Town, call, write, zeroed};

/// Stands in for what the constructor wants from parts of the game that were not started.
extern "win64" fn ignore() {}

/// Stands in for what loads a model, and says that there is none.
extern "win64" fn no_model() -> i32 {
    1
}

/// Makes the player, once, and lets the game know them. Their base has the usual number.
pub fn player(town: &mut Town) -> Object {
    const SIZE: usize = 0xe10;
    const BASE: FormId = FormId(7);
    static MADE: OnceLock<Object> = OnceLock::new();
    let player = *MADE.get_or_init(|| {
        let player = zeroed(SIZE);
        /// What listens to events of other parts, or sends them some, and where the camera looks.
        const OTHER_PARTS: [usize; 13] = [
            0x1_4002_f4c0,
            0x1_4043_6010,
            0x1_405d_12a0,
            0x1_40aa_5400,
            0x1_40c1_b510,
            0x1_40de_9150,
            0x1_40ee_1170,
            0x1_40ef_1d10,
            0x1_40ef_1ec0,
            0x1_409d_e1f0,
            0x1_4124_d2f0,
            0x1_41b2_0890,
            0x1_41b2_0930,
        ];
        const LOAD_MODEL: usize = 0x1_4019_6ae0;
        /// Where the game has the camera, which the constructor makes if there is none.
        const CAMERA: usize = 0x1_458c_eb28;
        // SAFETY: none of them gives back something that the constructor uses, but for the one that loads models. Nobody
        // uses the camera.
        unsafe {
            for part in OTHER_PARTS {
                town.game.replace(part, ignore as *const c_void);
            }
            town.game.replace(LOAD_MODEL, no_model as *const c_void);
            *town.game.global::<Object>(CAMERA) = 1;
        }
        // People have a shape that others keep away from.
        town.game.havok();
        /// While this is set, new objects do not ask for a free number.
        const HAS_NO_NUMBER: usize = 0x6fa;
        let has_no_number = town.game.thread_local::<u8>(HAS_NO_NUMBER);
        // SAFETY: a byte of the thread that has the game.
        unsafe { has_no_number.write(1) };
        town.game.with_actor_values(|| call!(town.game, 0x1_40e9_7440, fn(Object) -> Object, player));
        // SAFETY: the same.
        unsafe { has_no_number.write(0) };
        let base = town.game.create_form(Person::TAG).unwrap().address;
        write(base, 0x14, BASE.0);
        write(player, 0xe0, base);
        player
    });
    for place in PLAYER {
        // SAFETY: a pointer of the game.
        unsafe { *town.game.global::<Object>(place) = player };
    }
    player
}
