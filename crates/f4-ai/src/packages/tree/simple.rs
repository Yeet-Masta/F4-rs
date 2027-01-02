//! Procedures that need nothing but their inputs: to wait, to hold a position in a fight, and to be done.

use super::{
    Outcome, Turn,
    behavior::{Person, Request},
};
use crate::packages::places::{Area, Surroundings};

/// Ends the package at once.
pub fn be_done(turn: &mut Turn) -> Outcome {
    turn.is_done = true;
    Outcome::Succeeded
}

/// Somebody waits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wait {
    /// How many seconds are left. Below zero if it is not known yet.
    pub seconds_left: f32,
}

impl Default for Wait {
    fn default() -> Self {
        Self { seconds_left: -1.0 }
    }
}

impl Wait {
    /// Waits for a frame, which took `passed` seconds.
    ///
    /// `seconds` is the input that says how long, and `stands` the one that says whether the person stops. If the
    /// first one is 0 or less, the wait never ends, as in the original.
    pub fn go_on(
        &mut self,
        seconds: Option<f32>,
        stands: Option<bool>,
        is_moving: bool,
        passed: f32,
        person: &mut impl Person,
    ) -> Outcome {
        /// How many seconds people wait if the package does not say it.
        const USUAL: f32 = 10.0;

        if self.seconds_left < 0.0 {
            self.seconds_left = seconds.unwrap_or(USUAL);
        }
        if stands == Some(true) && is_moving {
            person.request(Request::StopMoving);
        }
        if self.seconds_left > 0.0 {
            self.seconds_left -= passed;
            let is_over = self.seconds_left <= 0.0;
            if is_over {
                return Outcome::Succeeded;
            }
        }
        Outcome::Continues
    }
}

/// Somebody holds a position in a fight.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HoldPosition {
    /// Where they stay.
    pub hold: Option<Area>,
    /// Where they would rather be.
    pub preferred: Option<Area>,
    /// Where they stay until somebody attacks them.
    pub until_engaged: Option<Area>,
}

impl HoldPosition {
    /// Looks up the three areas, if none of those from before is there any more.
    ///
    /// `area` gives the one of an input, by its place. If there are new areas, `hold` tells them to the fight that the
    /// person is in, if any. A fight that begins later is not told, as in the original.
    pub fn go_on(
        &mut self,
        world: &impl Surroundings,
        area: impl FnMut(usize) -> Option<Area>,
        hold: impl FnOnce(&Self),
    ) -> Outcome {
        if self.is_anywhere(world) {
            return Outcome::Continues;
        }
        let [hold_at, preferred, until_engaged] = [0, 1, 2].map(area);
        *self = Self { hold: hold_at, preferred, until_engaged };
        if !self.is_anywhere(world) {
            return Outcome::Failed;
        }
        hold(self);
        Outcome::Continues
    }

    fn is_anywhere(&self, world: &impl Surroundings) -> bool {
        [&self.hold, &self.preferred, &self.until_engaged].into_iter().flatten().any(|area| area.is_valid(world))
    }
}
