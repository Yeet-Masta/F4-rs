//! Finding the animation that begins most like a ragdoll lies.

use f4_formats::Result;
use glam::Quat;

use super::{Bodies, Setting, find_marks, number};
use crate::{
    graph::variables::Slot,
    members::Members,
    pose::{Placement, Pose},
    ragdoll::{METER, frame::Candidates},
};

/// How a blend chooses the one of its children that is most like a ragdoll.
#[derive(Clone, Copy, Debug)]
pub struct Finding {
    /// How much of a child comes or goes in a second.
    blend_speed: f32,
    /// How fast the hips have to move for another child to take over, in units of the game a second.
    least_speed: f32,
    /// How long another child has to be better before it takes over, in seconds: if nothing differs at all, and if
    /// everything does.
    waits: [f32; 2],
    /// How the character is turned in which the ragdoll is compared.
    rotation: Quat,
    marks: [i16; 3],
    hips: i16,
}

/// What a blend has found.
#[derive(Clone, Debug)]
pub struct Finder {
    /// The bones that say how a pose is turned.
    pub marks: [i16; 3],
    pub hips: i16,
    /// Whether it still looks. What is found stands still meanwhile.
    pub is_looking: bool,
    /// Whether what is found has to begin again, as it was told to look again.
    begins_again: bool,
    /// How the children begin.
    candidates: Option<Candidates>,
    found: Option<usize>,
    /// The best one of the last step, and for how many seconds it has been that.
    best: Option<usize>,
    best_for: f32,
}

impl Finding {
    pub fn read(members: Members) -> Result<Self> {
        Ok(Self {
            blend_speed: members.real("blendSpeed")?,
            least_speed: members.real("minSpeedToSwitch")? * METER,
            waits: [members.real("minSwitchTimeNoError")?, members.real("minSwitchTimeFullError")?],
            rotation: members.rotation("worldFromModelRotation")?,
            marks: [
                number(members, "rootBoneIndex")?,
                number(members, "otherBoneIndex")?,
                number(members, "anotherBoneIndex")?,
            ],
            hips: number(members, "pelvisIndex")?,
        })
    }
}

impl Finder {
    pub fn new(finding: &Finding) -> Self {
        Self {
            marks: finding.marks,
            hips: finding.hips,
            is_looking: false,
            begins_again: false,
            candidates: None,
            found: None,
            best: None,
            best_for: 0.0,
        }
    }

    /// A number that a variable is bound to.
    pub fn slot(&mut self, setting: Setting) -> Option<Slot<'_>> {
        match setting {
            Setting::Mark(mark) => self.marks.get_mut(mark).map(Slot::Short),
            Setting::Hips => Some(Slot::Short(&mut self.hips)),
            Setting::Torque | Setting::Animation => None,
        }
    }

    /// Begins to look. `poses` has how each child begins, for the bones of the actor.
    pub fn begin(&mut self, bodies: Option<&Bodies>, poses: impl FnOnce() -> Vec<Pose>) {
        (self.is_looking, self.found, self.best) = (true, None, None);
        self.candidates = bodies.and_then(|bodies| {
            let ragdoll = &bodies.ragdoll;
            let marks = find_marks(&mut self.marks, ragdoll)?;
            let poses: Vec<_> = poses().iter().map(|pose| ragdoll.model_from_actor(pose)).collect();
            Some(Candidates::new(marks, ragdoll.up(), poses.iter()))
        });
    }

    /// Hears that it has to look again, after something that was found has played.
    pub fn look_again(&mut self) {
        (self.is_looking, self.begins_again) = (true, true);
    }

    /// The child that has to begin again, if any does. `is_active` says which ones play.
    pub fn take_beginning(&mut self, is_active: impl FnOnce(usize) -> bool) -> Option<usize> {
        let found = self.found.filter(|found| self.begins_again && is_active(*found))?;
        self.begins_again = false;
        Some(found)
    }

    pub fn end(&mut self) {
        self.candidates = None;
    }

    /// Looks again after some seconds, and changes how much there is of each child.
    pub fn look<'a>(
        &mut self,
        finding: &Finding,
        bodies: Option<&Bodies>,
        seconds: f32,
        weights: impl Iterator<Item = &'a mut f32>,
    ) {
        let found_at_once = self.found.is_none();
        if let (true, Some(candidates), Some(bodies)) = (self.is_looking, &self.candidates, bodies) {
            let place = Placement { rotation: finding.rotation, ..Placement::IDENTITY };
            let (best, error) = candidates.find(&bodies.pose.seen_from(&place)).unwrap_or((0, 1.0));
            self.choose(finding, bodies, seconds, best, error);
        }
        let step = seconds * finding.blend_speed;
        for (child, weight) in weights.enumerate() {
            let is_found = self.found == Some(child);
            if found_at_once && self.found.is_some() {
                *weight = f32::from(is_found);
            }
            *weight = if is_found { (*weight + step).min(1.0) } else { (*weight - step).max(0.0) };
        }
    }

    /// Lets the best child take over if it was the best for long enough, and if the ragdoll still moves.
    fn choose(&mut self, finding: &Finding, bodies: &Bodies, seconds: f32, best: usize, error: f32) {
        let Some(found) = self.found else {
            self.found = Some(best);
            return;
        };
        self.best_for = if self.best == Some(best) { self.best_for + seconds } else { 0.0 };
        self.best = Some(best);
        let [least, most] = finding.waits;
        let has_waited = (1.0 - error) * least + error * most < self.best_for;
        let hips = usize::try_from(self.hips).ok().and_then(|hips| bodies.velocities.get(hips));
        let speed = hips.map_or(0.0, |velocity| velocity.length());
        if best != found && has_waited && speed >= finding.least_speed {
            (self.found, self.best_for) = (Some(best), 0.0);
        }
    }
}
