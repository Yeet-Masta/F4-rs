//! Changing the stages in which something breaks.

use std::cmp::Reverse;

use super::Destructible;

impl Destructible {
    /// Puts the stages in the order in which they come: those with more health left are first.
    pub fn sort_stages(&mut self) {
        self.stages.sort_by_key(|stage| Reverse(stage.health));
    }

    /// Takes a stage out, if there is one at this place.
    pub fn remove_stage(&mut self, place: usize) {
        if place < self.stages.len() {
            self.stages.remove(place);
        }
    }
}
