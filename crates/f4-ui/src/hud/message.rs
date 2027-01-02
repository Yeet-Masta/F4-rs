//! What the rest of the game tells the HUD.
//!
//! An [`Order`] goes the way of all [`Message`](f4_world::Message)s, so that one that comes before the HUD opens does not
//! reach it, as in the original. What is a value and not a single event is a [`Fact`](super::values::Fact) instead.

use f4_platform::input::layers::{Actions, Change, Sender};
pub use f4_world::message::{MeterKind, Order};

use super::modes::Mode;
use crate::names::Named;

/// The player does something else now, or stops doing it.
pub fn set_mode(mode: Mode, is_on: bool) -> Order {
    Order::SetMode { mode: mode.name(), is_on }
}

/// What the HUD is told at the beginning of the game, when a script sets its mode with `Game.SetCharGenHUDMode`. That mode
/// begins, and the others end.
pub fn for_beginning(number: u32) -> [Order; 3] {
    [1, 2, 3].map(|other| set_mode(Mode::of_beginning(other), other == number))
}

/// The order for a change of what the player may do, as less is shown while they cannot walk.
///
/// What a menu changes does not count, as menus have modes of their own. So walking can be allowed without the HUD
/// knowing it, and hears of it again with any other change.
pub fn for_change(change: &Change) -> Option<Order> {
    let Change::Actions { before, now, sender: Sender::Nobody | Sender::Gameplay | Sender::Script } = change else {
        return None;
    };
    let can_move = now.contains(Actions::MOVEMENT);
    let is_news = can_move || before.contains(Actions::MOVEMENT);
    is_news.then(|| set_mode(Mode::MovementDisabled, !can_move))
}
