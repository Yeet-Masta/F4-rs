//! Menus that are hardly more than their movie: programs that somebody opens by the name of their file ([`Program`]),
//! [`vertibird`], and [`vignette`].

pub mod vertibird;
pub mod vignette;

use std::sync::Arc;

use f4_platform::input::controls::Context;
use f4_world::{Message, MessageKind, ReferenceKey};

use super::message_parts::{Basics, message, set_mode};
use crate::{
    hud::modes::Mode,
    menu::{Depth, Features, Menu, MenuKind, Menus, Reach, Reaction, Surface},
    movie::{Object, Value, screen::Fit},
    names::{GameMenu, Named, Word},
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1";

/// What programs need from the rest of the game.
pub trait Host: Basics {
    /// Raises the arm with the Pip-Boy for this menu, which opens when the arm is up. With an animation, the player's body
    /// does that one. If `stays_closed` is set, the usual animation is left out.
    fn open_pipboy(&mut self, menu: GameMenu, animation: &str, stays_closed: bool);

    /// Lowers the arm with the Pip-Boy.
    fn close_pipboy(&mut self);

    /// Lets the player's body do something, by the name of its event.
    fn animate_player(&mut self, event: &str);

    /// Runs a command of the console, for the thing that the program was opened with.
    fn run_command(&mut self, command: &str, target: Option<ReferenceKey>);

    /// Takes what the console said since this was last asked.
    fn take_console_text(&mut self) -> Option<Arc<str>>;
}

/// A movie that the command `ShowGenericMenu` opens, or the game itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    /// Which menu it becomes.
    pub menu: GameMenu,
    /// The name of its file, without folder and ending.
    pub file: Arc<str>,
    /// The event for the player's body when the program opens. Empty for none.
    pub opening: Arc<str>,
    /// The same for when it closes.
    pub closing: Arc<str>,
    /// Whether the arm with the Pip-Boy is raised for it. The Pip-Boy's screen shows the others as well.
    pub raises_pipboy: bool,
    /// How the movie fits the screen.
    pub fit: Fit,
    /// The thing that commands of the program work on.
    pub target: Option<ReferenceKey>,
    /// What it does to the game.
    pub features: Features,
    /// Whether the arm is not raised in the usual way.
    pub skips_opening: bool,
    /// Whether the arm stays up when the program closes.
    pub skips_closing: bool,
}

impl Program {
    /// A program on the Pip-Boy.
    pub fn new(file: &str) -> Self {
        Self {
            menu: GameMenu::Generic,
            file: file.into(),
            opening: Arc::default(),
            closing: Arc::default(),
            raises_pipboy: true,
            fit: Fit::AsMade,
            target: None,
            features: Features::PAUSES | Features::IS_UPDATED | Features::HIDES_OTHERS,
            skips_opening: false,
            skips_closing: false,
        }
    }

    /// What a modification of the Pip-Boy shows that lets one use computers from afar.
    pub fn remote_access() -> Self {
        let features = Features::IS_UPDATED | Features::HIDES_OTHERS;
        Self { skips_opening: true, features, ..Self::new("remoteaccess") }
    }

    /// What the Pip-Boy shows when the player finds it, with an event for the player's body. The Pip-Boy itself opens
    /// after this.
    pub fn boot_sequence(opening: &str) -> Self {
        let (menu, opening) = (GameMenu::PipboyOpeningSequence, opening.into());
        Self { menu, opening, skips_opening: true, skips_closing: true, ..Self::new("pipboybootsequence") }
    }

    /// Registers the program among the menus, in the place of the one before, and raises the arm for it.
    ///
    /// The original opens only programs that raise the Pip-Boy. Others wait until somebody else opens the menu.
    pub fn open<E: Host + 'static>(self, menus: &mut Menus<E>, host: &mut E) {
        let (menu, opening) = (self.menu, Arc::clone(&self.opening));
        let (raises_pipboy, skips_opening) = (self.raises_pipboy, self.skips_opening);
        menus.add(menu.name(), self.into_kind());
        if raises_pipboy {
            host.open_pipboy(menu, &opening, skips_opening);
        }
    }

    /// How the menu is registered while it shows this.
    pub fn into_kind<E: Host>(self) -> MenuKind<E> {
        let functions = ["HideMenu", "ExecuteCommand", "PlaySound"];
        let features = self.features;
        let mut kind = MenuKind::new(self.file.to_string(), ROOT, Depth::Standard, features, functions, move |_| {
            Box::new(GenericMenu { root: None, program: self.clone() })
        });
        kind.behavior.keys = Some(Context::Menu);
        kind.behavior.surface = Surface::Model(Word::FlatScreenModel.name());
        kind
    }
}

/// The game's half of `GenericMenu` and `PipboyOpeningSequenceMenu`.
#[derive(Debug)]
pub struct GenericMenu {
    /// The menu in the movie.
    root: Option<Object>,
    program: Program,
}

/// What the console sends after each command, so that programs show its answer.
pub fn console_spoke() -> Message {
    message(GameMenu::Generic, MessageKind::Update)
}

impl GenericMenu {
    /// What is shown.
    pub fn program(&self) -> &Program {
        &self.program
    }

    fn open<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.root = reach.movie.variable(ROOT).object().cloned();
        set_mode(reach.engine, Mode::Pipboy, true);
    }

    fn close<E: Host>(&self, reach: &mut Reach<'_, E>) {
        if !self.program.skips_closing {
            reach.engine.close_pipboy();
            set_mode(reach.engine, Mode::Pipboy, false);
        }
        if self.program.menu == GameMenu::PipboyOpeningSequence && !reach.is_open(GameMenu::Loading.name()) {
            reach.engine.send(message(GameMenu::Pipboy, MessageKind::Show));
        }
    }
}

impl<E: Host> Menu<E> for GenericMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        let host = &mut *reach.engine;
        match (function, arguments) {
            ("HideMenu", _) => {
                host.send(message(self.program.menu, MessageKind::Hide));
                if !self.program.closing.is_empty() {
                    host.animate_player(&self.program.closing);
                }
            }
            ("ExecuteCommand", [command, ..]) => host.run_command(&command.text(), self.program.target),
            ("PlaySound", [Value::Text(sound)]) => host.play(sound),
            _ => {}
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match message.kind {
            MessageKind::Show => self.open(reach),
            MessageKind::Hide | MessageKind::ForceHide => self.close(reach),
            MessageKind::Update => {
                let text = reach.engine.take_console_text();
                if let (Some(text), Some(root)) = (text, self.root.clone()) {
                    reach.invoke(self, &root, "AddHistory", &[text.into()]);
                }
            }
            _ => return Reaction::PassOn,
        }
        Reaction::Handled
    }
}
