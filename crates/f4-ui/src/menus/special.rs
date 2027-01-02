//! The seven attributes at the beginning, S.P.E.C.I.A.L., with the player's name.
//!
//! [`SpecialMenu`] is the game's half of `SPECIALMenu`. Its movie counts the points, as the original does: here, each
//! step up or down only reaches the player.

use std::sync::Arc;

use f4_core::name::Name;
use f4_forms::FormId;
use f4_platform::input::controls::Context;
use f4_world::{Message, MessageKind, Payload};

use super::lock::{Bar, BarHost};
use crate::{
    hud::{message::set_mode, modes::Mode},
    menu::{Action, Depth, Display, Features, Menu, MenuKind, Reach, Reaction},
    movie::{Object, Value},
    names::{GameMenu, Named},
    objects::{
        self, Clip,
        color::{Backdrop, Colored, Tint},
    },
    stack::Surroundings,
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1.Menu_mc";
/// How many attributes there are.
const ATTRIBUTES: usize = 7;

/// The functions that the movie calls.
const FUNCTIONS: [&str; 9] = [
    "initMenu",
    "modValue",
    "startEditText",
    "endEditText",
    "tryCloseMenu",
    "playSound",
    "PlayPerkSound",
    "StopPerkSound",
    "confirmResetPoints",
];

/// An attribute, as the movie tells about it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    /// What it is called.
    pub name: Arc<str>,
    /// What it is good for.
    pub description: Arc<str>,
}

/// Something that the menu does to the game.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// The player has more of an attribute, or less, without what comes and goes.
    Raise {
        /// Its place among the seven.
        attribute: usize,
        /// By how much.
        by: i32,
    },
    /// The player has another name.
    Rename(Arc<str>),
    /// The player keeps this name, and the menu closes.
    Accept(Arc<str>),
    /// Keys are letters from now on, or mean again what they did before.
    TakeLetters(bool),
    /// The system offers a keyboard on the screen, if it has one. What becomes of it is told with [`keyboard_closed`].
    ShowKeyboard {
        /// The text to begin with.
        text: Arc<str>,
    },
    /// A sound of the plugins is heard, by its editor ID, in the place of the one before.
    PlayPerk(Arc<str>),
    /// That sound ends.
    StopPerk,
    /// If the player talks to somebody, the camera goes back to who spoke last, or to the one whom the setting
    /// `sSalesmanActorID:Interface` names: see [`salesman`].
    LookAtSpeaker,
}

/// What the player is asked or told.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Question {
    /// Nobody can have an empty name.
    NoName,
    /// The name has letters that are not allowed.
    BadName,
    /// There are still points to spend.
    PointsLeft,
    /// Begin anew with all points? The answer goes back with [`reset_answered`].
    Reset,
}

impl Question {
    /// What is asked. The translations have the text.
    pub fn text(self) -> &'static str {
        match self {
            Self::NoName => "$SpecialNameEmpty",
            Self::BadName => "$SpecialNameCharacter",
            Self::PointsLeft => "$SpecialPointsRemaining",
            Self::Reset => "$SpecialConfirmResetPoints",
        }
    }

    /// What the buttons say, from the first one. The translations have the texts.
    pub fn buttons(self) -> &'static [&'static str] {
        match self {
            Self::NoName | Self::BadName | Self::PointsLeft => &["$OK"],
            Self::Reset => &["$OK", "$Cancel"],
        }
    }
}

/// What the menu needs from the rest of the game.
pub trait Host: Surroundings + BarHost {
    /// What the player is called.
    fn name(&self) -> Arc<str>;

    /// Whether the player can have this name, as in
    /// [`FontConfig::allows_name`](crate::movie::fonts::FontConfig::allows_name).
    fn allows_name(&self, name: &str) -> bool;

    /// How many points there are to spend (`uSPECIALPoints`).
    fn points(&self) -> u32;

    /// The seven attributes, in the order of their letters.
    fn attributes(&self) -> [About; ATTRIBUTES];

    /// How much the player has of each, without what comes and goes.
    fn values(&self) -> [f32; ATTRIBUTES];

    /// Asks the player something.
    fn ask(&mut self, question: Question);

    /// Plays a sound of menus.
    fn play(&mut self, sound: &str);

    /// Does something to the game.
    fn change(&mut self, change: Change);
}

/// Opens the menu.
pub fn opening() -> Message {
    Message { menu: GameMenu::Special.name(), kind: MessageKind::Show, payload: Payload::None }
}

/// What others tell the menu, as the name in a message of the kind [`MessageKind::Custom`].
mod told {
    /// What was pressed below [`Question::Reset`](super::Question::Reset).
    pub const RESET: &str = "ResetAnswered";
    /// The player has written a name on the system's keyboard.
    pub const WRITTEN: &str = "NameWritten";
    /// The player has closed the system's keyboard without a name.
    pub const CANCELLED: &str = "NameCancelled";
}

fn tell(what: &str, payload: Payload) -> Message {
    let payload = Payload::Named(Name::new(what), Box::new(payload));
    Message { menu: GameMenu::Special.name(), kind: MessageKind::Custom, payload }
}

/// Says to the menu which button was pressed below [`Question::Reset`].
pub fn reset_answered(button: u32) -> Message {
    tell(told::RESET, Payload::Unsigned(button))
}

/// Says to the menu that the keyboard of the system is closed, with the name that was written, or without one.
pub fn keyboard_closed(name: Option<&str>) -> Message {
    match name {
        Some(name) => tell(told::WRITTEN, Payload::Text(name.into())),
        None => tell(told::CANCELLED, Payload::None),
    }
}

/// The person whom the setting `sSalesmanActorID:Interface` names: a number with the base 16, as far as it is one.
///
/// ```
/// use f4_forms::FormId;
/// use f4_ui::menus::special::salesman;
///
/// assert_eq!(salesman("0xabfa0"), FormId(0xabfa0));
/// assert_eq!(salesman("ABFA0 the salesman"), FormId(0xabfa0));
/// assert_eq!(salesman(""), FormId(0));
/// ```
pub fn salesman(setting: &str) -> FormId {
    let text = setting.trim_start();
    let digits = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")).unwrap_or(text);
    let digits = digits.chars().map_while(|digit| digit.to_digit(16));
    // Numbers that are too high become the highest one, as in the C library.
    FormId(digits.fold(0_u32, |number, digit| number.saturating_mul(16).saturating_add(digit)))
}

/// The game's half of `SPECIALMenu`.
#[derive(Debug, Default)]
pub struct SpecialMenu {
    /// The menu in the movie.
    root: Option<Object>,
    bar: Bar,
    /// What has the color of the HUD, or its background.
    colored: Vec<Colored>,
    /// The list in the movie: the introduction with the name, and the attributes.
    entries: Option<Object>,
    has_new_name: bool,
}

/// How the menu is registered.
pub fn kind<E: Host>() -> MenuKind<E> {
    let features = Features::PAUSES
        | Features::NAVIGATES
        | Features::FREEZES_WORLD
        | Features::BLOCKS_PAUSE_MENU
        | Features::CURSOR_WITHOUT_GAMEPAD
        | Features::DRAWS_CURSOR
        | Features::BLURS_WORLD
        | Features::WALKING_IS_DIRECTION
        | Features::HAS_BUTTONS;
    let open = |_: &mut E| Box::new(SpecialMenu::default()) as Box<dyn Menu<E>>;
    let mut kind = MenuKind::new(GameMenu::Special.text(), ROOT, Depth::Standard, features, FUNCTIONS, open);
    kind.behavior.keys = Some(Context::VirtualController);
    kind
}

fn hud_mode(is_on: bool) -> Message {
    let payload = Payload::Hud(set_mode(Mode::Special, is_on));
    Message { menu: GameMenu::Hud.name(), kind: MessageKind::Update, payload }
}

impl SpecialMenu {
    fn open<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        if let Some(root) = reach.movie.variable(ROOT).object().cloned() {
            let colors = reach.engine.colors();
            let clip = Clip::new(reach.movie, root.clone());
            let background = clip.part(reach.movie, "Background_mc");
            let mut menu = Colored::new(reach.movie, clip, &colors);
            menu.paint(reach.movie, Tint::Hud, 1.0, &colors);
            self.colored.push(menu);
            if let Some(background) = background {
                let mut background = Colored::new(reach.movie, background, &colors);
                background.shade(Backdrop::Hud, 1.0, &colors);
                self.colored.push(background);
            }
            self.bar = Bar::open(GameMenu::Special.text(), &root, self, reach);
            self.root = Some(root);
        }
        reach.engine.messages().push(hud_mode(true));
    }

    /// Calls a function of the movie.
    fn tell<E: Host>(&mut self, reach: &mut Reach<'_, E>, function: &str, arguments: &[Value]) {
        if let Some(root) = self.root.clone() {
            reach.invoke(self, &root, function, arguments);
        }
    }

    /// A value of the menu in the movie.
    fn read<E>(&self, reach: &mut Reach<'_, E>, name: &str) -> Value {
        self.root.as_ref().map_or(Value::Undefined, |root| reach.movie.member(root, name))
    }

    /// Fills the list: first what the movie says at the beginning, and then the attributes.
    fn fill<E: Host>(&mut self, list: &Value, reach: &mut Reach<'_, E>) {
        self.entries = list.object().cloned();
        let Some(entries) = &self.entries else { return };
        let introduction = About { name: Arc::default(), description: "$SpecialIntroText".into() };
        let attributes = reach.engine.attributes();
        for (place, About { name, description }) in [introduction].into_iter().chain(attributes).enumerate() {
            let Value::Object(entry) = reach.movie.create_object(None) else { return };
            if place > 0 {
                reach.movie.set_member(&entry, "text", name.into());
            }
            reach.movie.set_member(&entry, "description", description.into());
            objects::push(reach.movie, entries, entry.into());
        }
    }

    /// Writes the name and how much there is of each attribute.
    fn refresh<E: Host>(&self, reach: &mut Reach<'_, E>) {
        let Some(list) = &self.entries else { return };
        let entries = reach.movie.elements(list);
        let name = ("text", reach.engine.name().into());
        let values = reach.engine.values().map(|value| ("value", Value::Unsigned(whole(value))));
        for (entry, (member, value)) in entries.iter().zip([name].into_iter().chain(values)) {
            if let Value::Object(entry) = entry {
                reach.movie.set_member(entry, member, value);
            }
        }
    }

    /// Closes the menu if the player has a name and no points left, or says what is missing.
    fn accept<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let name = reach.engine.name();
        let missing = if name.is_empty() {
            Some(Question::NoName)
        } else if !reach.engine.allows_name(&name) {
            Some(Question::BadName)
        } else {
            (self.read(reach, "pointsRemaining").integer() > 0).then_some(Question::PointsLeft)
        };
        if let Some(missing) = missing {
            reach.engine.ask(missing);
            return;
        }
        reach.engine.change(Change::Accept(name));
        let menu = GameMenu::Special.name();
        reach.engine.messages().push(Message { menu, kind: MessageKind::Hide, payload: Payload::None });
        self.tell(reach, "onExitButtonClicked", &[]);
        reach.engine.change(Change::LookAtSpeaker);
    }

    fn ask_for_reset<E: Host>(&self, reach: &mut Reach<'_, E>) {
        if self.read(reach, "isDirty").is_true() {
            reach.engine.ask(Question::Reset);
        }
    }

    /// Takes what others tell. See [`told`].
    fn hear<E: Host>(&mut self, what: Name, payload: &Payload, reach: &mut Reach<'_, E>) {
        match payload {
            Payload::Unsigned(button) if *what == *told::RESET => {
                self.tell(reach, if *button == 0 { "ResetPoints" } else { "CancelReset" }, &[]);
            }
            Payload::Text(name) if *what == *told::WRITTEN => {
                reach.engine.change(Change::Rename(Arc::clone(name)));
                self.has_new_name = true;
            }
            Payload::None if *what == *told::CANCELLED => {
                let name = reach.engine.name();
                self.tell(reach, "CancelVirtualKeyboardNameEdit", &[name.into()]);
            }
            _ => {}
        }
    }
}

/// What the original makes of an amount when the movie gets it. What is left of too high a number is its lower half.
fn whole(value: f32) -> u32 {
    Value::from(value).unsigned()
}

impl<E: Host> Menu<E> for SpecialMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        match (function, arguments) {
            ("initMenu", [list, ..]) => {
                self.fill(list, reach);
                self.refresh(reach);
                return reach.engine.points().into();
            }
            ("modValue", [place, by]) => {
                // The movie counts from 1, as its list begins with the name.
                if let Some(attribute) = place.unsigned().checked_sub(1).filter(|place| *place < ATTRIBUTES as u32) {
                    reach.engine.change(Change::Raise { attribute: attribute as usize, by: by.integer() });
                }
                self.refresh(reach);
            }
            ("startEditText", _) => {
                reach.engine.change(Change::TakeLetters(true));
                let text = reach.engine.name();
                reach.engine.change(Change::ShowKeyboard { text });
                return true.into();
            }
            ("endEditText", _) => {
                if let [Value::Text(name)] = arguments {
                    reach.engine.change(Change::Rename(Arc::clone(name)));
                }
                reach.engine.change(Change::TakeLetters(false));
            }
            ("tryCloseMenu", _) => self.accept(reach),
            ("playSound", [sound, ..]) => reach.engine.play(&sound.text()),
            ("PlayPerkSound", [Value::Text(sound)]) => {
                reach.engine.change(Change::PlayPerk(Arc::clone(sound)));
            }
            ("StopPerkSound", _) => reach.engine.change(Change::StopPerk),
            ("confirmResetPoints", _) => self.ask_for_reset(reach),
            _ => self.bar.call(function, arguments, reach),
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match (message.kind, &message.payload) {
            (MessageKind::Show, _) => self.open(reach),
            (MessageKind::Hide | MessageKind::ForceHide, _) => {
                reach.engine.change(Change::StopPerk);
                self.bar.close(reach);
                reach.engine.messages().push(hud_mode(false));
            }
            (MessageKind::Custom, Payload::Unsigned(button)) => {
                Bar::click(*button, self, |menu| &mut menu.bar, reach);
            }
            (MessageKind::Custom, Payload::Named(what, payload)) => self.hear(*what, payload, reach),
            _ => return Reaction::PassOn,
        }
        Reaction::Handled
    }

    fn act(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        let wish = match &*action.name {
            "YButton" => Wish::Reset,
            "XButton" => Wish::Accept,
            "Accept" => Wish::More,
            "Cancel" => Wish::Less,
            _ => return false,
        };
        if !action.is_released() {
            return false;
        }
        // While the player writes the name, keys do nothing else.
        if !self.read(reach, "editingName").is_true() {
            match wish {
                Wish::Reset => self.ask_for_reset(reach),
                Wish::Accept => self.accept(reach),
                Wish::More => self.tell(reach, "IncrementPoints", &[]),
                Wish::Less => self.tell(reach, "DecrementPoints", &[]),
            }
        }
        true
    }

    fn update(&mut self, _: f32, reach: &mut Reach<'_, E>) {
        if std::mem::take(&mut self.has_new_name) {
            let name = reach.engine.name();
            self.tell(reach, "onVirtualKeyboardResult", &[name.into(), true.into()]);
            reach.engine.change(Change::TakeLetters(false));
        }
    }

    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        self.bar.set_on_top(display.is_shown && display.has_buttons, reach);
    }
}

/// What a key wants.
#[derive(Clone, Copy, Debug)]
enum Wish {
    Reset,
    Accept,
    More,
    Less,
}

#[cfg(test)]
mod tests;
