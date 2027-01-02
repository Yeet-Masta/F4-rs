//! Whether something is between somebody and their target, for the cameras and the shots of V.A.T.S.

use f4_core::settings::settings;
use glam::Vec3;

settings! {
    /// Where the camera can be beside somebody.
    pub struct SightRules {
        /// How many places are tried.
        steps: f32 = Game("fVATSSmartCameraCheckStepCount", 5.0),
        /// How far they are from each other, in game units.
        step: f32 = Game("fVATSSmartCameraCheckStepDistance", 128.0),
        /// How much higher the camera looks than the eyes, in game units.
        height: f32 = Game("fDialogueSmartCameraCheckHeightOffset", -10.0),
    }
}

/// Something between two places.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obstacle {
    /// How far along the way it is, from 0 to 1.
    pub part: f32,
    /// Whether it is a person.
    pub is_person: bool,
}

/// A look at somebody's target.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// Where their eyes are.
    pub eyes: Vec3,
    /// To which side the camera goes, as a unit vector.
    pub aside: Vec3,
    /// What it has to show: the head of the target, or else its middle.
    pub target: Vec3,
    /// Whether a scene with the camera on a path is shown. Then nothing at all may be in the way.
    pub is_strict: bool,
}

impl Look {
    /// How far to the side the camera can be and still show the target, or 0 if something is always in the way.
    ///
    /// `between` gives all that is between two places and is not the target itself nor only a trigger.
    pub fn farthest<I: IntoIterator<Item = Obstacle>>(
        &self,
        rules: &SightRules,
        between: impl Fn(Vec3, Vec3) -> I,
    ) -> f32 {
        let camera = self.eyes.with_z(self.eyes.z + rules.height);
        let is_free = |from: Vec3, to: Vec3| {
            let length = (to - from).length();
            between(from, to).into_iter().all(|obstacle| !self.is_strict && is_harmless(&obstacle, length))
        };
        (0_u16..)
            .take_while(|step| f32::from(*step) < rules.steps)
            .map(|step| rules.step * (f32::from(step) + 1.0))
            .take_while(|distance| {
                let aside = self.aside * distance;
                // Who stands beside the target sees it as well, if the camera may cheat.
                is_free(camera + aside, self.target) || !self.is_strict && is_free(camera + aside, self.target + aside)
            })
            .last()
            .unwrap_or(0.0)
    }
}

/// Whether one can look past it: it is right beside the target, or a person far enough from the camera.
fn is_harmless(obstacle: &Obstacle, length: f32) -> bool {
    /// How close to the target something does not matter, as a part of the way.
    const AT_TARGET: f32 = 0.85;
    /// How far away a person does not hide much, in game units.
    const FAR: f32 = 256.0;

    obstacle.part > AT_TARGET || obstacle.is_person && length * obstacle.part > FAR
}

/// A shot that V.A.T.S. has somebody fire at a part of their target.
#[derive(Clone, Copy, Debug)]
pub struct Aim {
    /// Where the shot leaves the weapon, if its model is there.
    pub muzzle: Option<Vec3>,
    /// Where the eyes are, from which it leaves otherwise.
    pub eyes: Vec3,
    /// How far the world is moved for the view through the player's eyes, if that is what is shown.
    pub view_offset: Vec3,
    /// Where the bone is that is aimed at.
    pub bone: Vec3,
    /// Two corners of the box around what physics knows of it.
    pub bounds: Option<[Vec3; 2]>,
}

impl Aim {
    /// Whether the shot would reach the target. `hits_target` says for the first thing on a way whether it is the target
    /// or a part of it, or nothing if the way is free.
    pub fn is_free(&self, hits_target: impl FnOnce(Vec3, Vec3) -> Option<bool>) -> bool {
        let from = self.muzzle.map_or(self.eyes, |muzzle| muzzle + self.view_offset);
        let to = self.bounds.map_or(self.bone, |[least, most]| (least + most) * 0.5);
        hits_target(from, to).unwrap_or(true)
    }
}
