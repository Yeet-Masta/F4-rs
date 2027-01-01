//! Health, skills and all other values of an actor: what they are at first, and what has changed them.
//!
//! A value has a **base**, which comes from the records of the person, the race and the class, or is worked out from
//! other values. On top of it are three [`Changes`], one for each [`Layer`]: what stays, what effects add for a time,
//! and what damage took. The value as it is now is the sum of the four.
//!
//! [`Values`] is what is kept for one actor. To ask or change it, one needs to know more: what the records say, and
//! how the actor is doing. So [`Rules::values`] puts all of that together for a moment, as [`ActorValues`].
//!
//! Much follows from some changes, such as that somebody without health dies. What this module cannot do itself it
//! tells the caller, as a list of [`Consequence`]s in the order in which they happened.
//!
//! **Health, action points, stamina and radiation** are stored apart from the others in the original. Somebody who
//! only asks for values cannot tell. It shows in saves, which have their changes in another place and always, also if
//! they are 0. Hence [`Values::KEPT_APART`].

mod actor;
mod costs;
mod known;
mod reactions;
mod records;
mod recovery;

mod sizes;
mod stored;

pub use self::{
    actor::{ActorValues, Fall, Limits, Owner, Rules, State, Tuning},
    costs::{Action, ActionCosts, Setting},
    known::{Known, Traits},
    reactions::{Consequence, Hand},
    records::Records,
    recovery::{Delays, Recovery},
    sizes::{Body, Sizes},
    stored::{Changes, Layer, StoredValues},
};

use f4_forms::{Link, actor_value::ActorValue};

/// The values of one actor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Values {
    /// The bases, and the changes of all values but [`KEPT_APART`](Self::KEPT_APART).
    pub stored: StoredValues,
    /// The changes of [`KEPT_APART`](Self::KEPT_APART).
    pub apart: [Changes; 4],
    /// Which of [`KEPT_APART`](Self::KEPT_APART) recover, because something took from them.
    pub is_damaged: [bool; 4],
    /// How long it takes until values begin to recover. Only actors near the player have this.
    pub delays: Option<Delays>,
}

impl Values {
    /// The values whose changes are always there, in the order of the original.
    pub const KEPT_APART: [Known; 4] = [Known::Health, Known::ActionPoints, Known::Stamina, Known::Rads];

    /// The place of a value among those that are kept apart.
    fn place_apart(value: Link<ActorValue>) -> Option<usize> {
        Self::KEPT_APART.iter().position(|kept| kept.link() == value)
    }

    /// What has changed a value, or nothing if nothing has.
    pub fn changes(&self, value: Link<ActorValue>) -> Option<Changes> {
        match Self::place_apart(value) {
            Some(place) => Some(self.apart[place]),
            None => self.stored.changes(value),
        }
    }

    /// What one layer adds to a value.
    pub fn change(&self, layer: Layer, value: Link<ActorValue>) -> f32 {
        self.changes(value).map_or(0.0, |changes| changes[layer])
    }

    /// Whether something took from a value that recovers, such as health. Nothing for values for which that is not
    /// kept.
    pub fn is_damaged(&self, value: Link<ActorValue>) -> Option<bool> {
        Self::place_apart(value).map(|place| self.is_damaged[place])
    }

    fn set_changes(&mut self, value: Link<ActorValue>, changes: Changes) {
        match Self::place_apart(value) {
            Some(place) => self.apart[place] = changes,
            None => self.stored.set_changes(value, changes),
        }
    }
}
