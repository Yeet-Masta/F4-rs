//! Somebody stays away from others.

use f4_core::settings;

use super::{Avoided, Deed, Doer, Given, Others, distance_squared};
use crate::packages::{choose::Closeness, inputs::made, tree::Outcome};

settings! {
    /// How people stay away.
    pub struct Margin {
        /// How much farther they flee than they have to, in game units.
        extra: f32 = Game("fAIStayAwayHysteresis", 25.0),
    }
}

/// Somebody stays away from others: who comes too close makes them flee.
#[derive(Clone, Debug, PartialEq)]
pub struct StayAway {
    /// From whom.
    pub avoided: Avoided,
    /// How far, in game units.
    pub distance: f32,
    /// How near to the end of the way is enough when they flee.
    pub goal_radius: f32,
    /// How far they keep away on the way.
    pub avoided_radius: f32,
    /// Whether they flee without a word.
    pub is_quiet: bool,
    /// Whether they look at whom they flee from.
    pub faces_danger: bool,
}

impl Default for StayAway {
    fn default() -> Self {
        Self {
            avoided: Avoided::default(),
            distance: 512.0,
            goal_radius: 256.0,
            avoided_radius: 256.0,
            is_quiet: false,
            faces_danger: false,
        }
    }
}

/// The places of the inputs.
mod input {
    pub(super) const AVOIDED: usize = 0;
    pub(super) const DISTANCE: usize = 1;
    pub(super) const GOAL_RADIUS: usize = 2;
    pub(super) const AVOIDED_RADIUS: usize = 3;
    pub(super) const IS_QUIET: usize = 4;
    pub(super) const FACES_DANGER: usize = 5;
}

impl StayAway {
    /// Goes on for a frame. It never ends, and only the [closest](Closeness::High) people do anything.
    pub fn go_on(
        &mut self,
        given: &Given<'_, impl Others>,
        closeness: Closeness,
        margin: &Margin,
        doer: &mut impl Doer,
    ) -> Outcome {
        if closeness != Closeness::High {
            return Outcome::Continues;
        }
        self.look_up(given);
        let world = given.finder.world;
        let Some(person) = given.person() else { return Outcome::Continues };
        let Some((danger, presence)) = self.avoided.closest(&person, true, world) else { return Outcome::Continues };
        let is_too_close = distance_squared(&person, &presence, world)
            .is_some_and(|distance| distance < self.distance * self.distance);
        if let Some(from) = world.id(danger).filter(|_| is_too_close) {
            doer.act(Deed::Flee(made::Flight {
                from,
                distance: self.distance + margin.extra,
                goal_radius: self.goal_radius,
                avoided_radius: self.avoided_radius,
                is_quiet: self.is_quiet,
                faces_danger: self.faces_danger,
            }));
        }
        Outcome::Continues
    }

    /// Takes over what the package says now. Whom to avoid is only looked up if nobody is left.
    fn look_up(&mut self, given: &Given<'_, impl Others>) {
        if self.avoided.references().is_empty() {
            self.avoided = given.everybody(input::AVOIDED).into_iter().collect();
        }
        // These three are always there, as the procedure cannot begin without them.
        self.distance = given.float(input::DISTANCE).unwrap_or(self.distance);
        self.goal_radius = given.float(input::GOAL_RADIUS).unwrap_or(self.goal_radius).max(given.finder.nearness.least);
        self.avoided_radius = given.float(input::AVOIDED_RADIUS).unwrap_or(self.avoided_radius);
        self.is_quiet = given.is_on(input::IS_QUIET);
        self.faces_danger = given.is_on(input::FACES_DANGER);
    }

    /// Ends it. `flees` says whether they do a package now that the game made to let them flee, which ends too.
    pub fn stop(self, flees: bool, doer: &mut impl Doer) {
        if flees {
            doer.act(Deed::EndInterruption);
        }
    }
}
