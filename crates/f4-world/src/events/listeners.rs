//! Who wants to be told of what.

use super::EventKind;

/// Who listens to which kinds of [events](super::Event), in the order in which they are told.
///
/// A listener is whatever tells them apart, such as an enum of the parts of the game. Others can add their own.
#[derive(Clone, Debug)]
pub struct Listeners<L> {
    audiences: [Audience<L>; EventKind::ALL.len()],
}

/// Who listens to one kind of events.
#[derive(Clone, Debug)]
struct Audience<L> {
    present: Vec<L>,
    /// Who joined while somebody was told of such an event.
    joining: Vec<L>,
    /// Who left meanwhile.
    leaving: Vec<L>,
    /// How many such events are being told, each because of the one before.
    telling: usize,
}

impl<L> Default for Audience<L> {
    fn default() -> Self {
        Self { present: Vec::new(), joining: Vec::new(), leaving: Vec::new(), telling: 0 }
    }
}

impl<L> Default for Listeners<L> {
    fn default() -> Self {
        Self { audiences: std::array::from_fn(|_| Audience::default()) }
    }
}

impl<L: Copy + PartialEq> Listeners<L> {
    /// Lets somebody listen to a kind of events, after all who already do. Nobody is told twice.
    pub fn join(&mut self, kind: EventKind, listener: L) {
        let audience = self.audience(kind);
        add(if audience.telling > 0 { &mut audience.joining } else { &mut audience.present }, listener);
        remove(&mut audience.leaving, listener);
    }

    /// Lets somebody listen no longer. The last one who listens takes their place in the order.
    pub fn leave(&mut self, kind: EventKind, listener: L) {
        let audience = self.audience(kind);
        if audience.telling > 0 {
            add(&mut audience.leaving, listener);
        } else {
            remove(&mut audience.present, listener);
        }
        remove(&mut audience.joining, listener);
    }

    /// Who is told of a kind of events, in this order, if nobody joins or leaves before.
    pub fn of(&self, kind: EventKind) -> &[L] {
        &self.audiences[kind as usize].present
    }

    /// Begins to tell of an event.
    pub(super) fn begin(&mut self, kind: EventKind) {
        let audience = self.audience(kind);
        if audience.telling == 0 {
            for listener in audience.joining.drain(..) {
                add(&mut audience.present, listener);
            }
        }
        audience.telling += 1;
    }

    /// The next one to tell, counting from `place`, which goes on behind them.
    pub(super) fn next(&self, kind: EventKind, place: &mut usize) -> Option<L> {
        let audience = &self.audiences[kind as usize];
        while let Some(&listener) = audience.present.get(*place) {
            *place += 1;
            if !audience.leaving.contains(&listener) {
                return Some(listener);
            }
        }
        None
    }

    /// Ends what [`begin`](Self::begin) began.
    pub(super) fn end(&mut self, kind: EventKind) {
        let audience = self.audience(kind);
        audience.telling -= 1;
        if audience.telling == 0 {
            for listener in audience.leaving.drain(..) {
                remove(&mut audience.present, listener);
            }
        }
    }

    fn audience(&mut self, kind: EventKind) -> &mut Audience<L> {
        &mut self.audiences[kind as usize]
    }
}

fn add<L: PartialEq>(list: &mut Vec<L>, listener: L) {
    if !list.contains(&listener) {
        list.push(listener);
    }
}

/// Takes somebody out of a list. The last one fills the gap, so the order of the others stays but for that one.
fn remove<L: PartialEq>(list: &mut Vec<L>, listener: L) {
    if let Some(place) = list.iter().position(|other| *other == listener) {
        list.swap_remove(place);
    }
}
