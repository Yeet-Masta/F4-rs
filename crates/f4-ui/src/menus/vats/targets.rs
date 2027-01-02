//! Choosing targets and their parts: with keys, sticks and the mouse, and by looking at them.

use super::{Dropped, Host, LIST, Look, Notice, Order, Portrait, Search, Settings, ShownPart, State, Target, VatsMenu};
use crate::{
    menu::Reach,
    movie::Value,
    objects::{self, color::Tint},
};

impl VatsMenu {
    /// The target that is chosen.
    pub(super) fn chosen(&self) -> Option<Target> {
        self.targets.get(self.target?).copied()
    }

    pub(super) fn look_at_target(&self, seconds: f32, host: &mut impl Host) {
        if let Some(target) = self.chosen() {
            host.order(Order::Look(Look::Target(target.key), seconds));
        }
    }

    /// Chooses a target, and shows its parts.
    pub(super) fn choose_target<E: Host>(&mut self, place: usize, reach: &mut Reach<'_, E>) {
        /// How long the camera takes, in seconds.
        const TURNING: f32 = 0.5;

        let Some(&target) = self.targets.get(place).filter(|_| self.target != Some(place)) else { return };
        self.target = Some(place);
        self.part = None;
        self.timers.target = 0.0;
        self.tell(reach, "SetSelectedPart", &[u32::MAX.into()]);
        self.remove_parts(reach);
        let portrait = reach.engine.describe(target.key);
        self.is_restricted = portrait.is_restricted;
        let root = self.root.clone();
        for part in &portrait.parts {
            let mut shown = ShownPart::new(part);
            if let Some(root) = root.as_ref().filter(|_| !portrait.is_restricted) {
                shown.show(part, root, self, reach);
            }
            self.parts.push(shown);
        }
        reach.engine.order(Order::ShowTarget(Some(target.key)));
        if !self.parts.is_empty() {
            self.choose_part(0, reach);
        }
        self.show_parts(!portrait.is_restricted, reach);
        self.show_insight(&portrait, reach);
        self.tell(reach, "UpdateTargetInfo", &[]);
        self.show_plan(true, reach);
        reach.engine.play("UIVATSSelectTarget");
        if self.state != State::Looking {
            self.look_at_target(TURNING, reach.engine);
        }
    }

    pub(super) fn remove_parts<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let Some(root) = self.root.clone() else { return };
        if let Value::Object(list) = reach.movie.member(&root, LIST) {
            objects::clear(reach.movie, &list);
        }
        for part in std::mem::take(&mut self.parts) {
            part.remove(&root, self, reach);
        }
        self.part = None;
        self.timers.chances = reach.engine.settings().chance_pause;
    }

    pub(super) fn show_parts<E: Host>(&self, is_shown: bool, reach: &mut Reach<'_, E>) {
        self.parts.iter().for_each(|part| part.set_shown(is_shown, reach));
    }

    /// Shows the level and the resistances of a target to a player with the perk for it.
    pub(super) fn show_insight<E: Host>(&mut self, portrait: &Portrait, reach: &mut Reach<'_, E>) {
        let list = self.root.as_ref().map(|root| reach.movie.member(root, "ResistanceData"));
        let Some(Value::Object(list)) = list.filter(|_| self.resistances.is_some()) else { return };
        objects::clear(reach.movie, &list);
        if let Some(insight) = &portrait.insight {
            let colors = reach.engine.colors();
            let tint = if portrait.is_hostile { Tint::Warning } else { Tint::Hud };
            for clip in [&mut self.resistances, &mut self.resistance_brackets].into_iter().flatten() {
                clip.paint(reach.movie, tint, 1.0, &colors);
            }
            self.tell(reach, "SetTargetLevel", &[insight.level.into()]);
            for resistance in &insight.resistances {
                let Value::Object(entry) = reach.movie.create_object(None) else { continue };
                let amount = Value::from(resistance.amount).integer();
                reach.movie.set_member(&entry, "text", amount.into());
                reach.movie.set_member(&entry, "damageType", resistance.kind.into());
                reach.movie.set_member(&entry, "bImmune", resistance.is_immune.into());
                objects::push(reach.movie, &list, entry.into());
            }
        }
        self.tell(reach, "SetResistancesVisible", &[portrait.insight.is_some().into()]);
    }

    /// Goes to the target beside the one that is chosen.
    pub(super) fn cycle_target<E: Host>(&mut self, to_the_right: bool, reach: &mut Reach<'_, E>) {
        let count = self.targets.len();
        if count == 0 {
            return;
        }
        // To the left of no target is the one before the last.
        let chosen = self.target.map_or(count * 2 - 1, |chosen| chosen + count);
        self.go_to(State::Choosing, reach);
        self.choose_target(if to_the_right { chosen + 1 } else { chosen - 1 } % count, reach);
    }

    /// Goes to the part after the one that is chosen, or to the one before it.
    pub(super) fn cycle_part<E: Host>(&mut self, forward: bool, reach: &mut Reach<'_, E>) {
        let count = self.parts.len();
        if count < 2 || self.chosen().is_none() {
            return;
        }
        let chosen = self.part.map_or(count * 2 - 1, |chosen| chosen + count);
        self.choose_part(if forward { chosen + 1 } else { chosen - 1 } % count, reach);
        self.go_to(State::Choosing, reach);
        reach.engine.order(Order::Burst);
    }

    pub(super) fn choose_part<E: Host>(&mut self, part: usize, reach: &mut Reach<'_, E>) {
        self.is_at_part = false;
        if part >= self.parts.len() || self.part == Some(part) {
            return;
        }
        reach.engine.order(Order::Highlight(None));
        self.set_part_chosen(false, reach);
        self.part = Some(part);
        self.set_part_chosen(true, reach);
        reach.engine.order(Order::Highlight(Some(part)));
        reach.engine.play("UIVATSSelectPart");
        self.show_plan(true, reach);
        self.tell(reach, "SetSelectedPart", &[(part as u32).into()]);
    }

    /// Tells the movie clip of the chosen part whether it is the chosen one.
    pub(super) fn set_part_chosen<E: Host>(&mut self, is_chosen: bool, reach: &mut Reach<'_, E>) {
        let object = self.part.and_then(|part| self.parts.get(part)).and_then(ShownPart::object);
        if let Some(object) = object {
            reach.invoke(self, &object, "SetSelected", &[is_chosen.into()]);
        }
    }

    /// Finds out now and then who is there, and how much one sees of the parts of the target.
    pub(super) fn follow_targets<E: Host>(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        let Settings { search_pause, measure_pause, .. } = *reach.engine.settings();
        self.timers.search += seconds;
        let is_time = self.timers.search >= search_pause;
        if is_time {
            self.timers.search = 0.0;
            if reach.engine.search_state() == Search::Empty {
                reach.engine.search(false);
            }
        }
        match reach.engine.search_state() {
            Search::Waiting => {}
            Search::Empty if !is_time => {}
            Search::Empty | Search::Done { .. } => self.take_targets(reach),
        }

        self.timers.chances += seconds;
        self.timers.measure += seconds;
        if self.timers.measure >= measure_pause {
            self.timers.measure = 0.0;
            if !self.parts.is_empty() {
                reach.engine.order(Order::Measure);
            }
        }
    }

    /// Takes over whom the search has found.
    pub(super) fn take_targets<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let chosen = self.chosen().map(|target| target.key);
        self.targets = reach.engine.take_targets(chosen);
        let kept = chosen.filter(|&chosen| reach.engine.is_valid(chosen));
        self.target = kept.and_then(|kept| self.targets.iter().position(|target| target.key == kept));
        if self.target.is_none() {
            if let Some(leftmost) = self.targets.first() {
                // The original takes the place in which the leftmost target was found for its place from left to right, so
                // that it chooses anybody.
                self.choose_target(leftmost.found, reach);
            } else {
                self.go_to(State::Looking, reach);
                self.show_parts(false, reach);
                reach.engine.order(Order::Highlight(None));
                self.remove_parts(reach);
            }
        }
        let Dropped { is_any, too_far } = reach.engine.drop_lost();
        (0..too_far).for_each(|_| reach.engine.order(Order::Tell(Notice::TooFar)));
        if is_any {
            self.show_plan(true, reach);
        }
    }

    pub(super) fn go_on_choosing<E: Host>(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        self.timers.target += seconds;
        reach.engine.order(Order::TurnPlayer);
        if let Some(target) = self.chosen() {
            reach.engine.order(Order::LightTarget(target.key));
        }
        self.show_hidden_part(reach.engine);
        if let (Some(direction), Some(chosen)) =
            (self.target_stick.direction().filter(|_| self.targets.len() > 1), self.target)
        {
            if let Some(next) = reach.engine.target_towards(chosen, direction) {
                self.choose_target(next, reach);
                self.target_stick.set_acted(true);
            }
        } else if let Some([right, up]) = self.part_stick.direction() {
            let before = self.part;
            let angle = reach.engine.settings().stick_angle;
            self.tell(reach, "ProcessPartSelectionInput", &[right, up, angle].map(Value::from));
            self.part_stick.set_acted(before != self.part);
        }
    }

    /// Turns the camera to the chosen part, if that is at the edge of the screen for a while, or if the player strikes.
    pub(super) fn show_hidden_part(&mut self, host: &mut impl Host) {
        /// How far from the middle of the screen the edge begins, where the screen is 1 wide.
        const EDGE: f32 = 0.4;

        let Some(part) = self.part.filter(|&part| part < self.parts.len() && !self.is_at_part) else { return };
        let Some(place) = host.place_of(part) else { return };
        let Settings { patience, turning, .. } = *host.settings();
        let is_at_edge = place.is_ahead && place.position.iter().any(|share| (share - 0.5).abs() > EDGE);
        if self.strikes || is_at_edge && self.timers.target >= patience {
            host.order(Order::Look(Look::Part(part), turning));
            self.is_at_part = true;
        }
    }

    /// Chooses whoever is in the middle of the picture.
    pub(super) fn go_on_looking<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        if let (Some(_), Some(faced)) = (self.target, reach.engine.faced_target()) {
            self.choose_target(faced, reach);
        }
        if let Some(target) = self.chosen().filter(|_| !self.wants_to_look) {
            reach.engine.order(Order::LightTarget(target.key));
            if self.part_stick.direction().is_some() {
                self.go_to(State::Choosing, reach);
            }
        }
    }

    /// Tells the movie where the parts are on the screen, and how likely the player hits them.
    pub(super) fn place_parts<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        /// What the movie gets for a part behind the camera.
        const BEHIND: f32 = -1.0;

        if let Some(target) = self.chosen() {
            reach.engine.order(Order::Focus(target.key));
        }
        if self.parts.is_empty() {
            return;
        }
        let mut places = Vec::new();
        for part in 0..self.parts.len() {
            let object = reach.movie.create_object(None);
            if let (Value::Object(object), Some(place)) = (&object, reach.engine.place_of(part)) {
                let [right, up] = place.position;
                let [x, y] = if place.is_ahead { [right, 1.0 - up] } else { [BEHIND; 2] };
                reach.movie.set_member(object, "x", x.into());
                reach.movie.set_member(object, "y", y.into());
            }
            places.push(object);
        }
        let places = reach.movie.create_array(&places);
        self.tell(reach, "UpdatePartPositions", &[places]);
        if self.chosen().is_some() && self.is_restricted {
            return;
        }
        for part in 0..self.parts.len() {
            if let Some(chance) = self.parts[part].take_news() {
                self.tell(reach, "SetPartChanceToHit", &[(part as f32).into(), chance.into()]);
            }
        }
    }

    /// Works out anew how well the player can hit the parts.
    pub(super) fn aim(&mut self, host: &mut impl Host) {
        if !matches!(self.state, State::Showing | State::Leaving | State::Ending | State::Over) {
            let is_time = self.timers.chances >= host.settings().chance_pause;
            if is_time {
                self.timers.chances = 0.0;
            }
            for (number, part) in self.parts.iter_mut().enumerate() {
                part.take(&host.aim(number), is_time);
            }
        }
    }

    /// Chooses the part at the mouse. At the edge of the screen, that is the first one beyond it.
    pub(super) fn follow_mouse<E: Host>(&mut self, mouse: [i32; 2], reach: &mut Reach<'_, E>) {
        if self.state != State::Choosing {
            return;
        }
        let host = &*reach.engine;
        let Settings { mouse_edge, mouse_precision, .. } = *host.settings();
        let edge = mouse_edge.cast_signed();
        let [width, height] = host.screen().map(u32::cast_signed);
        let [x, y] = mouse;
        let beyond: Option<fn([f32; 2]) -> bool> = if y < edge {
            Some(|[_, up]| up > 1.0)
        } else if y >= height - edge {
            Some(|[_, up]| up < 0.0)
        } else if x < edge {
            Some(|[right, _]| right < 0.0)
        } else if x >= width - edge {
            Some(|[right, _]| right > 1.0)
        } else {
            None
        };
        let mut parts = (0..self.parts.len()).filter_map(|part| Some((part, host.place_of(part)?)));
        let found = if let Some(is_beyond) = beyond {
            parts.find(|(_, place)| is_beyond(place.position)).map(|(part, _)| part)
        } else {
            let near = parts.map(|(part, _)| (part, host.nearness(part, mouse)));
            let near = near.filter(|&(_, nearness)| nearness > mouse_precision);
            near.reduce(|best, next| if next.1 > best.1 { next } else { best }).map(|(part, _)| part)
        };
        if let Some(part) = found.filter(|&part| self.part != Some(part)) {
            self.choose_part(part, reach);
            reach.engine.order(Order::Burst);
        }
    }

    /// Chooses the target at the mouse, or plans an attack if there is no other.
    pub(super) fn click<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        /// Below this are the buttons.
        const WITHOUT_BUTTONS: f32 = 0.9;

        let mouse = reach.cursor.position();
        if let Some(target) = reach.engine.target_at(mouse).filter(|&target| self.target != Some(target)) {
            self.choose_target(target, reach);
        } else if (mouse[1] as f32 / reach.engine.screen()[1] as f32) < WITHOUT_BUTTONS {
            self.plan(reach);
        }
    }
}
