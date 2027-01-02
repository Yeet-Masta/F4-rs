//! What the key for V.A.T.S. does while the menu is closed.

use f4_platform::input::{
    event::Press,
    layers::{Actions, Features, Layers},
};
use f4_world::{Message, MessageKind, Payload};

use super::{Host, Order, Search};
use crate::{
    menu::Reach,
    names::{GameMenu, Named},
};

/// What the player does, as far as they can use V.A.T.S. meanwhile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Standing {
    /// Whether they sit or sleep, or are about to, or get up.
    pub rests: bool,
    /// Whether they ride.
    pub rides: bool,
    /// Whether they swim.
    pub swims: bool,
}

impl Standing {
    /// Whether the player can use V.A.T.S. now, as they stand on their feet and nothing forbids it.
    pub fn allows(self, layers: &Layers) -> bool {
        self == Self::default() && layers.allow_actions(Actions::VATS) && layers.allow_features(Features::VATS)
    }
}

/// What opens the menu. The player can look around first, and choose a target by looking at it.
pub fn opening(looks_around: bool) -> Message {
    let payload = if looks_around { Payload::Bool(true) } else { Payload::None };
    Message { menu: GameMenu::Vats.name(), kind: MessageKind::Show, payload }
}

/// Does what the key says, while the menu is closed.
///
/// A short press looks for targets, and [`follow_search`] opens the menu if there are any. If the key is held, the menu opens
/// also without one, and the player looks around.
pub fn press(press: &Press, host: &mut impl Host) {
    if !host.can_choose() {
        return;
    }
    if !press.is_released() {
        if press.held >= host.settings().hold {
            host.messages().push(opening(true));
            host.order(Order::ShowWay(true));
        }
    } else if press.held >= 0.0 && host.search_state() == Search::Empty {
        if host.sees_target() {
            host.search(true);
        } else {
            host.play(NO_TARGET);
        }
    }
}

/// Opens the menu as soon as it is known that the player sees a target. This is [for every frame](crate::MenuKind::each_frame).
pub fn follow_search<E: Host>(host: &mut E, is_open: bool) {
    let state = host.search_state();
    if state != Search::Empty && !is_open {
        if !host.can_choose() || state == (Search::Done { sees_anybody: false }) {
            host.end_search();
            host.play(NO_TARGET);
        } else if state != Search::Waiting {
            host.messages().push(opening(false));
        }
    }
    if !host.critical().is_ready() {
        *host.announces_critical() = true;
    }
}

/// What one hears if nobody is there.
const NO_TARGET: &str = "UIVATSNoTarget";

/// Whether the menu that stops the game is open.
pub(super) fn is_paused<E>(reach: &Reach<'_, E>) -> bool {
    reach.is_open(GameMenu::Pause.name())
}
