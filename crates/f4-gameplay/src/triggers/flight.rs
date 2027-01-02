//! Flying, and what somebody does in the air.

use f4_ai::life::Flight;
use f4_core::name::Name;

use super::{Animated, Deed, Others};

impl<O: Others> Animated<'_, O> {
    pub(super) fn begin_flight_action(&mut self) {
        self.act(Deed::TouchAsGrabber(true));
        self.act(Deed::Fly(Flight::Acting));
    }

    /// Ties whom they grab to a bone. Who is grabbed dies of it.
    pub(super) fn grab(&mut self, payload: &str, holds: bool) {
        /// Who is grabbed weighs nearly nothing, so that they do not pull down who flies.
        const LIGHT: f32 = 1e-4;
        /// Undoes that.
        const HEAVY: f32 = 1e4;

        let bone = Name::new(payload);
        let Some(prey) = self.others.prey(bone) else {
            return;
        };
        if let Some(actor) = prey.actor.filter(|_| holds) {
            if prey.is_death_held {
                self.act(Deed::ReleasePrey(actor));
            }
            self.act(Deed::KillPrey(actor));
        }
        self.act(Deed::Tie { bone, holds, mass_factor: if holds { LIGHT } else { HEAVY } });
    }

    pub(super) fn crash(&mut self) {
        if let Some(landing) = self.body.landing {
            self.act(Deed::Land { place: landing.place, heading: landing.heading });
            if let Some(marker) = landing.marker {
                self.act(Deed::UseCrashMarker(marker));
            }
        }
        self.act(Deed::PloughGround);
    }
}
