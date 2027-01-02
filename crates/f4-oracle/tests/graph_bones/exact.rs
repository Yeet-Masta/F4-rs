//! Takes an estimate of the processor out of the game, so that what is left to compare is what it does.
//!
//! Animations store three parts of a rotation, and the game finds the fourth by a root that it only estimates. So its
//! rotations are up to 4 parts in 10,000 too long or too short, and processors differ in it. That adds up from bone to
//! bone, and springs let it grow from step to step. `packed_rotations_are_the_same` in `animations.rs` shows that the root
//! is all that differs between the game's functions and ours, which take their place here.

use std::ffi::c_void;

use f4_animation::animation::packed::Packing;
use f4_oracle::game::Game;

/// Each way to pack a rotation that has such a root, with the `hkaSignedQuaternion::unpackSignedQuaternion…` that reads it.
const ESTIMATED: [(Packing, usize, Unpack); 4] = [
    (Packing::Three7, 0x1_41fb_f580, unpack::<0>),
    (Packing::Angles, 0x1_41fb_f6d0, unpack::<1>),
    (Packing::Three12, 0x1_41fb_fa10, unpack::<2>),
    (Packing::Three15, 0x1_41fb_fc40, unpack::<3>),
];

type Unpack = unsafe extern "win64" fn(*const u8, *mut [f32; 4]);

/// Unpacks a rotation as the entry of [`ESTIMATED`] with this number says.
///
/// # Safety
///
/// Only for the game, which has the bytes of such a rotation and a place for the result.
unsafe extern "win64" fn unpack<const INDEX: usize>(packed: *const u8, rotation: *mut [f32; 4]) {
    let (packing, ..) = ESTIMATED[INDEX];
    // SAFETY: the caller vouches for both.
    unsafe {
        let bytes = std::slice::from_raw_parts(packed, packing.size());
        rotation.write(packing.unpack(bytes).to_array());
    }
}

/// Lets the game unpack rotations without estimates, for the rest of the process.
pub fn unpack_exactly(game: &mut Game) {
    for (_, address, unpack) in ESTIMATED {
        // SAFETY: it has the signature of the function that it replaces.
        unsafe { game.replace(address, unpack as *const c_void) };
    }
}
