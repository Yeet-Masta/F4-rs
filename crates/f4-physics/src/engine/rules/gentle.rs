//! What somebody carries does not push heavy things around.

use crate::{BodyKey, engine::Engine};

/// What weighs more than this is not pushed by what is [gentle](Engine::set_gentle), in kilograms.
const HEAVY: f32 = 95.0;

/// What of a heavy body counts where something gentle touches it: it is as if it had no end of weight.
const UNMOVED: f32 = 0.0;

impl Engine {
    /// Says whether a body leaves heavy ones where they are, however hard it is pressed against them, as what the player
    /// carries does.
    pub fn set_gentle(&mut self, body: BodyKey, is_gentle: bool) {
        if !self.bodies.contains_key(body) {
            return;
        }
        if is_gentle {
            self.rulebook.gentle.insert(body, ());
            self.renew_contacts(body);
        } else {
            self.rulebook.gentle.remove(body);
        }
    }

    /// Whether a body leaves heavy ones where they are.
    pub fn is_gentle(&self, body: BodyKey) -> bool {
        self.rulebook.gentle.contains_key(body)
    }

    /// By what one divided by the mass of each of two bodies has to be multiplied, if one is gentle and the other one
    /// heavy. Two gentle ones push each other as all others do.
    pub(super) fn gentleness(&self, bodies: [BodyKey; 2]) -> Option<[f32; 2]> {
        let [first, second] = bodies.map(|body| self.is_gentle(body));
        if first == second {
            return None;
        }
        let other = if first { 1 } else { 0 };
        let motion = self.motion(bodies[other])?;
        if motion.is_keyframed() || motion.inverse_mass.recip() <= HEAVY {
            return None;
        }
        let mut lightness = [1.0; 2];
        lightness[other] = UNMOVED;
        Some(lightness)
    }
}
