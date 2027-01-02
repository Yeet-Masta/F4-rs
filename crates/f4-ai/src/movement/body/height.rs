//! How high somebody is, and their eyes.

use f4_core::settings::settings;

use crate::life::{Gun, Posture, Stance};

settings! {
    /// Where people look at others.
    pub struct LookingHeight {
        /// The part of the height.
        part: f32 = Game("fActorLookingHeightMult", 0.75),
    }
}

/// How somebody holds themselves, as far as it changes their height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pose {
    /// How low they stand.
    pub stance: Stance,
    /// Whether they aim.
    pub aims: bool,
}

impl Pose {
    /// Somebody who sneaks.
    pub const SNEAKING: Self = Self { stance: Stance::Sneaking, aims: false };

    /// The pose of somebody now.
    pub fn of(posture: &Posture) -> Self {
        Self { stance: posture.stance, aims: matches!(posture.gun, Gun::Aiming | Gun::FiringAimed) }
    }
}

/// How high somebody is in each pose, from their animations: for each [`Stance`] without and with aiming. 0 is not
/// known.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PoseHeights(pub [[f32; 2]; 6]);

impl PoseHeights {
    fn get(&self, pose: Pose) -> Option<f32> {
        let height = self.0[pose.stance as usize][usize::from(pose.aims)];
        (height != 0.0).then_some(height)
    }
}

/// The heights of somebody, in game units above their feet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heights {
    /// Of the whole body. See [`measured`] and [`KnownHeight`].
    pub body: f32,
    /// Of the eyes while they stand upright. See [`eye_level`].
    pub eyes: f32,
    /// Of the body in each pose. Nobody has them to whom the game does not look closely.
    pub poses: PoseHeights,
}

impl Heights {
    /// The height in a pose, or that of the whole body if it is not known.
    pub fn in_pose(&self, pose: Pose) -> f32 {
        self.poses.get(pose).unwrap_or(self.body)
    }

    /// How high the eyes are in a pose: as far below the top as always.
    pub fn eyes_in_pose(&self, pose: Pose) -> f32 {
        self.in_pose(pose) - (self.body - self.eyes)
    }

    /// The height now. `head` is how high the top of the head is, if the model is there.
    pub fn now(&self, pose: Pose, head: Option<f32>) -> f32 {
        let (height, head) = (self.in_pose(pose), head.unwrap_or(0.0));
        if height > head { height } else { head }
    }

    /// The heights in all stances without aiming.
    pub fn in_all_stances(&self) -> [f32; 6] {
        let mut heights = self.poses.0.map(|[height, _]| height);
        heights.iter_mut().filter(|height| **height == 0.0).for_each(|height| *height = self.body);
        heights
    }

    /// Whether there are animations for sneaking.
    pub fn can_sneak(&self) -> bool {
        self.poses.get(Pose::SNEAKING).is_some_and(|height| height > 0.0)
    }

    /// Where others look when they look at somebody. `place` is what the animations of the pose say about it, or 0.
    pub fn looked_at(&self, pose: Pose, place: f32, settings: &LookingHeight) -> f32 {
        if place > 0.0 { place } else { self.in_pose(pose) * settings.part }
    }
}

/// The height of a body out of the lowest and highest point of its box.
pub fn measured(lowest: f32, highest: f32, scale: f32) -> f32 {
    scale * (highest - lowest)
}

/// How high the eyes are. `look` is the height in the world at which others look at the model, if there is one, and
/// `feet` where that model stands. Without it, the eyes are as high as `usual` for somebody of this scale.
pub fn eye_level(look: Option<f32>, feet: f32, usual: f32, scale: f32) -> f32 {
    match look {
        Some(look) if look != 0.0 => look - feet,
        _ => usual * scale,
    }
}

/// The height of a body, remembered while the game looks closely at somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KnownHeight(f32);

impl KnownHeight {
    /// The height. `measure` gives that of the box, and `fallen` that of a body which physics moves, if it lies around
    /// like that. Who is measured for the first time counts as standing.
    pub fn get(&mut self, measure: impl FnOnce() -> f32, fallen: Option<f32>) -> f32 {
        if self.0 == 0.0 {
            self.0 = measure();
            self.0
        } else {
            fallen.unwrap_or(self.0)
        }
    }

    /// Forgets it, or says what it is.
    pub fn set(&mut self, height: f32) {
        self.0 = height;
    }
}
