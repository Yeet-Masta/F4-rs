//! Tells the game's graphs what is around a character, as nobody is there who could know.

use std::{
    ffi::c_void,
    sync::{Mutex, Once, PoisonError},
};

use f4_animation::graph::{Around, Passing};
use f4_oracle::game::Game;
use glam::{Vec3, Vec4};

/// What the next step of the game sees.
static AROUND: Mutex<Option<Around>> = Mutex::new(None);

fn now() -> Around {
    AROUND.lock().unwrap_or_else(PoisonError::into_inner).unwrap_or_default()
}

pub fn show(around: Around) {
    *AROUND.lock().unwrap_or_else(PoisonError::into_inner) = Some(around);
}

/// `BSLookAtModifierInterface::GetTargetInfoImpl`, which would ask the actor.
///
/// # Safety
///
/// Only for the game, which has places for the answers.
unsafe extern "win64" fn look(_this: usize, _context: usize, has_target: *mut bool, location: *mut Vec4) {
    // SAFETY: the caller vouches for both.
    unsafe { answer(now().look, has_target, location) };
}

/// `BSDirectAtModifierInterface::GetTargetInfoImpl`, which would ask the actor too. What the numbers of the context mean is
/// as in the original.
///
/// # Safety
///
/// As for [`look`].
unsafe extern "win64" fn direct(
    _this: usize,
    _context: usize,
    wanted: i32,
    has_target: *mut bool,
    location: *mut Vec4,
    place: *mut [Vec4; 3],
) {
    let Around { aim, watched_weapon, appointed, place: character, .. } = now();
    let target = match wanted {
        1 => watched_weapon.or(appointed),
        2..=4 => aim.or(appointed),
        _ => appointed,
    };
    // SAFETY: the caller vouches for all three.
    unsafe {
        answer(target, has_target, location);
        let rotation = Vec4::from(character.rotation);
        place.write([character.translation.extend(0.0), rotation, Vec4::ONE]);
    }
}

/// `BSPassByTargetTriggerModifierInterface::GetEnabledImpl`, which would ask whether the player is in the vertibird.
extern "win64" fn can_pass(_this: usize, _context: usize) -> bool {
    now().passing.is_some()
}

/// `BSPassByTargetTriggerModifierInterface::GetInfoImpl`, which would take the places of the vertibird and of the camera.
///
/// # Safety
///
/// As for [`look`].
unsafe extern "win64" fn passed(_this: usize, _context: usize, place: *mut Vec4, target: *mut Vec4) {
    let Around { place: character, passing, .. } = now();
    // SAFETY: the caller vouches for both.
    unsafe {
        place.write(character.translation.extend(0.0));
        if let Some(Passing { target: there, .. }) = passing {
            target.write(there.extend(0.0));
        }
    }
}

/// `BSPassByTargetTriggerModifierInterface::GetMovementDirectionImpl`, which would ask the actor.
///
/// # Safety
///
/// As for [`look`].
unsafe extern "win64" fn way(_this: usize, _context: usize, direction: *mut Vec4) {
    if let Some(Passing { direction: way, .. }) = now().passing {
        // SAFETY: the caller vouches for it.
        unsafe { direction.write(way.extend(0.0)) };
    }
}

/// # Safety
///
/// Both must be valid for writes.
unsafe fn answer(target: Option<Vec3>, has_target: *mut bool, location: *mut Vec4) {
    // SAFETY: the caller vouches for both.
    unsafe {
        has_target.write(target.is_some());
        if let Some(target) = target {
            location.write(target.extend(0.0));
        }
    }
}

/// `BGSAnimationSystemUtils::TransformTargetLocationToCharacterWorldSpaceHelper`, which turns a place in the world into one
/// for the character. Where the graph has the character is where it began the step, as the tests put it there.
///
/// # Safety
///
/// As for [`look`].
unsafe extern "win64" fn see(_context: usize, location: *mut Vec4) {
    let place = now().place;
    // SAFETY: the caller vouches for the place.
    unsafe {
        let world = location.read().truncate();
        location.write((place.rotation.conjugate() * (world - place.translation)).extend(0.0));
    }
}

/// Lets the game ask these functions, for the rest of the process.
pub fn stand_in(game: &mut Game) {
    const LOOK: usize = 0x1_4083_4960;
    const DIRECT: usize = 0x1_40f9_ac50;
    const SEE: usize = 0x1_40f9_2b90;
    const CAN_PASS: usize = 0x1_40f9_b6b0;
    const PASSED: usize = 0x1_40f9_b750;
    const WAY: usize = 0x1_40f9_b800;
    /// Makes the last of the interfaces, which the tests of whole graphs do without.
    const START_PASSING: usize = 0x1_40f9_9550;
    static STARTED: Once = Once::new();
    // SAFETY: each has the signature of the function that it replaces, and the last one has no arguments.
    unsafe {
        game.replace(LOOK, look as *const c_void);
        game.replace(DIRECT, direct as *const c_void);
        game.replace(SEE, see as *const c_void);
        game.replace(CAN_PASS, can_pass as *const c_void);
        game.replace(PASSED, passed as *const c_void);
        game.replace(WAY, way as *const c_void);
        STARTED.call_once(|| game.function::<unsafe extern "win64" fn()>(START_PASSING)());
    }
}
