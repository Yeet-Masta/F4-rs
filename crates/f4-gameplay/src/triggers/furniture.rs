//! Sitting down, lying down and getting up again, also on what one rides and in a power armor.

use f4_ai::{
    life::{Flight, Interacting},
    packages::tree::use_object::activation::Rest,
};
use f4_core::name::Name;

use super::{Animated, Deed, Others, View};

impl<O: Others> Animated<'_, O> {
    fn rest(&mut self, rest: Rest) {
        let is_near = self.is_near();
        self.act(Deed::Rest { rest, is_near });
    }

    /// Whether they are on their way into furniture.
    fn is_beginning(&self) -> bool {
        self.posture.interacting == Interacting::Beginning
    }

    /// Whether they share an animation with the furniture that they use. Nobody has neither, which counts too.
    fn interacts_with_furniture(&self) -> bool {
        self.others.interacts_with() == self.others.occupied().map(|furniture| furniture.key)
    }

    pub(super) fn sit(&mut self) {
        if !self.is_beginning() && self.posture.flight == Flight::None {
            return;
        }
        self.rest(Rest::Sits);
        if self.interacts_with_furniture() {
            self.act(Deed::FinishEntering);
        }
        if let Some(armor) = self.others.occupied().filter(|furniture| furniture.is_power_armor)
            && !self.body.has_own_power_armor
        {
            self.act(Deed::EnterPowerArmor(armor.key));
        }
        if self.body.is_player {
            self.act(Deed::FreePlayer);
        }
    }

    pub(super) fn sit_as_player(&mut self) {
        if self.is_beginning() {
            let furniture = self.others.reserved();
            if !furniture.as_ref().is_some_and(|furniture| furniture.is_power_armor) {
                self.act(Deed::EndFurnitureCamera { has_entered: true });
            }
            if let Some(furniture) = furniture.filter(|furniture| !furniture.is_terminal) {
                self.act(Deed::OfferWait(furniture.key));
                if furniture.limits_controls {
                    let allows_other_view = furniture.view == View::Any || furniture.allows_other_view;
                    self.act(Deed::EaseControls { furniture: furniture.key, allows_other_view });
                }
                if !furniture.allows_combat {
                    self.act(Deed::ForbidFighting(furniture.key));
                }
            }
        }
        self.sit();
    }

    /// A terminal is shown, but that does not answer the event.
    pub(super) fn use_terminal(&mut self) -> bool {
        if self.is_beginning()
            && self.body.is_player
            && let Some(terminal) = self.others.reserved().filter(|furniture| furniture.is_terminal)
        {
            self.act(Deed::ShowTerminal(terminal.key));
        }
        false
    }

    pub(super) fn sleep(&mut self) {
        if self.is_beginning() {
            self.rest(Rest::Sleeps);
        }
    }

    pub(super) fn sleep_as_player(&mut self) {
        if self.is_beginning() {
            self.act(Deed::EndFurnitureCamera { has_entered: true });
        }
        self.sleep();
    }

    /// Leaves the shared animation, and the power armor.
    fn finish_leaving(&mut self) {
        if self.thinks() && self.interacts_with_furniture() {
            self.act(Deed::FinishLeaving);
        }
        if self.others.occupied().is_some_and(|furniture| furniture.is_power_armor) {
            self.act(Deed::LeavePowerArmor);
        }
    }

    /// Returns whether they were using anything.
    pub(super) fn leave_seat(&mut self) -> bool {
        self.finish_leaving();
        self.get_up_if(self.body.rest != Rest::Up)
    }

    /// Returns whether they were lying in a bed, or on their way into it or out of it.
    pub(super) fn leave_bed(&mut self) -> bool {
        let is_in_bed =
            matches!(self.body.rest, Rest::WantsToSleep | Rest::WaitsToSleep | Rest::Sleeps | Rest::WantsToWake);
        self.get_up_if(is_in_bed)
    }

    fn get_up_if(&mut self, was_resting: bool) -> bool {
        if was_resting {
            self.rest(Rest::Up);
        }
        was_resting
    }

    pub(super) fn leave_as_player(&mut self) {
        if let Some(furniture) = self.others.occupied() {
            self.act(Deed::RestoreControls(furniture.key));
            if furniture.view == View::FirstPerson {
                let is_waiting = self.body.player.is_pipboy_starting;
                self.act(if is_waiting { Deed::HoldPipboyCamera } else { Deed::ReturnCamera });
            }
        }
        self.act(Deed::EndFurnitureCamera { has_entered: false });
        self.act(Deed::CloseWorkbench);
        self.finish_leaving();
        self.rest(Rest::Up);
    }

    pub(super) fn stop_riding(&mut self) {
        if self.body.rest == Rest::WantsToStand {
            self.rest(Rest::Up);
        }
        self.act(Deed::FinishLeaving);
    }

    pub(super) fn stop_pairing(&mut self) {
        if self.body.rest == Rest::WaitsToSit {
            self.rest(Rest::Sits);
            self.act(Deed::FinishEntering);
        }
        self.act(Deed::LeaveScenes);
    }

    pub(super) fn end_mounting(&mut self) {
        if let Some(mount) = self.body.mount {
            self.act(Deed::EndMounting(mount));
        }
    }

    pub(super) fn attach_to_furniture(&mut self, payload: &str) {
        let node = Name::new(payload);
        if let Some(furniture) = self.others.reserved()
            && self.others.has_node(furniture.key, node)
        {
            self.act(Deed::AttachTo(furniture.key, node));
        }
    }

    /// Returns whether there is such a bone.
    pub(super) fn hide_furniture_bone(&mut self, payload: &str, hides: bool) -> bool {
        let Some(furniture) = self.others.reserved() else {
            return false;
        };
        self.others.hide_bone(furniture.key, Name::new(payload), hides)
    }

    /// If an animation of the furniture needs everybody to sit, only the one in the first place chooses what to do next.
    pub(super) fn pick_idle(&mut self) {
        if !self.thinks() {
            return;
        }
        if self.posture.interacting == Interacting::Yes
            && !self.body.is_on_mount
            && let Some(furniture) = self.others.reserved()
            && furniture.waits_until_full
            && !furniture.has_free_place
            && furniture.users.iter().flatten().next() != Some(&self.body.key)
        {
            return;
        }
        self.act(Deed::PickNewIdle);
        self.act(Deed::TellPicksIdle);
    }
}
