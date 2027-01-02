//! The player turns to somebody who talks to them, and sees less of everything else meanwhile.

use f4_core::{maths::heading, settings::settings};
use glam::{Vec2, Vec3};

settings! {
    /// How the player looks at somebody who talks to them.
    pub struct TalkingSettings {
        /// How long it takes to turn to them, in seconds.
        time: f32 = Ini("fDialogueRotationSecs:Dialogue", 1.85),
        /// How far below their eyes the player looks, in radians.
        below_eyes: f32 = Ini("fDialogueRotationPitchOffset:Dialogue", 0.2),
        /// The same for somebody who sits.
        below_seated_eyes: f32 = Ini("fDialogueRotationPitchOffsetFurniture:Dialogue", 0.2),
        /// How wide the player sees while the menu is open.
        width: f32 = Game("fDialogueMenuFOV", 50.0),
        /// By how much that changes in each frame.
        width_step: f32 = Game("fDialogueChangeRateFOV", 1.0),
    }
}

/// The player turns to somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Turning {
    /// The heading, and how far the player looks down, at the start.
    from: Vec2,
    to: Vec2,
    /// When it began, in milliseconds.
    start: f32,
    /// How long it takes, in milliseconds.
    time: f32,
    is_on: bool,
}

impl Turning {
    /// The player turns from a heading and a pitch to the eyes of somebody. `eyes` are the player's.
    ///
    /// The clock is in milliseconds. Nothing happens if the other one is exactly above or below.
    pub fn begin(
        &mut self,
        settings: &TalkingSettings,
        clock: u64,
        [looks_to, looks_down]: [f32; 2],
        eyes: Vec3,
        others_eyes: Vec3,
        others_sits: bool,
    ) {
        use std::f32::consts::{PI, TAU};
        let way = others_eyes - eyes;
        let Some(mut goal) = heading(way) else { return };
        while goal - looks_to > PI {
            goal -= TAU;
        }
        while goal - looks_to < -PI {
            goal += TAU;
        }
        let below = if others_sits { settings.below_seated_eyes } else { settings.below_eyes };
        let to = Vec2::new(goal, below - (way.z / way.length()).asin());
        *self = Self {
            from: Vec2::new(looks_to, looks_down),
            to: if to.is_finite() { to } else { Vec2::ZERO },
            start: clock as f32,
            time: settings.time * 1000.0,
            is_on: true,
        };
    }

    /// Ends the turning where the camera looks now.
    pub fn stop(&mut self, clock: u64, looks: Vec2) {
        *self = Self { from: looks, to: looks, start: clock as f32, time: 0.0, is_on: true };
    }

    /// Whether the player still turns.
    pub fn is_on(&self) -> bool {
        self.is_on
    }

    /// The heading to turn to and how far to look down now, if the player still turns.
    pub fn update(&mut self, clock: u64) -> Option<Vec2> {
        if !self.is_on {
            return None;
        }
        let end = self.start + self.time;
        let now = clock as f32;
        let part = if now >= end { 1.0 } else { (now - self.start) / (end - self.start) };
        self.is_on = now < end;
        let part = (part * std::f32::consts::FRAC_PI_2).sin().clamp(0.0, 1.0);
        Some((self.to - self.from) * part + self.from)
    }
}

/// How far the player looks to the side of somebody they talk to, from -π to π, or [`None`] if that one is exactly
/// above or below.
pub fn looks_beside(eyes: Vec3, others_eyes: Vec3, looks_to: f32) -> Option<f32> {
    use std::f32::consts::{PI, TAU};
    let aside = heading(others_eyes - eyes)? - looks_to;
    Some(if aside > PI {
        (aside + PI) % TAU - PI
    } else if aside < -PI {
        (aside + PI) % TAU + PI
    } else {
        aside
    })
}

/// How wide the player sees while the menu of a dialogue is open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Narrowing {
    step: f32,
}

impl Narrowing {
    /// One that changes as fast as it does without a scene that says something else.
    pub fn new(settings: &TalkingSettings) -> Self {
        Self { step: settings.width_step }
    }

    /// Changes the width by a step, and says whether it is where it should be.
    ///
    /// `scene` is the width that the scene asks for with its step, where 0 is none. `usual` is the width without a
    /// dialogue, to which it goes back while the menu is `closing`.
    pub fn update(
        &mut self,
        settings: &TalkingSettings,
        width: &mut f32,
        scene: [f32; 2],
        usual: f32,
        closing: bool,
    ) -> bool {
        let mut goal = settings.width;
        if scene[0] != 0.0 {
            goal = scene[0];
            if scene[1] > 0.0 {
                self.step = scene[1];
            }
        }
        let goal = if closing { usual } else { goal };
        if *width == goal {
            if closing {
                self.step = settings.width_step;
            }
            return true;
        }
        *width = if *width < goal {
            let wider = *width + self.step;
            if wider > goal { goal } else { wider }
        } else {
            let narrower = *width - self.step;
            if narrower < goal { goal } else { narrower }
        };
        false
    }
}
