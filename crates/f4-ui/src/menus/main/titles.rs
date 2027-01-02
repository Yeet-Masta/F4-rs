//! The titles over the beginning of the game, `TitleSequenceMenu`, and the picture for setting up a television,
//! `SafeZoneMenu`. Both only show a movie.

use f4_world::{Message, MessageKind, Payload};

use crate::{
    menu::{Depth, Features, Menu, MenuKind, Reach, Reaction},
    movie::{Nobody, Value},
    names::{GameMenu, Named},
};

/// The game's half of a menu without any functions.
#[derive(Clone, Copy, Debug)]
struct Titles;

/// How the menu with the titles is registered.
pub fn kind<E>() -> MenuKind<E> {
    const FUNCTIONS: [&str; 0] = [];
    MenuKind::new("Titles", "", Depth::GameMessage, Features::empty(), FUNCTIONS, |_| Box::new(Titles))
}

/// How the menu that shows the edges of the picture is registered. Nothing in the game opens it.
pub fn safe_zone<E>() -> MenuKind<E> {
    const FUNCTIONS: [&str; 0] = [];
    MenuKind::new("SafeZone", "", Depth::Debug, Features::empty(), FUNCTIONS, |_| Box::new(Edges))
}

/// Opens the menu with the titles or closes it, as scripts do with `Game.ShowTitleSequenceMenu` and
/// `Game.HideTitleSequenceMenu`.
pub fn set_shown(is_shown: bool) -> Message {
    let kind = if is_shown { MessageKind::Show } else { MessageKind::Hide };
    Message { menu: GameMenu::TitleSequence.name(), kind, payload: Payload::None }
}

/// Plays one of the titles, by its name in the movie, as scripts do with `Game.StartTitleSequence`.
pub fn start(title: &str) -> Message {
    Message { menu: GameMenu::TitleSequence.name(), kind: MessageKind::Update, payload: Payload::Text(title.into()) }
}

impl<E> Menu<E> for Titles {
    fn call(&mut self, _: &str, _: &[Value], _: &mut Reach<'_, E>) -> Value {
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        let (MessageKind::Update, Payload::Text(title)) = (message.kind, &message.payload) else {
            return Reaction::PassOn;
        };
        if let Value::Object(title) = reach.movie.variable(&format!("_root.{title}").to_ascii_lowercase()) {
            reach.movie.invoke(&title, "gotoAndPlay", &[1.into()], &mut Nobody);
        }
        Reaction::Handled
    }
}

/// The game's half of `SafeZoneMenu`.
#[derive(Clone, Copy, Debug)]
struct Edges;

impl<E> Menu<E> for Edges {
    fn call(&mut self, _: &str, _: &[Value], _: &mut Reach<'_, E>) -> Value {
        Value::Undefined
    }
}
