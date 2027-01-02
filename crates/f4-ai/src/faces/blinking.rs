//! When eyes blink, and how far the lids are closed.

use f4_core::{random::Random, settings::settings};

use super::Expressions;

settings! {
    /// How often and how fast people blink.
    pub struct BlinkSettings {
        /// Seconds in which the lids close.
        down_time: f32 = Game("fBlinkDownTime", 0.2),
        /// Seconds in which the lids open again.
        up_time: f32 = Game("fBlinkUpTime", 0.17),
        /// Least number of seconds between two blinks.
        least_delay: f32 = Game("fBlinkDelayMin", 4.0),
        /// Greatest number of seconds between two blinks.
        greatest_delay: f32 = Game("fBlinkDelayMax", 10.0),
        /// Whether people blink while they speak. Otherwise the recorded movement of the face has to do it.
        during_speech: bool = Game("bAllowBlinksDuringSpeech", false),
        /// Eyes that have far to go blink early, if the next blink is at most this many seconds away.
        early: f32 = Game("fEyeForceBlinkMaxTime", 6.0),
        /// How strong the expression of closed lids is.
        closed: f32 = Game("fFGBlinkClosedValue", 1.0),
        /// Which expression closes the left eye.
        left: u32 = Game("uFGBlinkLeftEyeMorphIndex", 18),
        /// Which expression closes the right eye.
        right: u32 = Game("uFGBlinkRightEyeMorphIndex", 41),
        /// How far the lids close for each unit that the eyes look up.
        follow_eyes: f32 = Game("fLidsFollowingEyesScale", -2.5),
    }
}

impl BlinkSettings {
    /// Seconds until the next blink.
    pub(super) fn delay(&self, random: &mut Random) -> f32 {
        random.between(self.least_delay, self.greatest_delay)
    }

    /// Whether the settings make sense. Nobody blinks if they do not.
    fn are_usable(&self) -> bool {
        self.down_time > 0.0 && self.up_time > 0.0 && self.least_delay > 0.0 && self.greatest_delay >= self.least_delay
    }

    /// How strong the expression of the lids is when a blink is at `amount`, from 0 for open to 1 for closed. Open lids
    /// are at `rest`.
    pub(super) fn strength(&self, rest: f32, amount: f32) -> f32 {
        (rest + (self.closed - rest) * amount).min(self.closed).max(0.0)
    }

    /// The strengths of the two expressions that close the eyes, the left one first. An index that is too large in the
    /// settings closes nothing.
    pub(super) fn lids(&self, face: &Expressions) -> [f32; 2] {
        [self.left, self.right].map(|index| face.get(index as usize).copied().unwrap_or_default())
    }

    /// Sets the strengths of the two expressions that close the eyes.
    pub(super) fn set_lids(&self, face: &mut Expressions, strengths: [f32; 2]) {
        for (index, strength) in [self.left, self.right].into_iter().zip(strengths) {
            if let Some(lid) = face.get_mut(index as usize) {
                *lid = strength;
            }
        }
    }
}

/// What the lids are doing. The numbers are the seconds that are left of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Blink {
    /// The eyes are open until the next blink.
    Waiting(f32),
    /// The lids close.
    Closing(f32),
    /// The lids open.
    Opening(f32),
    /// The eyes of somebody who just died or fell asleep are still as they were.
    Failing(f32),
    /// The eyes stay closed until [`Face::open_eyes`](super::Face::open_eyes).
    Closed(f32),
}

impl Blink {
    /// Goes on by `seconds`, and gives how far the lids are closed, from 0 to 1. It is `None` if they stay as they are.
    pub(super) fn update(
        &mut self,
        seconds: f32,
        stays_closed: bool,
        speaks: bool,
        settings: &BlinkSettings,
        random: &mut Random,
    ) -> Option<f32> {
        if seconds <= 0.0 || !settings.are_usable() {
            return None;
        }
        let (next, closed) = match *self {
            Self::Waiting(_) if speaks && !settings.during_speech => return None,
            Self::Waiting(left) if left > seconds => (Self::Waiting(left - seconds), 0.0),
            Self::Waiting(_) => (Self::Closing(settings.down_time), 0.0),
            Self::Closing(left) if left > seconds => {
                let left = left - seconds;
                (Self::Closing(left), 1.0 - part(settings.down_time) * left)
            }
            Self::Closing(_) => (Self::Opening(settings.up_time), 1.0),
            Self::Opening(left) if left > seconds => {
                let left = left - seconds;
                (Self::Opening(left), part(settings.up_time) * left)
            }
            Self::Opening(_) => (Self::Waiting(settings.delay(random)), 0.0),
            Self::Failing(_) => return None,
            Self::Closed(_) if !stays_closed => {
                *self = Self::Opening(settings.up_time);
                return None;
            }
            Self::Closed(left) if left > seconds => {
                let left = left - seconds;
                (Self::Closed(left), 1.0 - part(settings.down_time) * left)
            }
            Self::Closed(left) => (Self::Closed(left), 1.0),
        };
        *self = next;
        Some(closed)
    }

    /// Blinks now, if the next blink is not [too far](BlinkSettings::early) away.
    pub(super) fn hurry(&mut self, settings: &BlinkSettings) {
        if let Self::Waiting(left) = self
            && *left <= settings.early
        {
            *left = 0.0;
        }
    }
}

/// How much of something that takes `time` seconds is done in one of them.
fn part(time: f32) -> f32 {
    const SHORTEST: f32 = 0.001;
    if time > SHORTEST { 1.0 / time } else { 0.0 }
}
