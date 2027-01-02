//! Who wants to know what animations say.

use f4_core::name::Name;
use f4_forms::FormId;

use super::{Listener, REFERENCE, object};
use crate::{Handle, Request, StackId, Value, Waiting};

/// Scripts that are told what the animations of things say, and those that stand still until it is said.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Animations(Vec<Wanted>);

/// What somebody wants to hear. There always is somebody.
#[derive(Clone, Debug, PartialEq)]
struct Wanted {
    sender: FormId,
    event: Name,
    /// Stacks that stand still, in the order in which they began. One that waits for several things is in each, also
    /// twice in one.
    waiting: Vec<StackId>,
    /// Scripts that are told each time.
    listeners: Vec<Listener>,
}

impl Animations {
    fn wanted_mut(&mut self, sender: FormId, event: Name) -> &mut Wanted {
        let place = self.0.iter().position(|wanted| wanted.sender == sender && wanted.event == event);
        let place = place.unwrap_or_else(|| {
            self.0.push(Wanted { sender, event, waiting: Vec::new(), listeners: Vec::new() });
            self.0.len() - 1
        });
        &mut self.0[place]
    }

    fn is_known(&self, sender: FormId) -> bool {
        self.0.iter().any(|wanted| wanted.sender == sender)
    }

    /// Tells a script each time when the animations of a reference say this. This is `RegisterForAnimationEvent`.
    ///
    /// `has_animations` says whether the reference has any now. Otherwise nobody can hear it, and this gives `false`.
    pub fn register(&mut self, listener: Listener, sender: FormId, event: Name, has_animations: bool) -> bool {
        if !has_animations && !self.is_known(sender) {
            return false;
        }
        let listeners = &mut self.wanted_mut(sender, event).listeners;
        if !listeners.contains(&listener) {
            listeners.push(listener);
        }
        true
    }

    /// Lets a script no longer know of it. This is `UnregisterForAnimationEvent`.
    pub fn unregister(&mut self, listener: Listener, sender: FormId, event: Name) {
        for wanted in self.0.iter_mut().filter(|wanted| wanted.sender == sender && wanted.event == event) {
            wanted.listeners.retain(|&other| other != listener);
        }
        self.clean();
    }

    /// Lets a script no longer know of anything that animations say.
    pub fn unregister_all(&mut self, listener: Listener) {
        for wanted in &mut self.0 {
            wanted.listeners.retain(|&other| other != listener);
        }
        self.clean();
    }

    /// Lets a script stand still until animations have said all of this, each by another reference or not. It gets `true`
    /// then, or `false` if the last of these references has no animations any more.
    ///
    /// `has_animations` says it of a reference. If one has none, this gives nothing, as the script cannot wait for it.
    pub fn wait(
        &mut self,
        waiting: Waiting<bool>,
        events: &[(FormId, Name)],
        has_animations: impl Fn(FormId) -> bool,
    ) -> Option<Waiting<bool>> {
        if !events.iter().all(|&(sender, _)| self.is_known(sender) || has_animations(sender)) {
            return None;
        }
        for &(sender, event) in events {
            self.wanted_mut(sender, event).waiting.push(waiting.stack());
        }
        Some(waiting)
    }

    /// Says that the animations of a reference have said something.
    pub fn tell(&mut self, sender: FormId, event: Name, requests: &mut Vec<Request>) {
        let Some(place) = self.0.iter().position(|wanted| wanted.sender == sender && wanted.event == event) else {
            return;
        };
        self.end_waits(place, true, requests);
        let listeners = self.0[place].listeners.iter();
        requests.extend(listeners.map(|listener| listener.tell("OnAnimationEvent", said_by(sender, event))));
        self.clean();
    }

    /// Says that a reference has no animations any more. Who wanted to hear something of them is forgotten, and is told
    /// that it will never come, unless the reference itself is gone.
    pub fn forget_animations(&mut self, sender: FormId, is_there: bool, requests: &mut Vec<Request>) {
        while let Some(place) = self.0.iter().position(|wanted| wanted.sender == sender) {
            self.end_waits(place, false, requests);
            let Wanted { event, listeners, .. } = self.0.remove(place);
            let tell = |listener: Listener| listener.tell("OnAnimationEventUnregistered", said_by(sender, event));
            requests.extend(listeners.into_iter().filter(|_| is_there).map(tell));
        }
    }

    pub(super) fn listeners_mut(&mut self) -> impl Iterator<Item = &mut Listener> {
        self.0.iter_mut().flat_map(|wanted| &mut wanted.listeners)
    }

    /// Lets those go on who waited for one thing, and for nothing else.
    fn end_waits(&mut self, place: usize, was_said: bool, requests: &mut Vec<Request>) {
        let mut waiting = std::mem::take(&mut self.0[place].waiting).into_iter();
        while let Some(stack) = waiting.next() {
            let is_over =
                !waiting.as_slice().contains(&stack) && !self.0.iter().any(|wanted| wanted.waiting.contains(&stack));
            if is_over {
                requests.push(Waiting::new(stack).done(was_said));
            }
        }
    }

    fn clean(&mut self) {
        self.0.retain(|wanted| !wanted.waiting.is_empty() || !wanted.listeners.is_empty());
    }
}

/// What an event about an animation says.
fn said_by(sender: FormId, event: Name) -> Vec<Value> {
    vec![object(Some(Handle::Form(sender)), REFERENCE), Value::Text(event.to_string().into())]
}
