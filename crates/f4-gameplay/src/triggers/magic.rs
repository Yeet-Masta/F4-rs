//! Spells, and shouts, which the engine has from Skyrim.

use super::{Animated, Channel, Deed, Others, VoiceStep};

impl<O: Others> Animated<'_, O> {
    /// Returns whether the spell comes out.
    pub(super) fn release(&mut self, channel: Channel) -> bool {
        self.others.casting(channel).is_some_and(|casting| casting.has_spell) && self.others.release(channel)
    }

    /// Returns whether a spell charges.
    pub(super) fn charge(&mut self, channel: Channel) -> bool {
        if !self.others.casting(channel).is_some_and(|casting| casting.is_requested) {
            return false;
        }
        self.act(Deed::Charge(channel));
        self.others.casting(channel).is_some_and(|casting| casting.has_spell)
    }

    pub(super) fn charge_shout(&mut self) -> bool {
        let charges = self.charge(Channel::Voice) && self.thinks();
        if charges {
            self.act(Deed::SetVoice(VoiceStep::Charging));
        }
        charges
    }

    pub(super) fn release_shout(&mut self) -> bool {
        if !self.thinks() || self.body.voice != VoiceStep::Ready {
            return false;
        }
        if !self.release(Channel::Voice) {
            self.act(Deed::EndShout);
            return false;
        }
        self.act(Deed::SetVoice(VoiceStep::Releasing));
        if let Some(shout) = self.body.shout {
            let recovery = shout.variation.and_then(|variation| shout.recovery.get(variation as usize));
            self.act(Deed::RestVoice(recovery.copied().unwrap_or(0.0) * shout.recovery_factor));
            if let Some(variation) = shout.variation.filter(|_| self.body.is_player) {
                self.act(Deed::RumbleShout(variation));
            }
        }
        true
    }
}
