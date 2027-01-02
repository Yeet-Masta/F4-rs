//! Decides what the game leaves to rounding when something looks at a target, by the same rules as ours.
//!
//! `BSLookAtModifier` asks for the sign of two numbers that are often exactly 0 but for their last digit. Both sides then
//! do something else, and the game itself would on another processor:
//!
//! - **How far up the axis of a bone points that should be up.** Below 0 the bone is upside down. Then its limits change
//!   sides, and it turns the other way round. The necks of animals that lie on their side have it at 0.
//! - **The heading of a bone at rest**, seen from the one before it. It should only matter for the limits to the sides, but
//!   by a mistake of the original its sign also says whether the limit for looking down gets smaller. In most necks the
//!   bones are in one line, so it is 0.
//!
//! The functions here take the place of the two that work these numbers out. They differ from them only that near 0.

use std::{ffi::c_void, mem::transmute};

use f4_oracle::game::Game;
use glam::{Vec4, Vec4Swizzles};

/// What ours takes for level, and for straight ahead in radians. Both are in `aim/look.rs`.
const LEVEL: f32 = 1e-4;
const AHEAD: f32 = 1e-3;

/// `BSLookAtModifierBoneData::GetUpAxisMS`, and where that class has the axis.
const UP_AXIS: usize = 0x1_41f7_7e00;
const UP_IN_BONE: usize = 0x70;
/// `hkVector4f::setRotatedDir`, which also works for rotations that are not quite as long as 1.
const TURN: usize = 0x1_4165_41e0;
/// `BSLookAtModifierUtils::GetBoneAngleOffsetFwd`.
const HEADING: usize = 0x1_4200_a250;
/// What it calls: `BSLookAtModifierBoneData::GetFwdAxisMS`, `GetSideAxisMS`, and `GetFwdPlaneAngleToTarget`.
const FORWARD_AXIS: usize = 0x1_41f7_7d80;
const SIDE_AXIS: usize = 0x1_41f7_7e80;
const HEADING_TO: usize = 0x1_4200_b560;

/// A `hkQsTransformf`: the place, the rotation and the size.
type Transform = [Vec4; 3];
type Turn = unsafe extern "win64" fn(*mut Vec4, *const Vec4, *const Vec4);
type Axis = unsafe extern "win64" fn(*const u8, *const Transform, *mut Vec4);
type HeadingTo = unsafe extern "win64" fn(*const Vec4, *const Vec4, *const Vec4, *const Vec4) -> f32;

/// The axis of a bone that should be up, in the space of the model. It is never only a little below level.
///
/// # Safety
///
/// Only for the game, which has such a bone, where it is, and a place for the result.
unsafe extern "win64" fn up_axis(bone: *const u8, place: *const Transform, axis: *mut Vec4) {
    // SAFETY: the address is that of a function with this signature, and the caller vouches for the rest.
    unsafe {
        let turn: Turn = transmute(TURN);
        turn(axis, &raw const (*place)[1], bone.add(UP_IN_BONE).cast());
        let mut up = (*axis).xyz().normalize_or_zero();
        if (-LEVEL..0.0).contains(&up.z) {
            up.z = 0.0;
        }
        axis.write(up.extend(0.0));
    }
}

/// How far a bone is turned to the left against the one before it. Straight ahead is a little to the right.
///
/// # Safety
///
/// Only for the game, which has both bones, where they are, and a place for the result.
unsafe extern "win64" fn heading(
    bone: *const u8,
    place: *const Transform,
    before: *const u8,
    place_before: *const Transform,
    result: *mut f32,
) {
    /// Less than 0, but too little to change a limit.
    const HARDLY_RIGHT: f32 = -1e-20;
    let axis = |function: Axis, bone, place| {
        let mut axis = Vec4::ZERO;
        // SAFETY: the functions are those of the game for such a bone, or the one above.
        unsafe { function(bone, place, &raw mut axis) };
        axis
    };
    // SAFETY: the addresses are those of functions with these signatures, and the caller vouches for the rest.
    unsafe {
        let (forward_axis, side_axis) = (transmute::<usize, Axis>(FORWARD_AXIS), transmute::<usize, Axis>(SIDE_AXIS));
        let heading_to: HeadingTo = transmute(HEADING_TO);
        let [forward, up, side] = [forward_axis, up_axis, side_axis].map(|find| axis(find, before, place_before));
        let heading = heading_to(&forward, &up, &side, &axis(forward_axis, bone, place));
        let is_upside_down = axis(up_axis, bone, place).z < 0.0;
        result.write(match heading {
            _ if heading.abs() < AHEAD => HARDLY_RIGHT,
            _ if is_upside_down => -heading,
            _ => heading,
        });
    }
}

/// Lets the game decide by these rules, for the rest of the process.
pub fn decide(game: &mut Game) {
    // SAFETY: both have the signature of the function that they replace.
    unsafe {
        game.replace(UP_AXIS, up_axis as *const c_void);
        game.replace(HEADING, heading as *const c_void);
    }
}
