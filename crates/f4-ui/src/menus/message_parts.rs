//! What several menus here share: questions to the rest of the game, colors, and things that messages bring.

use f4_core::name::Name;
use f4_world::{Message, MessageKind, Payload, message::Order};

use crate::{
    hud::modes::Mode,
    menu::Reach,
    menus::lock::BarHost,
    movie::Object,
    names::{GameMenu, Named},
    objects::{
        Clip,
        color::{Colored, GameColors, Tint},
    },
};

/// What each of these menus needs from the game.
pub trait Basics: BarHost {
    /// Sends a message to a menu.
    fn send(&mut self, message: Message);

    /// Plays a sound of menus, by its editor ID.
    fn play(&mut self, sound: &str);
}

/// A message without anything that belongs to it.
pub(super) fn message(menu: GameMenu, kind: MessageKind) -> Message {
    Message { menu: menu.name(), kind, payload: Payload::None }
}

/// Tells the HUD that the player does something else now, or stops doing it.
pub(super) fn set_mode(host: &mut impl Basics, mode: Mode, is_on: bool) {
    host.send(Order::SetMode { mode: mode.name(), is_on }.into());
}

/// Whether one of these menus is open.
pub(super) fn is_any_open<E>(menus: &[GameMenu], reach: &Reach<'_, E>) -> bool {
    menus.iter().any(|menu| reach.is_open(menu.name()))
}

/// Things that are too large for a [`Payload`]. The message has a number, and the thing waits here for its menu.
///
/// Whoever implements the traits of the menus keeps one for each kind of thing.
#[derive(Debug)]
pub struct Parcels<T> {
    last: u32,
    waiting: Vec<(u32, T)>,
}

impl<T> Default for Parcels<T> {
    fn default() -> Self {
        Self { last: 0, waiting: Vec::new() }
    }
}

impl<T> Parcels<T> {
    /// Keeps something, and gives the message that brings it to a menu. The message has to be sent.
    pub fn wrap(&mut self, menu: Name, kind: MessageKind, content: T) -> Message {
        self.last = self.last.wrapping_add(1);
        self.waiting.push((self.last, content));
        Message { menu, kind, payload: Payload::Unsigned(self.last) }
    }

    /// What a message brings. It can be taken once.
    pub fn unwrap(&mut self, payload: &Payload) -> Option<T> {
        let Payload::Unsigned(number) = payload else { return None };
        let place = self.waiting.iter().position(|(waiting, _)| waiting == number)?;
        Some(self.waiting.remove(place).1)
    }
}

/// Something in the movie of a menu that has a color of the game, and follows it when the player chooses another.
#[derive(Debug, Default)]
pub struct Painted {
    colored: Option<Colored>,
    colors: GameColors,
}

impl Painted {
    /// Gives a color to what is at `path` from `object`, or to the object itself if the path is empty.
    pub(super) fn new<E: Basics>(object: &Object, path: &str, tint: Tint, reach: &mut Reach<'_, E>) -> Self {
        let colors = reach.engine.colors();
        let whole = Clip::new(reach.movie, object.clone());
        let clip = if path.is_empty() { Some(whole) } else { whole.part(reach.movie, path) };
        let colored = clip.map(|clip| {
            let mut colored = Colored::new(reach.movie, clip, &colors);
            colored.paint(reach.movie, tint, 1.0, &colors);
            colored
        });
        Self { colored, colors }
    }

    /// What is colored, for the renderer.
    pub fn colored(&self) -> Option<&Colored> {
        self.colored.as_ref()
    }

    pub(super) fn colored_mut(&mut self) -> Option<&mut Colored> {
        self.colored.as_mut()
    }

    /// The colors that it has now.
    pub(super) fn colors(&self) -> &GameColors {
        &self.colors
    }

    /// Takes over the colors of the game if they are different.
    pub(super) fn follow<E: Basics>(&mut self, reach: &mut Reach<'_, E>) {
        let colors = reach.engine.colors();
        if colors != self.colors {
            self.colors = colors;
            if let Some(colored) = &mut self.colored {
                colored.recolor(reach.movie, &colors);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;
    use f4_world::{MessageKind, Payload};

    use super::Parcels;

    #[test]
    fn each_message_brings_its_own() {
        let mut parcels = Parcels::default();
        let menu = Name::new("FaderMenu");
        let [first, second] = ["dark", "bright"].map(|text| parcels.wrap(menu, MessageKind::Show, text));
        assert_eq!(parcels.unwrap(&second.payload), Some("bright"));
        assert_eq!(parcels.unwrap(&first.payload), Some("dark"));
        assert_eq!(parcels.unwrap(&first.payload), None);
        assert_eq!(parcels.unwrap(&Payload::None), None);
    }
}
