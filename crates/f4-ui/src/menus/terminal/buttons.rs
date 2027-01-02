//! What the keys do at a terminal in the world: the menu `TerminalMenuButtons`, in front of the terminal.

use f4_core::name::Name;
use f4_world::{Message, MessageKind, Payload};

use super::{Host, Word, told};
use crate::{
    menu::{Behavior, Depth, Display, Features, Menu, MenuKind, Reach, Reaction},
    menus::lock::{Bar, BarHost},
    movie::{Object, Value},
};

/// The name of the menu.
pub(super) const MENU: &str = "TerminalMenuButtons";
const MOVIE: &str = "TerminalButtons";
const ROOT: &str = "root1.TerminalMenuButtons_mc";

/// What the terminal says to its buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ButtonsMessage {
    /// The first button goes back, or out.
    NameExit { goes_back: bool },
    /// Another holotape is in the terminal, or none.
    NameTape,
    /// The button for holotapes is switched on or off.
    SwitchTape,
}

impl ButtonsMessage {
    const NAME_EXIT: &str = "SetExitButtonText";
    const NAME_TAPE: &str = "SetHolotapeButtonText";
    const SWITCH_TAPE: &str = "ToggleHolotapeButtonState";

    /// Opens the menu.
    pub fn show() -> Message {
        Message { menu: Name::new(MENU), kind: MessageKind::Show, payload: Payload::None }
    }

    fn read(payload: &Payload) -> Option<Self> {
        match payload {
            Payload::Named(name, goes_back) if **name == *Self::NAME_EXIT => match **goes_back {
                Payload::Bool(goes_back) => Some(Self::NameExit { goes_back }),
                _ => None,
            },
            Payload::Text(text) if **text == *Self::NAME_TAPE => Some(Self::NameTape),
            Payload::Text(text) if **text == *Self::SWITCH_TAPE => Some(Self::SwitchTape),
            _ => None,
        }
    }
}

impl From<ButtonsMessage> for Message {
    fn from(message: ButtonsMessage) -> Self {
        told(
            MENU,
            match message {
                ButtonsMessage::NameExit { goes_back } => {
                    Payload::Named(Name::new(ButtonsMessage::NAME_EXIT), Box::new(Payload::Bool(goes_back)))
                }
                ButtonsMessage::NameTape => Payload::Text(ButtonsMessage::NAME_TAPE.into()),
                ButtonsMessage::SwitchTape => Payload::Text(ButtonsMessage::SWITCH_TAPE.into()),
            },
        )
    }
}

/// The game's half of `TerminalMenuButtons`. A message of the kind [`MessageKind::Custom`] with a number says which button
/// was clicked in the bar above all menus.
#[derive(Debug, Default)]
pub struct TerminalButtons {
    /// The menu in the movie.
    root: Option<Object>,
    bar: Bar,
}

/// How the menu is registered.
pub fn kind<E: Host + BarHost>() -> MenuKind<E> {
    let features = Features::LEAVES_CURSOR | Features::HAS_BUTTONS;
    let functions = [told::BACK, told::TAPE];
    let mut kind =
        MenuKind::new(MOVIE, ROOT, Depth::Standard, features, functions, |_| Box::new(TerminalButtons::default()));
    kind.behavior = Behavior { ..kind.behavior };
    kind
}

impl TerminalButtons {
    fn tell<E: Host + BarHost>(&mut self, reach: &mut Reach<'_, E>, function: &str, arguments: &[Value]) {
        if let Some(root) = self.root.clone() {
            reach.invoke(self, &root, function, arguments);
        }
    }

    fn change<E: Host + BarHost>(&mut self, message: ButtonsMessage, reach: &mut Reach<'_, E>) {
        let host = &*reach.engine;
        match message {
            ButtonsMessage::NameExit { goes_back } => {
                let text = host.word(if goes_back { Word::BACK } else { Word::EXIT });
                self.tell(reach, ButtonsMessage::NAME_EXIT, &[text.into()]);
            }
            ButtonsMessage::NameTape => {
                let text = match host.tape() {
                    Some(tape) => format!("{}: {}", host.word(Word::EJECT_TAPE), tape.name).into(),
                    None => host.word(Word::LOAD_TAPE),
                };
                self.tell(reach, ButtonsMessage::NAME_TAPE, &[text.into()]);
            }
            ButtonsMessage::SwitchTape => self.tell(reach, ButtonsMessage::SWITCH_TAPE, &[]),
        }
    }
}

impl<E: Host + BarHost> Menu<E> for TerminalButtons {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        if [told::BACK, told::TAPE].contains(&function) {
            reach.engine.send(told(super::MENU, Payload::Text(function.into())));
        } else {
            self.bar.call(function, arguments, reach);
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match message.kind {
            MessageKind::Show => {
                self.root = reach.movie.variable(ROOT).object().cloned();
                if let Some(root) = self.root.clone() {
                    self.bar = Bar::open(MENU, &root, self, reach);
                }
            }
            MessageKind::Hide | MessageKind::ForceHide => self.bar.close(reach),
            MessageKind::Custom => match (ButtonsMessage::read(&message.payload), &message.payload) {
                (Some(change), _) => self.change(change, reach),
                (None, Payload::Unsigned(button)) => Bar::click(*button, self, |menu| &mut menu.bar, reach),
                _ => return Reaction::PassOn,
            },
            _ => return Reaction::PassOn,
        }
        Reaction::Handled
    }

    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        self.bar.set_on_top(display.is_shown && display.has_buttons, reach);
    }
}
