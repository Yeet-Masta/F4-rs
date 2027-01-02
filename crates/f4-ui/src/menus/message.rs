//! Boxes with a question, or something to read, and buttons.
//!
//! [`Questions`] are those that wait for the player. [`MessageBox`] is the menu `MessageBoxMenu`: it shows one after the
//! other, and hands each answer to whoever asked.

mod questions;

use f4_world::{Message, MessageKind};

pub use self::questions::{Question, Questions, Topic};
use super::message_parts::{Basics, Painted, is_any_open, message, set_mode};
use crate::{
    hud::modes::Mode,
    menu::{Depth, Features, Menu, MenuKind, Reach, Reaction, Surface},
    movie::{Object, Value},
    names::{GameMenu, Named, Word},
    objects::{clear, color::Tint, push},
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1.Menu_mc";
/// The menus in front of which the movie draws a box in another way, as they have a background of their own.
const WITH_BACKGROUND: [GameMenu; 10] = [
    GameMenu::Barter,
    GameMenu::Container,
    GameMenu::Examine,
    GameMenu::Lockpicking,
    GameMenu::Main,
    GameMenu::Pause,
    GameMenu::Special,
    GameMenu::SleepWait,
    GameMenu::Terminal,
    GameMenu::Workshop,
];

/// What the menu needs from the rest of the game.
pub trait Host: Basics {
    /// Who asks questions, such as a script that waits. Without an answer, as when the game loads meanwhile, it is
    /// dropped.
    type Asker;

    /// The questions that wait.
    fn questions(&mut self) -> &mut Questions<Self::Asker>;

    /// Hands an answer to whoever asked: the place of the button in [`Question::buttons`], counted from 0.
    fn answer(&mut self, asker: Self::Asker, button: u8);

    /// Plays one of the sounds that are there before any plugin is read.
    fn play_early(&mut self, sound: EarlySound);
}

/// A sound that settings name by its file, as boxes can come before plugins are read. It is quieter by
/// `uMenuPreESMAttenmB:General`, in hundredths of a decibel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EarlySound {
    /// Another button is chosen, `sMenuFocusSoundFile:General`.
    Focus,
    /// A button is pressed, `sMenuOKSoundFile:General`.
    Accept,
}

/// The game's half of `MessageBoxMenu`.
#[derive(Debug)]
pub struct MessageBox<A> {
    /// The menu in the movie.
    root: Option<Object>,
    painted: Painted,
    /// What is shown.
    current: Option<Question<A>>,
}

impl<A> Default for MessageBox<A> {
    fn default() -> Self {
        Self { root: None, painted: Painted::default(), current: None }
    }
}

/// How the menu is registered.
pub fn kind<E: Host<Asker: 'static>>() -> MenuKind<E> {
    let features = Features::PAUSES
        | Features::NAVIGATES
        | Features::IS_MODAL
        | Features::BLOCKS_PAUSE_MENU
        | Features::CURSOR_WITHOUT_GAMEPAD
        | Features::DRAWS_CURSOR
        | Features::WALKING_IS_DIRECTION;
    let functions = ["onButtonPress", "PlayFocusSound"];
    let mut kind = MenuKind::new(GameMenu::MessageBox.text(), ROOT, Depth::Standard, features, functions, |_| {
        Box::new(MessageBox::<E::Asker>::default())
    });
    kind.behavior.surface = Surface::Model(Word::FlatScreenModel.name());
    kind
}

/// What opens the menu, if somebody asks something and nothing is loaded. This is to be sent after each question, and
/// when the loading screen goes.
pub fn opening<A>(questions: &Questions<A>, is_loading: bool) -> Option<Message> {
    (!questions.is_empty() && !is_loading).then(|| message(GameMenu::MessageBox, MessageKind::Show))
}

impl<A> MessageBox<A> {
    /// What is colored, for the renderer.
    pub fn painted(&self) -> &Painted {
        &self.painted
    }

    /// Shows the next question, or closes the menu if there is none.
    fn show_next<E: Host<Asker = A>>(&mut self, reach: &mut Reach<'_, E>) {
        let before = self.current.take().map(|question| question.text);
        let Some(root) = self.root.clone() else { return };
        self.current = reach.engine.questions().next(before.as_deref());
        let Some(question) = &self.current else {
            reach.engine.send(message(GameMenu::MessageBox, MessageKind::Hide));
            return;
        };

        reach.behavior.depth = question.topic.depth();
        reach.behavior.features.set(Features::IS_MODAL, question.is_modal);
        reach.movie.set_member(&root, "bodyText", question.text.clone().into());
        if let Value::Object(buttons) = reach.movie.member(&root, "buttonArray") {
            clear(reach.movie, &buttons);
            for (index, text) in question.shown_buttons() {
                let button = reach.movie.create_object(None);
                if let Value::Object(button) = &button {
                    reach.movie.set_member(button, "text", text.into());
                    reach.movie.set_member(button, "buttonIndex", index.into());
                }
                push(reach.movie, &buttons, button);
            }
        }
        let has_background = is_any_open(&WITH_BACKGROUND, reach);
        reach.movie.set_member(&root, "menuMode", has_background.into());
        reach.invoke(self, &root, "InvalidateMenu", &[]);
    }

    /// Goes on to the next question, and then answers this one, as the answer may ask something else.
    fn press<E: Host<Asker = A>>(&mut self, button: u32, reach: &mut Reach<'_, E>) {
        let asker = self.current.as_mut().and_then(|question| question.asker.take());
        if let Some(question) = &self.current {
            reach.engine.questions().note_answered(question.topic);
            reach.engine.play_early(EarlySound::Accept);
        }
        self.show_next(reach);
        if let Some(asker) = asker {
            // No box has that many buttons.
            reach.engine.answer(asker, button as u8);
        }
    }
}

impl<E: Host> Menu<E> for MessageBox<E::Asker> {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        match (function, arguments) {
            ("onButtonPress", [Value::Unsigned(button)]) => self.press(*button, reach),
            ("onButtonPress", [Value::Integer(button)]) => self.press(button.cast_unsigned(), reach),
            ("PlayFocusSound", _) => reach.engine.play_early(EarlySound::Focus),
            _ => {}
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        let has_questions = !reach.engine.questions().is_empty();
        match message.kind {
            MessageKind::Show if !has_questions || reach.is_open(GameMenu::Loading.name()) => Reaction::Refused,
            MessageKind::Show => {
                self.root = reach.movie.variable(ROOT).object().cloned();
                if let Some(root) = self.root.clone() {
                    self.painted = Painted::new(&root, "", Tint::Hud, reach);
                }
                set_mode(reach.engine, Mode::Message, true);
                self.show_next(reach);
                Reaction::Handled
            }
            MessageKind::Hide if has_questions && self.root.is_some() => {
                self.show_next(reach);
                Reaction::Refused
            }
            MessageKind::Hide | MessageKind::ForceHide => {
                set_mode(reach.engine, Mode::Message, false);
                Reaction::Handled
            }
            _ => Reaction::PassOn,
        }
    }

    fn update(&mut self, _: f32, reach: &mut Reach<'_, E>) {
        self.painted.follow(reach);
    }
}
