//! What happens to things and people, and who is told.
//!
//! Whoever lets something happen [sends](Events::send) an [`Event`] and goes on. They need not know who wants to hear
//! of it. All events of a frame go into one queue, in the order in which they were sent. Scripts, quests, statistics,
//! menus and extenders are [`Listeners`], each for the kinds of events that they joined. At certain points of the frame,
//! whoever runs it [delivers](Events::deliver) the queue.
//!
//! # Who is told in which order
//!
//! - One event after the other, and each to its listeners in their order, which is mostly that in which they joined.
//! - What a listener sends while it is told comes next, before the following listener gets the event that it was told
//!   of. So a cause may reach somebody later than what followed from it, as in the original, which calls its listeners
//!   at once.
//! - Listeners can come and go meanwhile. Who leaves is not told any more. Who joins is told of the next event, but
//!   not of one that somebody is told of at the moment, nor of what followed from that.
//! - A listener can [keep](ControlFlow::Break) an event from those who come after it. Nobody in the original does.
//!
//! # When to deliver
//!
//! The original tells everybody in the middle of whatever sends the event. The queue has to be empty before anything
//! looks at what listeners do, at the latest when a stage of the frame ends. It also has to be empty before the game is
//! saved or loaded, as scripts do not listen meanwhile.

mod event;
mod follow_up;
mod hit;
mod listeners;

use std::{collections::VecDeque, ops::ControlFlow};

pub use self::{
    event::{Boundary, CombatState, Contact, Event, EventKind, ItemNumber, Journey, PackageChange, QuestChange},
    follow_up::{BadFollowUp, FollowUp},
    hit::{Hit, Strike, StrikeFlags},
    listeners::Listeners,
};

/// What happened, and nobody was told of yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Events {
    waiting: VecDeque<Event>,
}

/// What a listener does when it is told of an event. It is done in this order as soon as the listener is ready.
#[derive(Debug)]
pub struct Reply<L> {
    steps: Vec<Step<L>>,
}

/// One thing that a listener does.
#[derive(Debug)]
enum Step<L> {
    Send(Event),
    Join(EventKind, L),
    Leave(EventKind, L),
}

/// What lets one listener hear of an event.
type Hear<'a, L> = dyn FnMut(L, &Event, &mut Reply<L>) -> ControlFlow<()> + 'a;

/// How many events can follow from each other, each sent by somebody who was told of the one before.
///
/// The original counts them for each kind in a byte with a sign. It has no limit and runs out of memory for its stack
/// if listeners answer each other without an end.
const LONGEST_CHAIN: usize = 127;

impl Events {
    /// Notes that something happened.
    pub fn send(&mut self, event: Event) {
        self.waiting.push_back(event);
    }

    /// Whether everybody was told of everything.
    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// Tells all listeners of all that happened, in the order that the [module](self) describes.
    ///
    /// `hear` lets one listener do what it does with an event. What it sends, and who joins or leaves meanwhile, goes
    /// into the [`Reply`]. If it calls something that sends to another queue of the game, it can move that over with
    /// [`Reply::send_all`].
    ///
    /// Afterwards the queue is empty, unless listeners answer each other without an end. After 127 events that followed
    /// from each other, the next one waits until this is called again.
    pub fn deliver<L: Copy + PartialEq>(
        &mut self,
        listeners: &mut Listeners<L>,
        mut hear: impl FnMut(L, &Event, &mut Reply<L>) -> ControlFlow<()>,
    ) {
        for event in std::mem::take(&mut self.waiting) {
            self.tell(&event, 1, listeners, &mut hear);
        }
    }

    /// Tells the listeners of one event, which is the `link`th of a chain, and of what follows from it.
    fn tell<L: Copy + PartialEq>(
        &mut self,
        event: &Event,
        link: usize,
        listeners: &mut Listeners<L>,
        hear: &mut Hear<'_, L>,
    ) {
        let kind = event.kind();
        listeners.begin(kind);
        let mut place = 0;
        while let Some(listener) = listeners.next(kind, &mut place) {
            let mut reply = Reply { steps: Vec::new() };
            let flow = hear(listener, event, &mut reply);
            for step in reply.steps {
                match step {
                    Step::Send(next) if link < LONGEST_CHAIN => self.tell(&next, link + 1, listeners, hear),
                    Step::Send(next) => self.send(next),
                    Step::Join(kind, listener) => listeners.join(kind, listener),
                    Step::Leave(kind, listener) => listeners.leave(kind, listener),
                }
            }
            if flow.is_break() {
                break;
            }
        }
        listeners.end(kind);
    }
}

impl<L> Reply<L> {
    /// Notes that something happened because of the event. It is told next.
    pub fn send(&mut self, event: Event) {
        self.steps.push(Step::Send(event));
    }

    /// Does the same for all that waits in a queue, which is empty then.
    pub fn send_all(&mut self, events: &mut Events) {
        self.steps.extend(events.waiting.drain(..).map(Step::Send));
    }

    /// Lets somebody listen, as [`Listeners::join`].
    pub fn join(&mut self, kind: EventKind, listener: L) {
        self.steps.push(Step::Join(kind, listener));
    }

    /// Lets somebody listen no longer, as [`Listeners::leave`].
    pub fn leave(&mut self, kind: EventKind, listener: L) {
        self.steps.push(Step::Leave(kind, listener));
    }
}

#[cfg(test)]
mod tests;
