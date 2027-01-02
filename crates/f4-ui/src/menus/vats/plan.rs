//! Planning attacks, and following them while they are shown.

use f4_platform::input::{
    controls::Context,
    layers::{Actions, Sender},
};
use f4_world::MessageKind;

use super::{
    Celebration, Critical, Host, Notice, Order, Planned, Playback, Reason, Refused, ShownPart, State, VatsMenu, message,
};
use crate::{menu::Reach, movie::Value, names::GameMenu};

impl VatsMenu {
    /// Lets the plan happen.
    pub(super) fn begin_playback<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let host = &mut *reach.engine;
        host.begin_playback(self.peeks);
        host.remove_keys(Context::Vats);
        host.add_keys(Context::VatsPlayback);
        host.order(Order::AimAtPlan);
        host.clear_plan();
        self.show_plan(false, reach);
        self.tell(reach, "ShowPlaybackButtons", &[]);
        let host = &mut *reach.engine;
        host.order(Order::Highlight(None));
        if let Some(layer) = self.layer {
            host.layers().set_actions(layer, Actions::LOOKING, false, Sender::Menu);
        }
        host.order(Order::HandOverCamera { shows_attacks: !self.peeks });
    }

    /// Plans an attack at the chosen part.
    pub(super) fn plan<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let (Some(_), Some(part)) = (self.chosen(), self.part) else { return };
        let Some(chance) = self.parts.get(part).map(ShownPart::chance) else { return };
        let host = &mut *reach.engine;
        if self.is_restricted {
            host.order(Order::Tell(Notice::Restricted));
            return;
        }
        match host.plan(part, chance) {
            Ok(()) => {
                self.show_plan(true, reach);
                reach.engine.play("UIVATSMove");
            }
            Err(Refused { reason: Some(Reason::Full), .. }) => {}
            Err(Refused { reason, is_too_expensive }) => {
                match reason {
                    Some(Reason::NoBullets) => host.order(Order::Tell(Notice::NoBullets)),
                    Some(Reason::NoChance) => host.order(Order::Tell(Notice::NoChance)),
                    Some(Reason::Full) | None => {}
                }
                if is_too_expensive {
                    host.order(Order::FlashActionPoints);
                }
                host.play("UIVATSInsufficientAP");
            }
        }
    }

    /// Takes back what was planned last, or closes the menu if nothing is planned.
    pub(super) fn take_back<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        if reach.engine.take_back() {
            self.show_plan(true, reach);
            reach.engine.play("UIMenuCancel");
        } else {
            reach.engine.messages().push(message(GameMenu::Vats, MessageKind::Hide));
        }
    }

    /// Carries out what is planned.
    pub(super) fn accept<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        if self.chosen().is_some() && !reach.engine.planned().is_empty() {
            self.go_to(State::Showing, reach);
        }
    }

    pub(super) fn use_critical<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let can = self.state == State::Showing && reach.engine.critical().is_ready();
        if can && reach.engine.use_critical() {
            reach.engine.order(Order::ShowCritical);
            if !reach.engine.critical().is_ready() {
                self.tell(reach, "DisableCriticalButton", &[]);
            }
        }
    }

    /// Shows what is planned for the target: on its parts, on the meter for its health, and on the one for action points.
    /// With `and_next`, its health is shown as after one more attack.
    pub(super) fn show_plan<E: Host>(&mut self, and_next: bool, reach: &mut Reach<'_, E>) {
        let host = &mut *reach.engine;
        let mut places = Vec::new();
        if let Some(target) = self.chosen() {
            let planned = host.planned().into_iter().filter(|planned| planned.target == target.key);
            let place = |planned: Planned| self.parts.iter().position(|part| part.kind == planned.part);
            places.extend(planned.filter_map(place).map(|place| Value::from(place as u32)));
            let health = host.foresee(self.part.filter(|_| and_next));
            host.order(Order::ShowTarget(Some(target.key)));
            host.order(Order::ShowHealth(Some(health)));
        } else {
            host.order(Order::ShowTarget(None));
            host.order(Order::ShowHealth(None));
        }
        let places = reach.movie.create_array(&places);
        self.tell(reach, "RefreshActionDisplay", &[places]);
        self.mark_costs(reach.engine);
    }

    /// Shows what the plan costs, and keeps the player from using a stimpak for which nothing would be left.
    pub(super) fn mark_costs(&self, host: &mut impl Host) {
        let player = host.player();
        let mut left = player.action_points;
        let is_planning = player.most_action_points > 0.0 && self.state != State::Showing;
        if is_planning {
            left = host.costs().iter().fold(left, |left, cost| left - cost);
        }
        host.order(Order::AllowStimpaks(left > host.settings().stimpak_cost));
        host.order(Order::MarkCosts { is_planning });
    }

    /// Shows who is attacked, and what the player can still do about it.
    pub(super) fn follow_playback<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let host = &mut *reach.engine;
        let Playback { shown, count, useful, can_be_critical } = host.playback();
        if let Some(shown) = shown {
            host.order(Order::ShowTarget(shown.target));
            host.order(Order::ShowHealth(None));
            if self.shown != Some(shown.number) && shown.is_free_critical {
                host.order(Order::ShowCritical);
            }
        }
        self.shown = shown.map(|shown| shown.number);

        let celebration = match host.take_celebration() {
            Some(Celebration::Critical) => Some(("ApplyCritical", "UIVATSCriticalExecuted")),
            Some(Celebration::FourLeafClover) => Some(("ShowFourLeafClip", "UIPerkFourLeafCloverFill")),
            None => None,
        };
        if let Some((function, sound)) = celebration {
            self.tell(reach, function, &[]);
            reach.engine.play(sound);
            self.set_celebrating(true, reach.engine);
        }

        let Critical { charge, saved, full } = reach.engine.critical();
        let whole = saved as f32 * full + charge;
        let (before, saved_before) = std::mem::replace(&mut self.critical, (whole, saved));
        let is_new = before < full && whole >= full || saved != 0 && saved_before == 0;
        let is_used = before >= full && whole < full && saved == 0;
        if can_be_critical && is_new {
            self.tell(reach, "EnableCriticalButton", &[]);
            if std::mem::take(reach.engine.announces_critical()) {
                reach.engine.play("UIVATSCriticalAvailable");
            }
        } else if !can_be_critical || is_used {
            self.tell(reach, "DisableCriticalButton", &[]);
        }
        if useful == 0 || count == 1 {
            self.tell(reach, "DisableAbortButton", &[]);
        }
    }

    pub(super) fn set_celebrating(&mut self, is_celebrating: bool, host: &mut impl Host) {
        if self.is_celebrating != is_celebrating {
            self.is_celebrating = is_celebrating;
            host.order(Order::Celebrating(is_celebrating));
        }
    }
}
