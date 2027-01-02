//! Dark edges around the picture, which other menus open behind them.

use f4_world::{Message, MessageKind};

use crate::{
    menu::{Depth, Features, Menu, MenuKind, Reach, Reaction},
    menus::message_parts::{Basics, message},
    movie::Value,
    names::{GameMenu, Named},
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1.VignetteClipInstance";
/// What the movie calls when the edges are gone.
const GONE: &str = "OnAnimateOutComplete";

/// The game's half of `VignetteMenu`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Vignette {
    /// Whether the edges go away already. The menu closes when they are gone.
    is_fading: bool,
}

/// How the menu is registered.
pub fn kind<E: Basics>() -> MenuKind<E> {
    MenuKind::new(GameMenu::Vignette.text(), ROOT, Depth::Scope, Features::ALLOWS_SAVING, [GONE], |_| {
        Box::new(Vignette::default())
    })
}

impl<E: Basics> Menu<E> for Vignette {
    fn call(&mut self, function: &str, _: &[Value], reach: &mut Reach<'_, E>) -> Value {
        if function == GONE {
            reach.engine.send(message(GameMenu::Vignette, MessageKind::Hide));
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match message.kind {
            MessageKind::Hide if !self.is_fading => {
                self.is_fading = true;
                let Value::Object(root) = reach.movie.variable(ROOT) else { return Reaction::Handled };
                reach.invoke(self, &root, "AnimateOut", &[]);
                Reaction::Refused
            }
            MessageKind::Show | MessageKind::Hide | MessageKind::ForceHide => Reaction::Handled,
            _ => Reaction::PassOn,
        }
    }
}
