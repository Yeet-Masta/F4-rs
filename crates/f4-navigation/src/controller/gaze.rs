//! What somebody is told to look at while they walk or stand.

use f4_core::settings::settings;
use f4_forms::movement::Speeds;
use glam::Vec3;

use super::planning::{Proposal, Vigor, Weighted};
use crate::{
    follow::{
        Look,
        facing::{FaceTarget, FacingSettings, Viewer},
    },
    walk::{
        Body,
        angles::{heading, wrapped},
        saved::{Archive, Saved},
        speed::{SLOWEST, can_strafe},
    },
};

settings! {
    /// Who looks somewhere else than where they go.
    pub struct GazeSettings {
        /// From how many degrees between both somebody goes backward who cannot go sideways.
        backward_angle: f32 = Ini("fBackPedalAngle:Pathfinding", 160.0),
    }
}

/// How far somebody is with turning to what they look at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GazeStage {
    /// They turn to it.
    Turns,
    /// They look at it, and do not turn as long as it stays within its tolerance.
    #[default]
    Rests,
    /// They do not care about it at the moment.
    Off,
}

/// How much it matters that somebody looks at their target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Importance {
    /// They only do so if they can walk like that.
    #[default]
    Usual,
    /// Always.
    Always,
}

/// Somebody who is told to look at something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gaze {
    /// What it is.
    pub target: Option<FaceTarget>,
    /// How far they are with it.
    pub stage: GazeStage,
    /// How much it matters.
    pub importance: Importance,
    /// How fast they turn to it, in parts of their fastest turn.
    pub turn: f32,
    /// How much faster they turn to it in each second, in parts of their fastest turn.
    pub turn_acceleration: f32,
}

impl Default for Gaze {
    fn default() -> Self {
        let (target, stage, importance) = Default::default();
        Self { target, stage, importance, turn: 1.0, turn_acceleration: 1.0 }
    }
}

impl Gaze {
    /// Begins with what somebody is told who changes how they move.
    pub fn enter(&mut self, importance: Importance, is_on: bool) {
        self.importance = importance;
        self.stage = if is_on { GazeStage::Rests } else { GazeStage::Off };
    }

    /// Lets somebody look at something, or nothing, and turn there with these parts of their fastest turn.
    pub fn look_at(&mut self, target: Option<FaceTarget>, turn: f32, turn_acceleration: f32) {
        *self = Self { target, turn, turn_acceleration, ..*self };
        if self.stage != GazeStage::Off && target.is_none() {
            self.stage = GazeStage::Rests;
        }
    }

    /// What they want for that in a frame. `path` is where the path of somebody leads, if they follow one.
    pub fn next(
        &mut self,
        body: &Body,
        viewer: &Viewer,
        path: Option<Vec3>,
        settings: &GazeSettings,
        facing: &FacingSettings,
    ) -> Proposal {
        /// Nobody is ever off by less than this, in degrees.
        const SMALL: f32 = 1.0;
        /// How much a target counts that does not fit to how somebody walks.
        const LITTLE: f32 = 0.1;
        if !body.can_turn {
            return Proposal { look: Some(Weighted::fully(Look::At(body.angles))), ..Proposal::default() };
        }
        let Some(target) = self.target.filter(|_| self.stage != GazeStage::Off) else { return Proposal::default() };
        let mut angles = target.angles(body, viewer, facing);
        let off = wrapped(angles.z - body.angles.z);
        match self.stage {
            GazeStage::Rests if (-target.left..=target.right).contains(&off) => angles.z = body.angles.z,
            GazeStage::Rests => self.stage = GazeStage::Turns,
            GazeStage::Turns if off.abs() <= SMALL.to_radians() => self.stage = GazeStage::Rests,
            GazeStage::Turns | GazeStage::Off => {}
        }
        let weight = if self.can_be_ignored(body, viewer, path, settings, facing) { LITTLE } else { 1.0 };
        let vigor =
            Vigor { turn: Vec3::splat(self.turn), turn_acceleration: self.turn_acceleration, ..Vigor::default() };
        Proposal {
            look: Some(Weighted { weight, value: Look::At(angles) }),
            vigor: Some(Weighted { weight: LITTLE, value: vigor }),
            ..Proposal::default()
        }
    }

    /// Whether somebody can look elsewhere, as they have no target or could not walk along their path like that.
    pub fn can_be_ignored(
        &self,
        body: &Body,
        viewer: &Viewer,
        path: Option<Vec3>,
        settings: &GazeSettings,
        facing: &FacingSettings,
    ) -> bool {
        let Some(target) = self.target else { return true };
        if can_strafe(&body.speeds) || self.importance == Importance::Always {
            return false;
        }
        let wanted = target.angles(body, viewer, facing).z;
        let along = path.filter(|way| way.x != 0.0 || way.y != 0.0).map_or(wanted, heading);
        let is_behind = wrapped(along - wanted).abs() >= settings.backward_angle.to_radians();
        !(is_behind && can_go_backward(&body.speeds))
    }
}

/// Whether somebody can walk or run backward.
fn can_go_backward(speeds: &Speeds) -> bool {
    /// The place of going backward in [`Speeds`].
    const BACKWARD: usize = 3;
    let [_, walking, running, _] = speeds[BACKWARD];
    walking >= SLOWEST || running >= SLOWEST
}

impl Saved for Gaze {
    fn visit(&mut self, archive: &mut impl Archive) {
        self.target.visit(archive);
        let mut turn = Vec3::splat(self.turn);
        turn.visit(archive);
        self.turn = turn.x.clamp(0.0, 1.0);
        archive.number(&mut self.turn_acceleration);
        let mut numbers = [self.stage as u32, self.importance as u32];
        numbers.iter_mut().for_each(|number| archive.whole(number));
        self.stage = [GazeStage::Turns, GazeStage::Rests].get(numbers[0] as usize).copied().unwrap_or(GazeStage::Off);
        self.importance = if numbers[1] == 0 { Importance::Usual } else { Importance::Always };
    }
}
