//! What one can do while flying in a vertibird.

use f4_platform::input::controls::Context;
use f4_world::{Message, MessageKind, Payload};

use crate::{
    hud::modes::Mode,
    menu::{Depth, Display, Features, Menu, MenuKind, Reach, Reaction, Surface},
    menus::{
        lock::Bar,
        message_parts::{Basics, Painted, message, set_mode},
    },
    movie::{Object, Value},
    names::{GameMenu, Named, Word},
    objects::color::Tint,
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1";
/// What the movie calls when the player wants to get out.
const LAND: &str = "Land";

/// What the menu needs from the rest of the game.
pub trait Host: Basics {
    /// Tells the vertibird to land near here. Says whether it does, or nothing if the player is in none.
    fn land(&mut self) -> Option<bool>;
}

/// The player flies with a vertibird.
pub fn take_off(is_open: impl Fn(GameMenu) -> bool, host: &mut impl Basics) {
    if !is_open(GameMenu::Vertibird) {
        host.send(message(GameMenu::Vertibird, MessageKind::Show));
    }
}

/// The flight is over.
pub fn arrive(host: &mut impl Basics) {
    host.send(message(GameMenu::Vertibird, MessageKind::Hide));
}

/// The game's half of `VertibirdMenu`.
///
/// A message of the kind [`MessageKind::Custom`] with a number says which button was clicked in the bar above all menus.
#[derive(Debug, Default)]
pub struct VertibirdMenu {
    /// The menu in the movie.
    root: Option<Object>,
    painted: Painted,
    bar: Bar,
}

/// How the menu is registered.
pub fn kind<E: Host>() -> MenuKind<E> {
    let features = Features::ALLOWS_SAVING | Features::LEAVES_CURSOR | Features::HAS_BUTTONS;
    let menu = GameMenu::Vertibird.text();
    let mut kind = MenuKind::new(menu, ROOT, Depth::Standard, features, [LAND], |_| Box::new(VertibirdMenu::default()));
    kind.behavior.keys = Some(Context::Vertibird);
    kind.behavior.surface = Surface::Model(Word::FlatScreenModel.name());
    kind
}

impl VertibirdMenu {
    /// What is colored, for the renderer.
    pub fn painted(&self) -> &Painted {
        &self.painted
    }
}

impl<E: Host> Menu<E> for VertibirdMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        if function != LAND {
            self.bar.call(function, arguments, reach);
        } else if let (Some(lands), Some(root)) = (reach.engine.land(), &self.root) {
            // Once it is on the way down, the movie does not offer this any more.
            reach.movie.set_member(root, "canLand", (!lands).into());
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match (message.kind, &message.payload) {
            (MessageKind::Show, _) => {
                self.root = reach.movie.variable(ROOT).object().cloned();
                if let Some(root) = self.root.clone() {
                    self.painted = Painted::new(&root, "", Tint::Hud, reach);
                    self.bar = Bar::open(GameMenu::Vertibird.text(), &root, self, reach);
                }
                set_mode(reach.engine, Mode::Vertibird, true);
            }
            (MessageKind::Hide | MessageKind::ForceHide, _) => {
                set_mode(reach.engine, Mode::Vertibird, false);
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
        self.painted.follow(reach);
    }

    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        self.bar.set_on_top(display.is_shown && display.has_buttons, reach);
    }
}
