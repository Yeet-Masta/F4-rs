//! What the rest of the game tells the HUD.
//!
//! Messages to the HUD go the way of all [`Message`]s, so that one that comes before the HUD opens does not reach it, as
//! in the original. What is a value and not a single event is a [`Fact`](super::values::Fact) instead.

use std::sync::Arc;

use f4_core::name::Name;
use f4_forms::FormId;
use f4_platform::input::layers::{Actions, Change, Sender};
use f4_world::{Message, MessageKind, Payload};

use super::modes::Mode;
use crate::names::{GameMenu, Named, named};

named! {
    /// A kind of [`Order`], by the name that the original has for it.
    pub enum Kind {
        /// [`Order::SetMode`]
        SetMode = "HDT_SET_MODE",
        /// [`Order::KeepMeter`]
        KeepMeter = "HDT_SET_FORCE_SHOW_METER",
        /// [`Order::FlashMeter`]
        FlashMeter = "HDT_FLASH_METER",
        /// [`Order::RefreshMeters`]
        RefreshMeters = "HDT_REFRESH_METERS",
        /// [`Order::ShowHit`]
        ShowHit = "HDT_SHOW_HIT_MARKER",
        /// [`Order::ShowLocation`]
        ShowLocation = "HDT_SHOW_LOCATION",
    }
}

named! {
    /// A meter that others can keep on the screen. The original has numbers for them, and no names.
    pub enum MeterKind {
        /// Action points.
        ActionPoints = "ActionPoints",
        /// How near the next critical hit is.
        Critical = "Critical",
        /// The health of an enemy.
        EnemyHealth = "EnemyHealth",
        /// Experience.
        Experience = "Experience",
        /// The player's health.
        Health = "Health",
        /// Radiation.
        Radiation = "Radiation",
    }
}

/// Something that the HUD has to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// The player does something else now, or stops doing it.
    SetMode {
        /// What they do.
        mode: Mode,
        /// Whether they do it now.
        is_on: bool,
    },
    /// A meter stays on the screen, or goes when nothing is new.
    KeepMeter {
        /// Which one.
        meter: MeterKind,
        /// Whether it stays.
        is_kept: bool,
    },
    /// The meter of an actor value blinks, as there is not enough of it.
    FlashMeter(FormId),
    /// All meters are shown for a while, as they may have changed while nobody saw them.
    RefreshMeters,
    /// The player has hit somebody.
    ShowHit,
    /// The player comes to a place with this name.
    ShowLocation(Arc<str>),
}

impl Order {
    /// The messages for the beginning of the game, when a script sets its mode with `Game.SetCharGenHUDMode`. That mode
    /// begins, and the others end.
    pub fn for_beginning(number: u32) -> [Self; 3] {
        [1, 2, 3].map(|other| Self::SetMode { mode: Mode::of_beginning(other), is_on: other == number })
    }

    /// The order for a change of what the player may do, as less is shown while they cannot walk.
    ///
    /// What a menu changes does not count, as menus have modes of their own. So walking can be allowed without the HUD
    /// knowing it, and hears of it again with any other change.
    pub fn for_change(change: &Change) -> Option<Self> {
        let Change::Actions { before, now, sender: Sender::Nobody | Sender::Gameplay | Sender::Script } = change else {
            return None;
        };
        let can_move = now.contains(Actions::MOVEMENT);
        let is_news = can_move || before.contains(Actions::MOVEMENT);
        is_news.then_some(Self::SetMode { mode: Mode::MovementDisabled, is_on: !can_move })
    }

    /// The message that brings it to the HUD.
    pub fn message(&self) -> Message {
        let (kind, payload) = match self {
            Self::SetMode { mode, is_on } => (Kind::SetMode, yes_or_no(mode.name(), *is_on)),
            Self::KeepMeter { meter, is_kept } => (Kind::KeepMeter, yes_or_no(meter.name(), *is_kept)),
            Self::FlashMeter(value) => (Kind::FlashMeter, Payload::Form(*value)),
            Self::RefreshMeters => (Kind::RefreshMeters, Payload::None),
            Self::ShowHit => (Kind::ShowHit, Payload::None),
            Self::ShowLocation(text) => (Kind::ShowLocation, Payload::Text(Arc::clone(text))),
        };
        let payload = Payload::Named(kind.name(), Box::new(payload));
        Message { menu: GameMenu::Hud.name(), kind: MessageKind::Update, payload }
    }

    /// What a message wants, if it is one of these.
    pub fn of(message: &Message) -> Option<Self> {
        let Payload::Named(kind, payload) = &message.payload else { return None };
        match (Kind::find(*kind)?, &**payload) {
            (Kind::SetMode, Payload::Named(mode, is_on)) => {
                Some(Self::SetMode { mode: Mode::find(*mode)?, is_on: **is_on == Payload::Bool(true) })
            }
            (Kind::KeepMeter, Payload::Named(meter, is_kept)) => {
                Some(Self::KeepMeter { meter: MeterKind::find(*meter)?, is_kept: **is_kept == Payload::Bool(true) })
            }
            (Kind::FlashMeter, Payload::Form(value)) => Some(Self::FlashMeter(*value)),
            (Kind::RefreshMeters, _) => Some(Self::RefreshMeters),
            (Kind::ShowHit, _) => Some(Self::ShowHit),
            (Kind::ShowLocation, Payload::Text(text)) => Some(Self::ShowLocation(Arc::clone(text))),
            (Kind::SetMode | Kind::KeepMeter | Kind::FlashMeter | Kind::ShowLocation, _) => None,
        }
    }
}

fn yes_or_no(name: Name, is_so: bool) -> Payload {
    Payload::Named(name, Box::new(Payload::Bool(is_so)))
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;
    use f4_world::{Message, Payload};

    use super::{MeterKind, Mode, Order};

    #[test]
    fn orders_arrive_as_they_were_sent() {
        for order in [
            Order::SetMode { mode: Mode::Pipboy, is_on: true },
            Order::SetMode { mode: Mode::Pipboy, is_on: false },
            Order::KeepMeter { meter: MeterKind::Critical, is_kept: true },
            Order::FlashMeter(FormId(0x2d5)),
            Order::RefreshMeters,
            Order::ShowHit,
            Order::ShowLocation("Sanctuary".into()),
        ] {
            assert_eq!(Order::of(&order.message()), Some(order));
        }
        assert_eq!(Order::of(&Message { payload: Payload::Bool(true), ..Order::ShowHit.message() }), None);
    }
}
