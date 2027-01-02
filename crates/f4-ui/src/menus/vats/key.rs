//! What the key for V.A.T.S. does while the menu is closed.

use f4_platform::input::event::Press;
use f4_world::{Message, MessageKind, Payload};

use super::{Host, Order, Search};
use crate::{
    menu::Reach,
    names::{GameMenu, Named},
};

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
