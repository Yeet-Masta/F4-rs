//! What the keys do while the player builds.

use f4_core::name::Name;
use f4_forms::{Link, part::Recipe};
use f4_platform::input::layers::{Actions, Sender};
use f4_world::ReferenceKey;

use super::{
    WorkshopMenu,
    host::{Axis, Deed, Hand, Host, Life, Moment, Notice, Row, Side, Situation, Thing, Traits},
    shelf::Way,
};
use crate::{
    menu::{Action, Reach},
    menus::caravan::Purpose,
    movie::Value,
};

/// Names of actions.
mod key {
    pub const ZOOM_IN: &str = "ZoomIn";
    pub const ZOOM_OUT: &str = "ZoomOut";
    pub const TURN_LEFT: &str = "LTrigger";
    pub const TURN_RIGHT: &str = "RTrigger";
    /// While it is down, the keys for walking go through the tree.
    pub const USE_WALKING: &str = "AlternateControlsKey";
    pub const CANCEL: &str = "Cancel";
    pub const ACCEPT: &str = "Accept";
    pub const ACTIVATE: &str = "Activate";
    /// Scraps something, or sends somebody to another settlement.
    pub const SCRAP: &str = "XButton";
    /// Fixes a wire.
    pub const WIRE: &str = "YButton";
    /// Marks ingredients, or sends somebody with a caravan.
    pub const MARK: &str = "RShoulder";
    /// Lets the left stick move a thing up and down.
    pub const LIFT: &str = "LShoulder";
    pub const CLOSE: &str = "CloseMenu";
}

/// Where the player goes in the tree, each with the name of its own key and that of the one for walking.
const UP: [&str; 2] = ["Up", "Forward"];
const DOWN: [&str; 2] = ["Down", "Back"];
const LEFT: [&str; 2] = ["Left", "StrafeLeft"];
const RIGHT: [&str; 2] = ["Right", "StrafeRight"];

/// Sounds of things without sounds of their own.
const PICKED_UP: &str = "UIWorkshopModeItemPickUpGeneric";
const PUT_DOWN: &str = "UIWorkshopModeItemPutDownGeneric";
const FAILED: &str = "UIWorkshopModeItemPutDownFail";

/// What the menu remembers of the keys.
#[derive(Debug, Default)]
pub(super) struct Hold {
    /// The key for the tree that is down. Others do nothing meanwhile.
    direction: Option<Name>,
    /// How long the keys to the left and to the right were down when they last did something.
    repeated_at: [f32; 2],
    /// Whether the keys for walking go through the tree.
    uses_walking: bool,
    /// Whether sticks and mouse move the thing, and not the player.
    is_adjusting: bool,
    /// Whether the left stick moves it up and down.
    is_lifting: bool,
    /// Whether the thing keeps its place until a stick is let go.
    keeps_place: bool,
    /// Whether letting go of the key does nothing, as it did something while it was down.
    is_used_up: bool,
    /// Whether the key that closes the menu went down in it. It can still be down from opening it.
    has_pressed_close: bool,
    /// What the player looked at when a stick was last moved, once one was.
    looked_at: Option<Option<ReferenceKey>>,
}

fn is_down(action: &Action) -> bool {
    action.value != 0.0
}

/// The sound of a recipe, for taking up or putting down what it builds.
fn play_sound(host: &mut impl Host, recipe: Option<Link<Recipe>>, is_taken: bool, usual: &str) {
    let sounds = recipe.and_then(|recipe| host.forms().get(recipe)).map(|recipe| &recipe.data.sounds);
    let sound = sounds.and_then(|sounds| if is_taken { sounds.pick_up } else { sounds.put_down });
    match sound {
        Some(sound) => host.play_form(sound.id),
        None => host.play(usual),
    }
}

fn can_build(host: &impl Host) -> bool {
    host.rows().get(host.row()).and_then(Row::chosen_place).is_some_and(|place| host.available(place) != 0)
}

fn chosen_recipe(host: &impl Host) -> Option<Link<Recipe>> {
    host.rows().get(host.row()).and_then(Row::chosen_place)?.recipe
}

impl WorkshopMenu {
    /// Takes a key that goes down, is down, or goes up.
    pub(super) fn press<E: Host>(&mut self, action: &Action, reach: &mut Reach<'_, E>) {
        self.zoom(action, reach);
        // The menu itself forbids walking, so that those keys count also if they are forbidden.
        let is = |name: &str| !action.is_forbidden && *action.name == *name;
        let share = if self.hold.is_adjusting { 0.5 } else { 1.0 };
        if is(key::TURN_RIGHT) || is(key::TURN_LEFT) {
            let is_clockwise = is(key::TURN_LEFT);
            let (by, is_press) = (action.value * share, action.is_new());
            reach.engine.perform(Deed::Turn { is_clockwise, by, is_press });
        } else if is(key::USE_WALKING) {
            self.use_walking(action, reach);
        } else if self.navigate(action, reach) {
        } else if self.hold.direction == Some(action.name) && action.is_released() {
            self.hold.direction = None;
        } else if is(key::CANCEL) && action.is_new() {
            self.cancel(reach);
        } else if is(key::ACCEPT) || *action.name == *key::ACTIVATE {
            if action.is_released() {
                self.accept(reach);
            } else {
                self.hold_accept(action.held, reach);
            }
        } else if is(key::SCRAP) {
            if action.is_released() {
                Self::scrap_or_send(reach.engine);
            }
            self.show_card(false, reach);
        } else if is(key::MARK) && action.is_new() {
            self.mark_or_send(reach);
        } else if is(key::CLOSE) {
            self.leave(action, reach.engine);
        } else if is(key::WIRE) {
            if action.is_released() {
                self.fix_wire(reach);
            }
        } else if is(key::LIFT) {
            self.hold.is_lifting = !action.is_released() && self.hold.is_adjusting;
        }
        if action.is_released() {
            self.show_buttons(reach);
            self.show_title(reach);
        }
    }

    fn zoom<E: Host>(&self, action: &Action, reach: &mut Reach<'_, E>) {
        let axis = if self.hold.is_adjusting { Axis::Vertical } else { Axis::Away };
        for (name, is_forward) in [(key::ZOOM_OUT, false), (key::ZOOM_IN, true)] {
            if *action.name == *name {
                reach.engine.perform(Deed::Shift { axis, is_forward, by: 1.0 });
            }
        }
    }

    fn use_walking<E: Host>(&mut self, action: &Action, reach: &mut Reach<'_, E>) {
        if action.is_new() || action.is_released() {
            self.hold.uses_walking = action.is_new();
            self.hold.direction = None;
            self.hold.repeated_at = [0.0; 2];
            if let Some(layer) = self.layer {
                let can_walk = !self.hold.uses_walking;
                reach.engine.layers().set_actions(layer, Actions::MOVEMENT, can_walk, Sender::Menu);
            }
        }
    }

    /// Goes through the tree, if this is a key for that. Says whether it is.
    fn navigate<E: Host>(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        let is = |[own, walking]: [&str; 2]| {
            !action.is_forbidden && *action.name == *own || self.hold.uses_walking && *action.name == *walking
        };
        let is_free = self.hold.direction.is_none();
        for (names, way) in [(UP, Way::Deeper), (DOWN, Way::Back)] {
            if is_free && action.is_new() && is(names) {
                if reach.engine.moment().can_navigate() {
                    self.hold.direction = Some(action.name);
                    match way {
                        Way::Deeper => self.go_deeper(reach),
                        Way::Back => self.go_back(reach),
                    }
                }
                return true;
            }
        }
        for (names, side) in [(LEFT, Side::Left), (RIGHT, Side::Right)] {
            let is_same = self.hold.direction.is_some_and(|name| names.iter().any(|other| *name == **other));
            let waited = action.held - self.hold.repeated_at[side as usize];
            let is_due = action.is_new() || is_down(action) && waited > reach.engine.settings().repeat_time;
            if (is_free || is_same) && is(names) && is_due {
                self.go_sideways(side, action, reach);
                return true;
            }
        }
        false
    }

    fn go_sideways<E: Host>(&mut self, side: Side, action: &Action, reach: &mut Reach<'_, E>) {
        let moment = reach.engine.moment();
        if !moment.can_navigate() || moment.is(Situation::IS_LOADING) {
            return;
        }
        if !moment.is(Situation::IS_MOVING) && !moment.is(Situation::IS_BUILDING) {
            reach.engine.perform(Deed::Forget);
        }
        let could_build = can_build(reach.engine);
        self.hold.direction = Some(action.name);
        self.hold.repeated_at[side as usize] = action.held;
        let has_moved = reach.engine.step(side);
        if can_build(reach.engine) != could_build {
            Self::hold_chosen(reach.engine);
        }
        if has_moved {
            if reach.engine.row() > 0 {
                self.show_card(false, reach);
            }
            self.show_title(reach);
            self.shelf.change_column(side, &reach.engine.settings());
            self.tell(reach, "Animate", &[(side == Side::Right).into()]);
            self.fill_shelf(reach);
        }
        reach.engine.play("UIWorkshopModeMenuHorizontal");
    }

    /// Goes to the row below what is chosen.
    fn go_deeper<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        if !reach.engine.moment().can_navigate() {
            return;
        }
        let (rows, next) = (reach.engine.rows(), reach.engine.row() + 1);
        if let Some(place) = rows.get(next).and_then(Row::chosen_place) {
            reach.engine.go_to(next);
            self.tell(reach, "SetItemIsNew", &[place.origin.number().into()]);
            self.change_row(Some(Way::Deeper), reach);
            self.fill_shelf(reach);
            Self::hold_chosen(reach.engine);
            if !place.has_row && self.size >= 1.0 {
                reach.engine.show_notice(Notice::WouldBeTooMuch);
            }
        }
        reach.engine.play("UIWorkshopModeMenuVerticalForward");
        self.show_card(false, reach);
        self.show_title(reach);
    }

    /// Goes back to the row before. What the player builds goes away.
    fn go_back<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let moment = reach.engine.moment();
        if !moment.can_navigate() {
            return;
        }
        let way = reach.engine.row().checked_sub(1).map(|row| {
            reach.engine.go_to(row);
            Way::Back
        });
        self.change_row(way, reach);
        Self::let_go(reach.engine, &moment);
        self.fill_shelf(reach);
        self.show_card(false, reach);
        self.show_title(reach);
        reach.engine.play("UIWorkshopModeMenuVerticalBackward");
    }

    fn change_row<E: Host>(&mut self, way: Option<Way>, reach: &mut Reach<'_, E>) {
        self.shelf.change_row(way, &reach.engine.settings());
        // The movie shows other brackets for the first row.
        if let Some(way) = way {
            let filter: u32 = if way == Way::Deeper { 2 } else { 1 };
            self.set(reach, "filter", Value::Unsigned(filter));
        }
    }

    /// Ends what the player does with something.
    fn let_go(host: &mut impl Host, moment: &Moment) {
        if moment.is(Situation::IS_BUILDING) {
            host.perform(Deed::ToggleBuilding);
        } else if moment.is(Situation::IS_MOVING) {
            host.perform(Deed::PutBack);
        }
        host.perform(Deed::Forget);
    }

    fn cancel<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let moment = reach.engine.moment();
        if moment.holds_wire() {
            reach.engine.perform(Deed::UseWireKeys(false));
        }
        if moment.is(Situation::IS_COMMANDING) {
            reach.engine.perform(Deed::EndCommand);
        } else if moment.is(Situation::IS_BUILDING) {
            reach.engine.perform(Deed::ToggleBuilding);
            self.go_back(reach);
        } else if moment.is(Situation::IS_MOVING) {
            reach.engine.perform(Deed::PutBack);
        } else if moment.is(Situation::CAN_STORE) {
            reach.engine.perform(Deed::AskToStore);
        } else {
            self.go_back(reach);
        }
        self.show_card(false, reach);
    }

    /// The key that does most things went up.
    fn accept<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        if std::mem::take(&mut self.hold.is_used_up) {
            return;
        }
        let moment = reach.engine.moment();
        let (is_building, is_moving) = (moment.is(Situation::IS_BUILDING), moment.is(Situation::IS_MOVING));
        let somebody = moment.looked_at.as_ref().filter(|thing| matches!(thing.life, Life::Alive | Life::Down));
        if let Some(somebody) = somebody {
            if !somebody.is(Traits::CAN_BE_TOLD) {
                return reach.engine.show_notice(Notice::CannotBeTold);
            }
            reach.engine.perform(Deed::BeginCommand);
        } else if moment.is(Situation::IS_COMMANDING) {
            reach.engine.perform(Deed::Command);
        } else if self.hold.is_adjusting {
            self.adjust(false, reach.engine);
            self.hold.is_lifting = false;
            self.hold.keeps_place = true;
        } else if !is_building
            && !is_moving
            && let Some(held) = &moment.held
        {
            return self.take_up(held, reach);
        } else if !is_building && is_moving {
            Self::put_down(&moment, reach.engine);
        } else if !is_building && can_build(reach.engine) {
            Self::begin_building(&moment, reach.engine);
        } else if is_building && !moment.holds_wire() {
            return self.build_one(reach);
        } else {
            return self.go_deeper(reach);
        }
        self.show_card(false, reach);
    }

    /// Lets sticks and mouse move the thing, or the player again.
    fn adjust(&mut self, is_adjusting: bool, host: &mut impl Host) {
        host.perform(Deed::HoldStill(is_adjusting));
        host.perform(Deed::KeepPlace(is_adjusting));
        self.hold.is_adjusting = is_adjusting;
    }

    /// Takes up what the player looks at, or asks whether it is to be repaired.
    fn take_up<E: Host>(&mut self, held: &Thing, reach: &mut Reach<'_, E>) {
        let can_select =
            held.is(Traits::CAN_SELECT) && held.is_any(Traits::IS_WIRE | Traits::HAS_RECIPE | Traits::IS_ITEM);
        let is_lost = held.is(Traits::NEEDS_REPAIR) && !held.can_be_repaired();
        if can_select && !is_lost && !reach.engine.ask_to_repair() {
            reach.engine.perform(Deed::Move { with_all: false });
            self.show_card(false, reach);
            // The original has the sound for putting things down here.
            play_sound(reach.engine, held.recipe, true, PUT_DOWN);
        }
    }

    fn put_down(moment: &Moment, host: &mut impl Host) {
        if !moment.is(Situation::CAN_PLACE) {
            return host.play(FAILED);
        }
        host.perform(Deed::Move { with_all: false });
        if host.moment().holds_wire() {
            host.build();
        }
        play_sound(host, moment.held.as_ref().and_then(|held| held.recipe), false, PUT_DOWN);
    }

    fn begin_building(moment: &Moment, host: &mut impl Host) {
        if moment.is_full() {
            host.play(FAILED);
            host.perform(Deed::PutBack);
        } else if moment.is(Situation::CAN_PLACE) {
            let recipe = chosen_recipe(host);
            host.perform(Deed::ToggleBuilding);
            play_sound(host, recipe, true, PICKED_UP);
        }
    }

    /// Puts down what the player builds, and holds the next one.
    fn build_one<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let host = &mut *reach.engine;
        let recipe = chosen_recipe(host);
        if host.build() {
            host.perform(Deed::ResetOffset);
            let next = if host.moment().is_full() { Deed::PutBack } else { Deed::HoldNext { is_wire: false } };
            host.perform(next);
            play_sound(host, recipe, false, PUT_DOWN);
            self.show_ratings(reach);
        } else {
            host.play(FAILED);
        }
        let moment = reach.engine.moment();
        if moment.is_full() || !can_build(reach.engine) {
            Self::let_go(reach.engine, &moment);
        }
        self.fill_shelf(reach);
        self.show_card(false, reach);
    }

    /// The key that does most things is down for so many seconds.
    fn hold_accept<E: Host>(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        /// From when on the thing can be moved by hand, and when everything that touches it comes along.
        const UNTIL_ADJUSTING: f32 = 0.25;
        const UNTIL_ALL: f32 = 1.0;

        let moment = reach.engine.moment();
        if moment.looked_at.as_ref().is_some_and(Thing::is_actor) {
            return;
        }
        let has_something = moment.is(Situation::IS_BUILDING) || moment.is(Situation::IS_MOVING);
        if has_something && !self.hold.is_adjusting && !self.hold.is_used_up && seconds > UNTIL_ADJUSTING {
            self.adjust(true, reach.engine);
        }
        let can_take_all = moment.is(Situation::CAN_SELECT_ALL) && !moment.is(Situation::CAN_ONLY_SCRAP);
        if !has_something && !self.hold.is_used_up && seconds > UNTIL_ALL && can_take_all {
            reach.engine.perform(Deed::Move { with_all: true });
            reach.engine.perform(Deed::TakeAll);
            self.hold.is_used_up = true;
        }
        self.show_card(false, reach);
    }

    fn scrap_or_send(host: &mut impl Host) {
        let moment = host.moment();
        let looked_at = moment.looked_at.as_ref();
        if looked_at.is_some_and(|thing| thing.is(Traits::CAN_MOVE) && !matches!(thing.life, Life::Down | Life::Dead)) {
            return host.perform(Deed::AskForSettlement(Purpose::Home));
        }
        if !moment.is(Situation::IS_BUILDING) {
            host.perform(Deed::AskToScrap);
        }
        if looked_at.is_some_and(|thing| matches!(thing.life, Life::Alive | Life::Down)) {
            host.show_notice(Notice::CannotMove);
        }
    }

    fn mark_or_send<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let host = &mut *reach.engine;
        if self.hold.is_adjusting {
            return host.perform(Deed::Recenter);
        }
        let moment = host.moment();
        if moment.looked_at.as_ref().is_some_and(|thing| thing.is(Traits::CAN_LEAD_CARAVAN)) {
            // Without the perk nothing is heard or seen, as the original plays the text about it as if it was a sound.
            if moment.leader_ranks > 0 {
                host.perform(Deed::AskForSettlement(Purpose::Caravan));
            }
        } else if chosen_recipe(host).is_some() {
            Self::change_tags(host);
            self.show_card(false, reach);
        } else {
            host.show_notice(Notice::CannotLeadCaravan);
        }
    }

    fn leave(&mut self, action: &Action, host: &mut impl Host) {
        if host.moment().is(Situation::IS_MOVING) {
            host.perform(Deed::PutBack);
        }
        self.hold.has_pressed_close |= action.is_new();
        if action.is_released() && self.hold.has_pressed_close {
            host.perform(Deed::Leave);
        }
    }

    /// Begins a wire, or fixes its other end.
    fn fix_wire<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let host = &mut *reach.engine;
        let moment = host.moment();
        let has_connection = moment.is(Situation::HAS_CONNECTION);
        if moment.held.as_ref().is_some_and(|held| held.is(Traits::TAKES_WIRES)) {
            if !host.has_copper() {
                return host.show_notice(Notice::NotEnoughCopper);
            }
            host.perform(Deed::BeginWire);
            host.perform(Deed::ToggleBuilding);
            host.perform(Deed::HoldNext { is_wire: true });
            host.build();
            self.show_card(true, reach);
        } else if has_connection && moment.is(Situation::IS_MOVING) && moment.holds_wire() {
            if moment.is(Situation::CAN_PLACE) {
                host.perform(Deed::Move { with_all: false });
                host.build();
                host.play(PUT_DOWN);
            } else {
                host.play(FAILED);
            }
        } else if has_connection {
            host.build();
            self.show_card(true, reach);
            let moment = reach.engine.moment();
            Self::let_go(reach.engine, &moment);
        }
    }

    /// Moves the thing with a stick or the mouse, if the player does that now.
    pub(super) fn feel<E: Host>(&mut self, hand: Hand, reach: &mut Reach<'_, E>) {
        /// How many steps a pixel of the mouse is.
        const PER_PIXEL: f32 = 0.05;

        let moment = reach.engine.moment();
        let mut shift = |axis, is_forward, by: f32| {
            reach.engine.perform(Deed::Shift { axis, is_forward, by: by.abs() });
        };
        match hand {
            Hand::Mouse([right, down]) if self.hold.is_adjusting => {
                let [right, down] = [right, down].map(|pixels| pixels as f32);
                shift(Axis::Sideways, right < 0.0, right * PER_PIXEL);
                shift(Axis::Away, down < 0.0, down * PER_PIXEL);
            }
            Hand::LeftStick(stick) if self.hold.is_adjusting => {
                if self.hold.is_lifting {
                    shift(Axis::Vertical, stick.y > 0.0, stick.y);
                } else {
                    shift(Axis::Away, stick.y > 0.0, stick.y);
                    shift(Axis::Sideways, stick.x < 0.0, stick.x);
                }
            }
            Hand::LeftStick(stick) | Hand::RightStick(stick) => {
                let is_over = stick == glam::Vec2::ZERO;
                if !self.hold.is_adjusting && is_over && std::mem::take(&mut self.hold.keeps_place) {
                    reach.engine.perform(Deed::KeepPlace(false));
                }
            }
            Hand::Mouse(_) => {}
        }
        if !matches!(hand, Hand::Mouse(_)) {
            let key = moment.looked_at.as_ref().and_then(|thing| thing.key);
            let before = self.hold.looked_at.replace(key);
            let has_changed = before.is_some_and(|before| before != key);
            let is_little = moment.looked_at.is_none_or(|thing| thing.is_actor() || thing.is(Traits::IS_ASH_PILE));
            if has_changed && is_little {
                self.show_buttons(reach);
            }
        }
    }
}
