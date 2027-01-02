//! Things in the hand, cameras, talking, and what to do next.

use f4_core::name::Name;
use f4_forms::{Link, furnishing::AnimationObject};

use super::{Animated, Animation, Deed, Others, payload};

impl<O: Others> Animated<'_, O> {
    pub(super) fn override_camera(&mut self, overrides: bool) {
        if self.body.is_watched {
            self.act(Deed::OverrideCamera(overrides));
        }
    }

    pub(super) fn animate_camera(&mut self, payload: &str, from_here: bool) {
        self.act(Deed::AnimateCamera { name: Name::new(payload), from_here });
    }

    pub(super) fn override_pitch(&mut self, overrides: bool) {
        if self.body.player.is_first_person {
            self.act(Deed::OverridePitch(overrides));
        }
    }

    pub(super) fn shake_camera(&mut self, payload: &str) {
        let [strength, seconds, frequency] = payload::shake(payload);
        if strength > 0.0 {
            self.act(Deed::ShakeCamera { strength, seconds, frequency });
        }
    }

    pub(super) fn fade_awake_sound(&mut self, payload: &str) {
        if let Some(sound) = payload::fade(payload) {
            self.act(Deed::AwakeSound(sound));
        }
    }

    pub(super) fn act_on_object(&mut self, payload: &str, deed: impl FnOnce(Link<AnimationObject>) -> Deed) {
        if let Some(object) = self.others.object(Name::new(payload)) {
            self.act(deed(object));
        }
    }

    pub(super) fn open_door(&mut self) {
        if !self.thinks() {
            return;
        }
        self.act(Deed::ForgetDoor);
        if let Some(door) = self.body.door {
            self.act(Deed::Activate(door));
        }
        self.act(Deed::PickNewIdle);
    }

    pub(super) fn go_on_activating(&mut self) {
        if self.body.is_player {
            self.act(Deed::GoOnActivating);
        }
    }

    /// Takes what they fetch. If nobody told them to fetch anything, whoever waits hears that they hold something.
    pub(super) fn take_fetched(&mut self) {
        let Some(fetched) = self.body.fetched.filter(|_| self.thinks()) else {
            return self.act(Deed::TellHolds);
        };
        if fetched.is_with_player {
            self.act(Deed::ForgetFetched);
        } else if !fetched.resists {
            self.act(Deed::Fetch(fetched.key));
        }
    }

    /// Returns whether they were healed, if the player told somebody to heal. Otherwise, the event is answered.
    pub(super) fn use_stimpak(&mut self) -> bool {
        let Self { body, .. } = *self;
        if body.is_player && body.player.orders_healing && body.player.helper.is_some() {
            return self.others.heal_target();
        }
        let uses_itself = body.is_player && body.player.has_chosen_stimpak;
        if body.has_stimpak && !uses_itself {
            self.act(Deed::UseStimpak);
        }
        if body.is_player {
            self.act(Deed::ForgetPipboyItem);
        }
        true
    }

    pub(super) fn use_stealth_boy(&mut self) -> bool {
        let Self { body, .. } = *self;
        let helper = body.player.helper.filter(|_| body.is_player && body.player.helper_has_stealth_boy);
        if helper.is_some() {
            self.act(Deed::UseStealthBoy { by: helper });
            self.act(Deed::ForgetHelper);
            return true;
        }
        if body.has_stealth_boy {
            self.act(Deed::UseStealthBoy { by: None });
        }
        if body.is_player {
            self.act(Deed::ForgetPipboyItem);
        }
        true
    }

    /// Returns whether there were any weapons.
    pub(super) fn hide_weapons(&mut self, hides: bool) -> bool {
        self.thinks() && self.others.hide_weapons(hides)
    }

    /// Returns whether they have a face that can show anything.
    pub(super) fn show_feeling(&mut self) -> bool {
        self.act_if_thinking(Deed::ShowFeeling);
        self.thinks()
    }

    pub(super) fn make_gesture(&mut self, payload: &str) -> bool {
        let which = (!payload.is_empty()).then(|| payload::integer(payload));
        self.others.animate(Animation::Flavor(which))
    }

    pub(super) fn repeat_idle(&mut self) {
        if self.body.has_idle {
            self.act_if_thinking(Deed::RepeatIdle);
        }
    }

    pub(super) fn say_paired_attack(&mut self) {
        self.act(Deed::StopTalking);
        self.act(Deed::SayPairedAttack(self.body.scene_partner));
    }

    pub(super) fn switch_interruptible(&mut self) {
        if !self.thinks() {
            return;
        }
        self.act(Deed::SwitchInterruptible);
        let can_be_interrupted = self.body.is_uninterruptible;
        if can_be_interrupted && self.body.is_to_be_interrupted {
            self.act(Deed::InterruptLine);
        }
    }
}
