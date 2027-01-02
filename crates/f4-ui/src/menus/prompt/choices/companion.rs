//! What a companion can be told when the player looks at them while giving orders.

use std::sync::Arc;

use super::{Choice, Slot};

/// What is known about the companion to whom the player gives orders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Companion {
    /// Whether they wait for an order of the player.
    pub takes_orders: bool,
    /// Whether the player could pick them up from here, if they were a thing.
    pub is_near: bool,
    /// Whether they are on the ground and wait for help, as they cannot die.
    pub is_down: bool,
    /// Whether the player looks at them.
    pub is_looked_at: bool,
    /// What they refuse, by the keywords that they have.
    pub refuses: Refusals,
}

/// Keywords of companions. Each is a default object.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Refusals {
    /// Everything.
    pub all: bool,
    /// To take orders.
    pub orders: bool,
    /// To trade.
    pub trade: bool,
    /// To talk.
    pub talk: bool,
}

/// The actions for a companion.
#[derive(Clone, Debug, Default)]
pub struct Commands {
    is_offered: bool,
    refuses: Refusals,
    /// What the companion would do with what the player looks at.
    order: Arc<str>,
}

impl Commands {
    /// Learns what the player looks at, while they give orders. At other times, nothing changes.
    ///
    /// `order` is the text for what the companion would do.
    pub fn look(&mut self, companion: Option<Companion>, order: impl FnOnce() -> Arc<str>) {
        self.is_offered = companion.is_some_and(|companion| {
            companion.takes_orders
                && companion.is_near
                && !companion.is_down
                && companion.is_looked_at
                && !companion.refuses.all
        });
        self.refuses = companion.unwrap_or_default().refuses;
        if self.is_offered {
            self.order = order();
        }
    }

    /// What is in a slot.
    pub fn offer<S>(&self, slot: Slot, source: S) -> Option<Choice<S>> {
        let (text, is_refused) = match slot {
            Slot::A => (Arc::clone(&self.order), self.refuses.orders),
            Slot::B => ("$CANCEL".into(), false),
            Slot::X => ("$TRADE".into(), self.refuses.trade),
            Slot::Y => ("$TALK".into(), self.refuses.talk),
        };
        self.is_offered.then(|| Choice { slot, text, is_enabled: !is_refused, source })
    }
}

/// Who carries out what the player chose for the companion.
pub trait CompanionHost {
    /// Nobody waits for an order of the player any more.
    fn stop_commanding(&mut self);

    /// The companion goes on with what they did before.
    fn end_command_state(&mut self);

    /// Uses what the player looks at. That gives an order if somebody waits for one, and otherwise the player talks to
    /// whom they look at.
    fn use_target(&mut self);

    /// Whether the companion still has an order to carry out.
    fn has_order(&self) -> bool;

    /// The player says that it is over, with a topic for this (type 1, subtype 11).
    fn say_it_is_over(&mut self);

    /// Whether the companion says something now.
    fn is_talking(&self) -> bool;

    /// The companion says something about trading (type 4, subtype 23), and trades after it. Says whether there is a line
    /// for it.
    fn greet_for_trade(&mut self) -> bool;

    /// Opens the things of the companion.
    fn trade(&mut self);
}

/// Carries out an action.
pub fn choose(slot: Slot, host: &mut impl CompanionHost) {
    match slot {
        Slot::A => host.use_target(),
        Slot::B => {
            host.end_command_state();
            if !host.has_order() {
                host.say_it_is_over();
            }
        }
        Slot::X => {
            host.stop_commanding();
            host.end_command_state();
            if host.is_talking() || !host.greet_for_trade() {
                host.trade();
            }
        }
        Slot::Y => {
            host.stop_commanding();
            host.end_command_state();
            host.use_target();
        }
    }
}
