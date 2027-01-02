//! A line at the edge of the screen that says which key does something now, such as choosing a new perk.
//!
//! [`PromptMenu`] is the menu `PromptMenu`. [`choices`] is another way to ask while one plays: four actions around
//! something that one looks at.

pub mod choices;

use std::sync::Arc;

use f4_core::{name::Name, settings::settings};
use f4_world::{Message, MessageKind};

use super::message_parts::{Basics, Painted, Parcels, is_any_open, message};
use crate::{
    menu::{Action, Depth, Features, Menu, MenuKind, Reach, Reaction, Surface},
    movie::{Object, Value},
    names::{GameMenu, Named, Word},
    objects::color::Tint,
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1";
/// What the movie asks to draw the button of an action.
const BUTTON_OF: &str = "getButtonFromUserEvent";
/// The menus that hide this one.
const HIDING: [GameMenu; 19] = [
    GameMenu::Barter,
    GameMenu::Book,
    GameMenu::Container,
    GameMenu::Cooking,
    GameMenu::Dialogue,
    GameMenu::Examine,
    GameMenu::Favorites,
    GameMenu::LevelUp,
    GameMenu::Looks,
    GameMenu::MultiActivate,
    GameMenu::Pause,
    GameMenu::Pipboy,
    GameMenu::SitWait,
    GameMenu::SleepWait,
    GameMenu::Special,
    GameMenu::Terminal,
    GameMenu::Vats,
    GameMenu::Vertibird,
    GameMenu::Workshop,
];

settings! {
    /// How prompts behave.
    pub struct Settings {
        /// For how many seconds a key has to be down, if it has to be held.
        hold_seconds: f32 = Ini("fPrompt_HoldDownSecs:Interface", 0.3),
        /// For how many seconds a prompt is shown that says nothing else.
        seconds: f32 = Ini("fPrompt_DurationSecs:Interface", 20.0),
    }
}

/// What the menu needs from the rest of the game.
pub trait Host: Basics {
    /// What a prompt is for.
    type Offer: 'static;

    /// The settings.
    fn settings(&self) -> Settings;

    /// The prompts that were sent and did not arrive yet.
    fn prompts(&mut self) -> &mut Parcels<Prompt<Self::Offer>>;

    /// Whether the player can still do it.
    fn is_offered(&self, offer: &Self::Offer) -> bool;

    /// The player presses the key.
    fn accept(&mut self, offer: &Self::Offer);

    /// The button of an action as HTML for a movie.
    fn button_of(&self, action: &str) -> Arc<str>;

    /// Whether the bar above all menus says something about saving, which is in the same place.
    fn is_saving_shown(&self) -> bool;
}

/// Something that the player can do now.
#[derive(Clone, Debug, PartialEq)]
pub struct Prompt<O> {
    /// The action whose key does it.
    pub action: Name,
    /// The text, which can have buttons in it.
    pub text: Arc<str>,
    /// For how many seconds it is shown. See [`Settings::seconds`].
    pub seconds: f32,
    /// Whether the key has to be held, and not only pressed.
    pub is_held: bool,
    /// What it is for.
    pub offer: O,
}

/// Shows a prompt, in the place of the one that is there.
pub fn show<E: Host>(prompt: Prompt<E::Offer>, host: &mut E) {
    let message = host.prompts().wrap(GameMenu::Prompt.name(), MessageKind::Show, prompt);
    host.send(message);
}

/// The game's half of `PromptMenu`.
#[derive(Debug)]
pub struct PromptMenu<O> {
    /// The menu in the movie.
    root: Option<Object>,
    painted: Painted,
    prompt: Option<Prompt<O>>,
    /// How many seconds are left. Nothing if they are over.
    left: Option<f32>,
    is_shown: bool,
}

impl<O> Default for PromptMenu<O> {
    fn default() -> Self {
        Self { root: None, painted: Painted::default(), prompt: None, left: None, is_shown: false }
    }
}

/// How the menu is registered.
pub fn kind<E: Host>() -> MenuKind<E> {
    let features = Features::ALLOWS_SAVING | Features::LEAVES_CURSOR | Features::HAS_BUTTONS;
    let mut kind = MenuKind::new(GameMenu::Prompt.text(), ROOT, Depth::Hud, features, [BUTTON_OF], |_| {
        Box::new(PromptMenu::<E::Offer>::default())
    });
    kind.behavior.surface = Surface::Model(Word::FlatScreenModel.name());
    kind
}

impl<O: 'static> PromptMenu<O> {
    /// What is colored, for the renderer.
    pub fn painted(&self) -> &Painted {
        &self.painted
    }

    fn begin<E: Host<Offer = O>>(&mut self, prompt: Prompt<O>, reach: &mut Reach<'_, E>) {
        const THOUSANDTHS: f32 = 1000.0;
        const THOUSANDTH: f32 = 0.001;

        if let Some(root) = &self.root {
            reach.movie.set_member(root, "message", prompt.text.clone().into());
        }
        // The original counts whole thousandths of a second here.
        self.left = Some((prompt.seconds * THOUSANDTHS).trunc().max(0.0) * THOUSANDTH);
        self.prompt = Some(prompt);
        self.give_way(reach);
    }

    /// Hides the menu while another one needs the place.
    fn give_way<E: Host<Offer = O>>(&mut self, reach: &mut Reach<'_, E>) {
        self.is_shown = !is_any_open(&HIDING, reach) && !reach.engine.is_saving_shown();
        reach.behavior.is_hidden = !self.is_shown;
    }
}

impl<E: Host> Menu<E> for PromptMenu<E::Offer> {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        match (function, arguments) {
            (BUTTON_OF, [Value::Text(action)]) => reach.engine.button_of(action).into(),
            _ => Value::Undefined,
        }
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match message.kind {
            MessageKind::Show | MessageKind::ShowAgain => {
                if self.root.is_none() {
                    self.root = reach.movie.variable(ROOT).object().cloned();
                    if let Some(root) = self.root.clone() {
                        self.painted = Painted::new(&root, "PromptMenuPanel_mc.MessageHolder_mc", Tint::Hud, reach);
                    }
                }
                match reach.engine.prompts().unwrap(&message.payload).or_else(|| self.prompt.take()) {
                    Some(prompt) => self.begin(prompt, reach),
                    None => reach.engine.send(self::message(GameMenu::Prompt, MessageKind::Hide)),
                }
                Reaction::Handled
            }
            MessageKind::Hide | MessageKind::ForceHide => Reaction::Handled,
            _ => Reaction::PassOn,
        }
    }

    fn wants(&self, action: &Action) -> bool {
        let is_meant = self.prompt.as_ref().is_some_and(|prompt| prompt.action == action.name);
        self.is_shown && !action.is_forbidden && is_meant
    }

    fn act(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        let Some(prompt) = &self.prompt else { return false };
        let is_done = if prompt.is_held {
            action.value != 0.0 && action.held >= reach.engine.settings().hold_seconds
        } else {
            action.is_released()
        };
        if is_done {
            reach.engine.accept(&prompt.offer);
            reach.engine.send(message(GameMenu::Prompt, MessageKind::Hide));
        }
        is_done
    }

    fn update(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        self.painted.follow(reach);
        self.give_way(reach);
        if !self.is_shown {
            return;
        }
        self.left = self.left.map(|left| (left - seconds).max(0.0));
        let is_offered = self.prompt.as_ref().is_some_and(|prompt| reach.engine.is_offered(&prompt.offer));
        if !is_offered || self.left == Some(0.0) {
            self.left = None;
            reach.engine.send(message(GameMenu::Prompt, MessageKind::Hide));
        }
    }
}
