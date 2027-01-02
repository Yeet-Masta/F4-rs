//! Getting out of furniture.

use f4_save::actor::Attention;
use f4_world::{ActorKey, ReferenceKey};

use super::{ActionKind, Deed, Label, Lead, Manner, Order, Scene, Seating};
use crate::{life::{Flight, Interacting}, packages::tree::use_object::activation::Rest};

/// How somebody stops using something before its animation would end it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Leaving {
    /// Whether they stand at once, without an animation. Otherwise one that is in a hurry leads them out.
    pub at_once: bool,
    /// Whether they are put to where they can stand. Only for those who leave at once.
    pub moves: bool,
    /// Whether their model shows at once that they stand.
    pub updates_model: bool,
}

impl Leaving {
    /// Stands at once, where there is room.
    pub const AT_ONCE: Self = Self { at_once: true, moves: true, updates_model: true };
}

impl<S: Scene> Seating<'_, S> {
    /// Takes the furniture away that somebody goes to or uses. They count as `rest` then, if it is given.
    pub fn clear(&mut self, who: ActorKey, rest: Option<Rest>) {
        let Some(user) = self.near(who) else { return };
        if let Some(furniture) = user.goal {
            self.let_place_go(furniture, user.goal_place, who);
        }
        if self.scene.interacting(who) == Interacting::No {
            self.clear_occupied(who, rest);
        } else if rest == Some(Rest::Up) {
            self.stop_at_once(who, Leaving { moves: false, ..Leaving::AT_ONCE });
        }
        self.forget_goal(who);
        if let Some(rest) = rest {
            self.show_rest(who, rest);
        }
        self.act(who, Deed::ForgetNextAnimations);
    }

    /// Takes the furniture away that somebody uses, but not what they go to.
    pub fn clear_occupied(&mut self, who: ActorKey, rest: Option<Rest>) {
        let Some(user) = self.near(who) else { return };
        if let Some(furniture) = user.occupied {
            self.leave_place(furniture, user.occupied_place, who);
        }
        let user = self.state.user_mut(who);
        (user.has_begun, user.occupied, user.occupied_place) = (false, None, None);
        if let Some(rest) = rest {
            self.show_rest(who, rest);
        }
        self.act(who, Deed::ForgetAnimations);
    }

    /// Lets somebody stop using a mount or furniture, whatever their package wants.
    pub fn stop_at_once(&mut self, who: ActorKey, leaving: Leaving) {
        self.act(who, Deed::MoveByAnimation);
        if self.scene.attention(who).is_none() {
            return;
        }
        if let Some((interaction, _)) = self.state.first(who) {
            self.end(interaction, if leaving.at_once { Manner::AtOnce } else { Manner::Quick });
            return;
        }
        let user = self.near(who).unwrap_or_default();
        let Some(furniture) = user.occupied else {
            self.set_rest(who, Rest::Up);
            return;
        };
        if leaving.at_once
            && leaving.moves
            && let Some(exit) = self.scene.exit_at_once(who, furniture, user.occupied_place)
        {
            self.act(who, Deed::MoveTo(exit));
        }
        let mut rest = self.rest(who);
        if leaving.at_once || !matches!(rest, Rest::Up | Rest::WantsToStand | Rest::WantsToWake) {
            if self.is_player(who) {
                self.free_player(who, furniture);
            }
            if self.scene.has_label(furniture, Label::PowerArmor) && !self.scene.leaves_power_armor(who) {
                self.act(who, Deed::ForgetPowerArmor);
            }
            if leaving.at_once {
                self.set_rest(who, Rest::Up);
                self.act(who, Deed::StopIdle);
                self.act(who, Deed::BeginAnew { updates_model: leaving.updates_model });
                self.act(who, Deed::EndChase);
            } else {
                rest = match rest {
                    Rest::WantsToSleep | Rest::WaitsToSleep | Rest::Sleeps => Rest::WantsToWake,
                    _ => Rest::WantsToStand,
                };
                self.set_rest(who, rest);
                if !self.animate(who, ActionKind::ExitQuickly, Some(furniture)) {
                    self.set_rest(who, Rest::Up);
                    self.animate(who, ActionKind::BeginAnew, Some(furniture));
                }
            }
        }
        if self.is_player(who) && rest != Rest::Up {
            self.act(who, Deed::CloseWaiting);
        }
        if leaving.at_once || rest == Rest::Up {
            self.clear(who, None);
        }
    }

    /// Gives the player back their keys and the camera.
    fn free_player(&mut self, who: ActorKey, furniture: ReferenceKey) {
        self.act(who, Deed::AllowInput(furniture));
        if self.scene.has_label(furniture, Label::FirstPersonOnly) {
            self.act(who, Deed::ReturnCamera);
        }
        self.act(who, Deed::EndSeatCamera);
        match self.scene.lead() {
            Lead::Nowhere => {}
            Lead::Out => {
                self.act(who, Deed::Lead(Lead::Nowhere));
                self.act(who, Deed::EndOrder);
            }
            Lead::In => {
                self.act(who, Deed::EndOrder);
                self.act(who, Deed::Lead(Lead::Nowhere));
            }
        }
        self.act(who, Deed::EndLead);
        self.act(who, Deed::CloseWorkbench);
    }

    /// Lets somebody get a package to get up. Those who ride get one to get off. Who is far away, or whom nobody can
    /// see as time is skipped, stands at once.
    pub fn want_up(&mut self, who: ActorKey) {
        if self.scene.is_time_skipped() || self.scene.attention(who) != Some(Attention::High) {
            self.stop_at_once(who, Leaving::AT_ONCE);
            return;
        }
        self.act(who, Deed::MoveByAnimation);
        if self.is_on_mount(who) {
            self.want_off(who);
            return;
        }
        let is_at_once = self.near(who).is_some_and(|user| user.is_at_once);
        if self.scene.is_helpless(who)
            || self.scene.order(who) == Some(Order::GetUp)
            || is_at_once
            || self.scene.flight(who) == Flight::Landing
        {
            return;
        }
        let furniture = self.near(who).and_then(|user| user.occupied);
        self.act(who, Deed::GetUp(furniture));
    }

    /// Lets somebody go on with getting up, in each frame of their package for it. Returns whether they need more.
    pub fn go_on_getting_up(&mut self, who: ActorKey) -> bool {
        if !self.is_near(who) {
            return true;
        }
        if self.scene.can_fly(who) && self.scene.order_target(who).is_none_or(|target| self.is_perch(target)) {
            let flight = self.scene.flight(who);
            match flight {
                Flight::None | Flight::Perching => self.act(who, Deed::TakeOff),
                Flight::Hovering => self.act(who, Deed::StopHovering),
                _ => {}
            }
            if self.scene.flight(who) == Flight::Cruising {
                self.act(who, Deed::FinishStep);
            }
            return false;
        }
        let Some(furniture) = self.state.user(who).goal else {
            self.set_rest(who, Rest::Up);
            self.act(who, Deed::FinishStep);
            return false;
        };
        match self.rest(who) {
            Rest::Up => {
                self.act(who, Deed::ForgetUpTime);
                self.act(who, Deed::FinishStep);
                return false;
            }
            rest @ (Rest::Sits | Rest::Sleeps) => {
                let idle = self.scene.way_up(who, furniture, self.state.user(who).goal_place);
                if rest == Rest::Sleeps {
                    self.act(who, Deed::OpenEyes);
                }
                self.set_rest(who, if rest == Rest::Sleeps { Rest::WantsToWake } else { Rest::WantsToStand });
                if !self.animate(who, ActionKind::GetUp(idle), Some(furniture)) {
                    self.stop_at_once(who, Leaving::AT_ONCE);
                }
            }
            Rest::WantsToStand | Rest::WantsToWake => {}
            // They get in at the moment. The original lets them sit at once, so that they get up in the next frame.
            Rest::WantsToSit | Rest::WaitsToSit | Rest::WantsToSleep | Rest::WaitsToSleep => {
                self.show_rest(who, Rest::Sits);
            }
        }
        true
    }
}
