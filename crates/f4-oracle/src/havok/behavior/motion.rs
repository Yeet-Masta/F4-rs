//! How far a graph moves its character, and graphs whose modifiers leave the bones alone.

use std::ffi::c_void;

use glam::{Quat, Vec3, Vec4};

use super::{Bone, Character, Event, Place, place};
use crate::game::Game;

/// The functions `modify` of the modifiers that change bones or the place of the character, of those classes that files
/// have.
const MODIFY_BONES: [usize; 19] = [
    0x1_41ed_7b60, // hkbFootIkControlsModifier
    0x1_41ed_e530, // hkbGetUpModifier
    0x1_41ed_fa90, // hkbHandIkControlsModifier
    0x1_41ee_6290, // hkbJigglerModifier
    0x1_41ee_93f0, // hkbKeyframeBonesModifier
    0x1_41ee_f460, // hkbMirrorModifier
    0x1_41ef_1fe0, // hkbPoweredRagdollControlsModifier
    0x1_41ef_24c0, // hkbRigidBodyRagdollControlsModifier
    0x1_41ef_6ae0, // hkbTwistModifier
    0x1_41f6_5340, // BSDirectAtCapturePoseModifier
    0x1_41f6_5de0, // BSDirectAtModifier
    0x1_41f6_9370, // BSLimbCycleModifier
    0x1_41f6_c2d0, // BSLookAtCapturePoseModifier
    0x1_41f6_d5c0, // BSLookAtModifier
    0x1_41f7_1770, // BSPassByTargetTriggerModifier
    0x1_41f7_41a0, // BSReverseSpineTwistModifier
    0x1_41f7_5580, // BSRootTwistModifier
    0x1_41f7_64b0, // BSTweenerModifier
    0x1_4200_ce40, // BSOffsetAnimationGeneratorUtils::generateInternal, a shift that is no modifier
];

/// Takes the place of what changes bones.
extern "win64" fn leave_alone(_modifier: usize, _context: usize, _output: usize) {}

impl Game {
    /// Lets modifiers leave the bones alone, for the rest of the process. They still hear events and say when they are
    /// active.
    pub fn leave_bones_alone(&mut self) {
        for modify in MODIFY_BONES {
            // SAFETY: functions that give nothing back, and take no more than what goes into registers, or leave the rest
            // to their callers.
            unsafe { self.replace(modify, leave_alone as *const c_void) };
        }
    }
}

impl Character<'_> {
    /// Where the track of a `hkbGeneratorOutput` for the place of the character is.
    fn place_of_character(&self, output: usize) -> *mut Place {
        const FIRST_OFFSET: usize = 0x10 + 4;
        // SAFETY: a character that was loaded has both outputs, whose first track has one place.
        unsafe {
            let tracks = self.graph.get::<*const *mut u8>(output).read();
            let offset = tracks.add(FIRST_OFFSET).cast::<i16>().read();
            tracks.offset(offset.into()).cast()
        }
    }

    /// Lets time pass like [`step`](Self::step), and gives how the character moved too, seen from where it was.
    pub fn play(&mut self, seconds: f32) -> (Vec<Event>, Bone) {
        let origin = Place {
            translation: Vec3::ZERO.into(),
            rotation: super::Vector([0.0, 0.0, 0.0, 1.0]),
            scale: super::Vector([1.0; 4]),
        };
        // SAFETY: the place belongs to the character, and nothing else uses it now.
        unsafe { self.place_of_character(place::POSE).write(origin) };
        let events = self.step(seconds);
        // SAFETY: as above.
        let Place { translation, rotation, scale } = unsafe { self.place_of_character(place::OUTPUT).read() };
        let motion = Bone {
            name: String::new(),
            translation: translation.into(),
            rotation: Quat::from_vec4(Vec4::from_array(rotation.0)),
            scale: scale.into(),
        };
        (events, motion)
    }
}
