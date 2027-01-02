//! What waits until an idle is over.
//!
//! An idle with several [steps](super::IdleFlags::SEQUENCE) goes on when the graph says that the step before has ended.

use std::collections::HashMap;

use f4_core::name::Name;

/// What follows an event of an idle that is a step, or the last one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Follows {
    /// Nothing: no other step comes after it.
    Nothing,
    /// The next step waits until the graph says that this one has ended.
    Waits,
    /// The next step can come at once, as this one is no event for a graph.
    AtOnce,
}

/// The start of the names of events that no graph gets.
const NO_EVENT: &str = "NA_";
/// What the graph adds to the name of an event to say that what it began is over.
const ENDED: &str = "_End";

impl Follows {
    /// What follows an event. `has_more` says whether there is another step.
    pub fn after(event: &str, has_more: bool) -> Self {
        let is_for_graph = !event.get(..NO_EVENT.len()).is_some_and(|start| start.eq_ignore_ascii_case(NO_EVENT));
        match (has_more, is_for_graph) {
            (false, _) => Self::Nothing,
            (true, true) => Self::Waits,
            (true, false) => Self::AtOnce,
        }
    }
}

/// What somebody will do when idles are over. `T` says how it goes on.
#[derive(Clone, Debug)]
pub struct Waiting<T>(HashMap<Name, T>);

impl<T> Default for Waiting<T> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<T> Waiting<T> {
    /// Lets something wait for the end of what `event` began. It takes the place of what waits for that already.
    pub fn add(&mut self, event: Name, next: T) {
        self.0.insert(event, next);
    }

    /// What goes on now that the graph has said something. Only events such as `JumpUp_End` end anything.
    pub fn take(&mut self, event: &str) -> Option<T> {
        let begun = event.len().checked_sub(ENDED.len()).filter(|&length| length > 0)?;
        let (name, end) = event.split_at_checked(begun)?;
        if !end.eq_ignore_ascii_case(ENDED) {
            return None;
        }
        self.0.remove(&Name::new(name))
    }

    /// Whether nothing waits.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
