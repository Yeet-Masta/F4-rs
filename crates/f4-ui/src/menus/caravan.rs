//! Choosing a settlement: where somebody moves to, where a supply line leads to, or what a script asks for.
//!
//! [`CaravanMenu`] is the game's half of `Workshop_CaravanMenu`. Which settlements it offers is decided by
//! [`Request::destinations`], so that a script can ask how many there are without opening the menu.

mod destinations;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use f4_core::settings::settings;
use f4_forms::FormId;
use f4_world::{Message, MessageKind, Payload};

pub use self::destinations::{Asker, Limits, Purpose, Request, Settlement};
use super::lock::{Bar, BarHost};
use crate::{
    hud::{message::set_mode, modes::Mode},
    menu::{Depth, Display, Features, Menu, MenuKind, Reach, Reaction, Surface},
    movie::{Object, Value},
    names::{GameMenu, Named, Word},
    objects::{
        Clip, clear,
        color::{Backdrop, Colored, GameColors, Tint},
        push,
    },
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1";

/// The functions that the movie calls.
const FUNCTIONS: [&str; 3] = ["populateCaravanList", "onLocationConfirm", "closeMenu"];

settings! {
    /// What decides which settlements can be chosen.
    pub struct Rules {
        /// How many people can live in a settlement, besides one for each point of charisma.
        most_people: i32 = Game("iWorkshopSettlerPopulationMax", 10),
        /// How far apart settlements can be for raiders to take one over.
        reach_of_raiders: f32 = Game("fPotentialVassalDistance", 50_000.0),
    }
}

/// What the menu says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Texts {
    /// The heading, with `%s` for who is sent (`sWNPCSendTo`).
    pub send_to: Arc<str>,
    /// The question before a settlement is chosen, if nobody gives another one (`sWorkshopNPCConfirmDefault`).
    pub confirm: Arc<str>,
}

impl Default for Texts {
    fn default() -> Self {
        Self { send_to: "SEND %s TO".into(), confirm: "Confirm travel?".into() }
    }
}

/// What the menu needs from the rest of the game.
pub trait Host: BarHost {
    /// What the menu is opened for. Whoever opens it says so before.
    fn request(&mut self) -> Request;

    /// All settlements, in the order in which the game knows them.
    fn settlements(&self) -> Vec<Settlement>;

    /// The settings that count here.
    fn rules(&self) -> Rules;

    /// What counts besides the settings.
    fn limits(&self) -> Limits;

    /// The texts of the menu.
    fn texts(&self) -> Texts;

    /// The player chose a settlement, by its location, or closes the menu without one.
    ///
    /// For a location, scripts of whoever is sent get `OnWorkshopNPCTransfer` with it and the keyword of the request. If a
    /// script opened the menu and waits, it gets the answer now.
    fn answer(&mut self, location: Option<FormId>);

    /// Sends a message to a menu.
    fn send(&mut self, message: Message);
}

/// The message that opens the menu. It cannot be opened twice, or by somebody who is dead or dies.
pub fn opening(is_player_dead: bool, is_open: bool) -> Option<Message> {
    (!is_player_dead && !is_open).then(|| message(MessageKind::Show))
}

fn message(kind: MessageKind) -> Message {
    Message { menu: GameMenu::WorkshopCaravan.name(), kind, payload: Payload::None }
}

/// The game's half of `Workshop_CaravanMenu`.
#[derive(Debug, Default)]
pub struct CaravanMenu {
    /// The menu in the movie.
    root: Option<Object>,
    request: Request,
    bar: Bar,
    /// The menu, with the parts that have colors of their own.
    colored: Option<Colored>,
    colors: GameColors,
}

/// How the menu is registered.
pub fn kind<E: Host>() -> MenuKind<E> {
    let features = Features::PAUSES
        | Features::NAVIGATES
        | Features::CURSOR_WITHOUT_GAMEPAD
        | Features::HAS_BUTTONS
        | Features::WALKING_IS_DIRECTION;
    let open = |_: &mut E| Box::new(CaravanMenu::default()) as Box<dyn Menu<E>>;
    let mut kind = MenuKind::new(GameMenu::WorkshopCaravan.text(), ROOT, Depth::Standard, features, FUNCTIONS, open);
    kind.behavior.surface = Surface::Model(Word::FlatScreenModel.name());
    kind
}

impl CaravanMenu {
    fn open<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        reach.engine.send(set_mode(Mode::WorkshopCaravan, true).into());
        let Some(root) = reach.movie.variable(ROOT).object().cloned() else { return };
        self.root = Some(root.clone());
        self.color(&root, reach);
        self.bar = Bar::open(GameMenu::WorkshopCaravan.text(), &root, self, reach);

        self.request = reach.engine.request();
        reach.invoke(self, &root, "onShowMenu", &[]);
        let texts = reach.engine.texts();
        let question = if self.request.question.is_empty() { &texts.confirm } else { &self.request.question };
        reach.movie.set_member(&root, "confirmMessage", question.clone().into());
        if let Some(asker) = &self.request.asker {
            let heading = match self.request.has_heading {
                true => texts.send_to.replacen("%s", &asker.name, 1),
                false => String::new(),
            };
            reach.movie.set_member(&root, "headerText", Value::Text(heading.into()));
        }
    }

    fn color<E: Host>(&mut self, root: &Object, reach: &mut Reach<'_, E>) {
        const BRACKETS: &str = "BracketContainer_mc";
        const PARTS: [&str; 4] = [BRACKETS, "CaravanList_mc", "ConfirmMessage_tf", "Header_tf"];

        self.colors = reach.engine.colors();
        let menu = Clip::new(reach.movie, root.clone());
        let mut colored = Colored::new(reach.movie, menu.clone(), &self.colors);
        for path in PARTS {
            if let Some(part) = menu.part(reach.movie, path) {
                let mut part = Colored::new(reach.movie, part, &self.colors);
                if path == BRACKETS {
                    part.shade(Backdrop::Hud, 1.0, &self.colors);
                }
                colored.parts.push(part);
            }
        }
        colored.paint(reach.movie, Tint::Hud, 1.0, &self.colors);
        self.colored = Some(colored);
    }

    /// What is colored, for the renderer.
    pub fn colored(&self) -> Option<&Colored> {
        self.colored.as_ref()
    }

    /// Fills the list of the movie, and says which entry is chosen at first.
    fn show_list<E: Host>(&self, list: &Object, reach: &mut Reach<'_, E>) -> i32 {
        clear(reach.movie, list);
        let (rules, limits) = (reach.engine.rules(), reach.engine.limits());
        let settlements = reach.engine.settlements();
        let (mut count, mut chosen) = (0, 0);
        for (settlement, location) in self.request.destinations(&settlements, &rules, &limits) {
            if self.request.highlighted == Some(location) {
                chosen = count;
            }
            let Value::Object(entry) = reach.movie.create_object(None) else { break };
            let is_disabled = self.request.is_disabled(settlement, &rules, &limits);
            reach.movie.set_member(&entry, "text", settlement.name.clone().into());
            reach.movie.set_member(&entry, "disabled", is_disabled.into());
            reach.movie.set_member(&entry, "formID", location.0.into());
            push(reach.movie, list, entry.into());
            count += 1;
        }
        chosen
    }

    fn end<E: Host>(location: Option<FormId>, reach: &mut Reach<'_, E>) {
        reach.engine.answer(location);
        reach.engine.send(message(MessageKind::Hide));
    }
}

impl<E: Host> Menu<E> for CaravanMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        match (function, arguments) {
            ("populateCaravanList", [Value::Object(list)]) => return self.show_list(list, reach).into(),
            ("onLocationConfirm", [location]) => Self::end(Some(FormId(location.unsigned())), reach),
            ("closeMenu", _) => Self::end(None, reach),
            _ => self.bar.call(function, arguments, reach),
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match (message.kind, &message.payload) {
            (MessageKind::Show, _) => self.open(reach),
            (MessageKind::Hide, _) => {
                reach.engine.send(set_mode(Mode::WorkshopCaravan, false).into());
                self.bar.close(reach);
            }
            (MessageKind::Custom, Payload::Unsigned(button)) => {
                Bar::click(*button, self, |menu| &mut menu.bar, reach);
            }
            _ => return Reaction::PassOn,
        }
        Reaction::Handled
    }

    fn update(&mut self, _: f32, reach: &mut Reach<'_, E>) {
        let colors = reach.engine.colors();
        if colors != self.colors
            && let Some(colored) = &mut self.colored
        {
            self.colors = colors;
            colored.recolor(reach.movie, &colors);
        }
    }

    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        self.bar.set_on_top(display.is_shown && display.has_buttons, reach);
    }
}
