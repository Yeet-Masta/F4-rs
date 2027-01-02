//! Cries of pain.

use f4_ai::life::{KnockedDown, LifeState};
use f4_core::settings::settings;

use super::{Deed, Hurt, Others, Vats};

settings! {
    /// How pain shows.
    pub struct PainRules {
        /// For how many seconds somebody is silent after a cry.
        pause: f32 = Game("fPainDelay", 1.5),
        /// How much the player's picture blurs.
        blur: f32 = Game("fGetHitPainMult", 1.5),
        /// How strongly the player's controller shakes.
        shake_strength: f32 = Game("fRumblePainStrength", 0.75),
        /// For how many seconds it does.
        shake_seconds: f32 = Game("fRumblePainTime", 0.5),
    }
}

/// How somebody shows pain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cry {
    /// Whether it is heard.
    pub is_heard: bool,
    /// Whether the player's picture blurs.
    pub blurs: bool,
}

impl<O: Others> Hurt<'_, O> {
    /// Lets them cry out, if they can and have not just done it.
    ///
    /// `now` is their own clock in seconds, and `is_paused` says whether a menu stops the game.
    pub fn feel_pain(&mut self, cry: Cry, now: f32, is_paused: bool) {
        let Self { body, rules, .. } = *self;
        let lies_still = !matches!(self.posture.knocked, KnockedDown::No | KnockedDown::Down);
        if body.life.is_dead() || lies_still || body.life == LifeState::Reanimated {
            return;
        }
        let Some(close) = &mut self.wounds.close else { return };
        let pause = rules.pain.pause;
        if now < close.voice_until && now > close.voice_until - pause {
            return;
        }
        close.voice_until = now + pause;

        if body.is_player {
            if cry.blurs && body.vats == Vats::Off {
                self.others.act(Deed::BlurPicture(rules.pain.blur));
            }
            if !is_paused {
                let (strength, seconds) = (rules.pain.shake_strength, rules.pain.shake_seconds);
                self.others.act(Deed::Shake { strength, seconds });
            }
        }
        if cry.is_heard {
            self.others.act(Deed::CryOut);
        }
    }

    /// Asks for [`feel_pain`](Self::feel_pain) at a safe moment.
    pub fn ask_for_pain(&mut self, cry: Cry) {
        self.others.act(Deed::QueuePain(cry));
    }
}
