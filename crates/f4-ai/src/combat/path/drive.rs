//! How fast fighters go on their paths.

use f4_core::settings::settings;
use f4_forms::movement::Speeds;
use f4_navigation::walk::speed;

use super::{CombatPath, PathSettings, Scene};
use crate::combat::formulas::stretch_bent;

/// How fast somebody goes in a fight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names say it")]
pub enum Pace {
    #[default]
    None,
    Walk,
    FastWalk,
    Jog,
    SlowRun,
    Run,
    FastRun,
    /// As fast as running, as long as nobody lets them sprint.
    Sprint,
}

settings! {
    /// The number for each [`Pace`], where 1 is walking and 2 is running.
    pub struct PaceSettings {
        /// For standing.
        none: f32 = Game("fCombatPathingSpeedValueNone", 0.0),
        /// For walking.
        walk: f32 = Game("fCombatPathingSpeedValueWalk", 1.0),
        /// For walking fast.
        fast_walk: f32 = Game("fCombatPathingSpeedValueFastWalk", 1.167),
        /// For what is between walking and running.
        jog: f32 = Game("fCombatPathingSpeedValueJog", 1.33),
        /// For running slowly.
        slow_run: f32 = Game("fCombatPathingSpeedValueSlowRun", 1.66),
        /// For running, and for sprinting.
        run: f32 = Game("fCombatPathingSpeedValueRun", 2.0),
        /// For running fast. Nobody is faster on a path.
        fast_run: f32 = Game("fCombatPathingSpeedValueFastRun", 2.25),
    }
}

/// Which way somebody goes, as seen from their body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names say it")]
pub enum Heading {
    Forward,
    Back,
    Left,
    Right,
}

impl PaceSettings {
    /// The number for a pace.
    pub fn number(&self, pace: Pace) -> f32 {
        match pace {
            Pace::None => self.none,
            Pace::Walk => self.walk,
            Pace::FastWalk => self.fast_walk,
            Pace::Jog => self.jog,
            Pace::SlowRun => self.slow_run,
            Pace::Run | Pace::Sprint => self.run,
            Pace::FastRun => self.fast_run,
        }
    }

    /// The speed of somebody at a pace, in game units per second. Who cannot go sideways goes forward. Without any
    /// `speeds` it is 100.
    pub fn speed(&self, pace: Pace, heading: Heading, speeds: Option<&Speeds>) -> f32 {
        const UNKNOWN: f32 = 100.0;
        let Some(speeds) = speeds else { return UNKNOWN };
        let row = match heading {
            Heading::Left if speed::can_strafe(speeds) => 0,
            Heading::Right if speed::can_strafe(speeds) => 1,
            Heading::Forward | Heading::Left | Heading::Right => 2,
            Heading::Back => 3,
        };
        let [_, walking, running, _] = speeds[row];
        stretch_bent(self.number(pace), [0.0, 1.0, 2.0], [0.0, walking, running])
    }
}

impl CombatPath {
    /// How fast the fighter goes.
    pub fn pace(&self) -> Pace {
        self.pace
    }

    /// Changes how fast the fighter goes.
    pub fn set_pace(&mut self, pace: Pace, scene: &impl Scene, settings: &PathSettings) {
        if pace != self.pace {
            self.pace = pace;
            self.drive_at(settings.paces.number(pace), scene, settings);
        }
    }

    /// Lets the fighter go at a speed in game units per second, at most as fast as they can run. [`Self::pace`] stays as
    /// it was, for [`Self::reset_speed`].
    pub fn set_speed(&mut self, speed: f32, scene: &impl Scene, settings: &PathSettings) {
        if let Some(body) = scene.body(self.actor) {
            let pace = body.speeds.as_ref().map_or(0.0, |speeds| speed::pace(speeds, speed));
            let pace = match pace {
                _ if pace > settings.paces.fast_run => settings.paces.fast_run,
                _ if pace >= 0.0 => pace,
                _ => 0.0,
            };
            self.drive_at(pace, scene, settings);
        }
    }

    /// Lets the fighter go as fast as the [pace](Self::pace) says.
    pub fn reset_speed(&mut self, scene: &impl Scene, settings: &PathSettings) {
        self.set_speed(self.speed_at(self.pace, scene, settings), scene, settings);
    }

    /// How fast the fighter is at a pace, in game units per second. It is 0 if they are gone.
    pub fn speed_at(&self, pace: Pace, scene: &impl Scene, settings: &PathSettings) -> f32 {
        let Some(body) = scene.body(self.actor) else { return 0.0 };
        let Some(speeds) = &body.speeds else { return 0.0 };
        let pace = settings.paces.number(pace);
        if body.is_sprinting { speed::sprinting_at_pace(speeds, pace) } else { speed::at_pace(speeds, pace) }
    }

    /// Changes how quickly the fighter gets faster and slower, as factors for how quickly they usually do. Without a
    /// number it stays as it is.
    pub fn set_quickness(&mut self, acceleration: Option<f32>, deceleration: Option<f32>, scene: &impl Scene) {
        let Some(quickness) = scene.body(self.actor).map(|body| body.quickness) else { return };
        if let Some(drive) = self.order.as_mut().and_then(|order| order.drive.as_mut()) {
            if let Some(factor) = acceleration {
                drive.acceleration = quickness.acceleration * factor;
            }
            if let Some(factor) = deceleration {
                drive.deceleration = quickness.deceleration * factor;
            }
        }
    }

    fn drive_at(&mut self, pace: f32, scene: &impl Scene, settings: &PathSettings) {
        let quickness = || scene.body(self.actor).map(|body| body.quickness);
        if let Some(order) = &mut self.order {
            order.set_pace(pace, quickness, settings);
        }
    }
}
