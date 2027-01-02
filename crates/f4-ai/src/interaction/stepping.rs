//! Walking into furniture: people go a little faster or slower, so that the right foot is on the ground when the
//! animation begins.

use f4_core::settings::settings;

use super::Step;

settings! {
    /// How much people change their speed for it.
    pub struct StepMatching {
        /// Whether they do at all.
        is_on: bool = Ini("bApplyFootSyncVelocityChange:Animation", true),
        /// By how much of their speed they can change it.
        most: f32 = Ini("fMaxVelocityAdjustPercent:Animation", 0.3),
        /// How much slower or faster than they want somebody can be to begin with it, as part of their speed.
        tolerance: f32 = Ini("fMaxSpeedPercentageDifferenceToAttemptFootSync:Pathfinding", 0.05),
    }
}

/// The steps that somebody makes again and again.
#[derive(Clone, Debug, PartialEq)]
pub struct Cycle {
    /// How long both steps take, in seconds.
    pub duration: f32,
    /// How far they are in it.
    pub time: f32,
    /// How many times as long it takes at the moment.
    pub slowness: f32,
    /// When the feet touch the ground.
    pub steps: Vec<Step>,
}

/// How somebody walks toward furniture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stride {
    /// How fast they want to go, in game units per second.
    pub wanted_speed: f32,
    /// How fast they go.
    pub speed: f32,
    /// How far it still is.
    pub distance: f32,
}

impl Cycle {
    /// By how much somebody has to change their speed to be at the first `step` of the animation at the end of their way.
    pub fn speed_change(&self, stride: Stride, step: Step, settings: &StepMatching) -> f32 {
        let (wanted, distance) = (stride.wanted_speed, stride.distance);
        let is_steady = (wanted - stride.speed).abs() < settings.tolerance * wanted;
        if !is_steady || !settings.is_on || wanted <= f32::EPSILON || step.seconds < 0.0 {
            return 0.0;
        }
        let seconds = distance / wanted;
        let time_there = (seconds / self.slowness + self.time) % self.duration;
        let same_foot = self.steps.iter().filter(|other| other.is_left == step.is_left);
        let delays = same_foot.map(|other| self.delay(other.seconds - step.seconds, time_there));
        let Some(delay) = delays.reduce(|best, delay| if delay.abs() < best.abs() { delay } else { best }) else {
            return 0.0;
        };
        let change = distance / (seconds + delay) - wanted;
        let most = settings.most * wanted;
        if change > most {
            most
        } else if change < -most {
            -most
        } else {
            change
        }
    }

    /// How much later than `there` a moment of the cycle is, or earlier if that is nearer.
    fn delay(&self, moment: f32, there: f32) -> f32 {
        let moment = if moment < 0.0 { moment + self.duration } else { moment };
        let delay = moment - there;
        if delay.abs() > self.duration * 0.5 { delay - delay / delay.abs() * self.duration } else { delay }
    }
}
