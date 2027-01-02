//! Who wants to know when somebody sees something, or does not see it any more.

use f4_core::name::Name;

use super::{Listener, REFERENCE, distance::remove_fast, object};
use crate::{Handle, Request};

/// What has to change for a script to be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sight {
    /// The viewer sees the target.
    Gained,
    /// The viewer does not see the target.
    Lost,
}

/// The parts of two models between which there has to be nothing. An empty name stands for the whole thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nodes {
    /// The part of the viewer.
    pub viewer: Name,
    /// The part of the target.
    pub target: Name,
}

/// What a look at something gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// Whether it is seen.
    pub is_seen: bool,
    /// Whether that took a ray through the world. There is at most one for each frame.
    pub took_ray: bool,
}

/// Looks for scripts. Both functions give nothing if one of the two is gone.
pub trait Eyes {
    /// Whether an actor sees something, as the AI knows it. Nothing for a viewer who is no actor.
    fn detects(&mut self, viewer: Handle, target: Handle) -> Option<Look>;

    /// Whether nothing is between two things.
    fn sees(&mut self, viewer: Handle, target: Handle, nodes: Nodes) -> Option<Look>;
}

/// Scripts that are told once when somebody sees something, or does not.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sights {
    watched: Vec<Watched>,
    /// Which one is the next to be looked at.
    next: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Watched {
    listener: Listener,
    viewer: Handle,
    target: Handle,
    sight: Sight,
    /// Nothing means that the AI of the viewer decides.
    nodes: Option<Nodes>,
}

impl Sights {
    /// Tells a script once when an actor sees something or does not, or with `nodes` when there is nothing between two
    /// things. Either way, it does not wait for the same two in another way any more. This is
    /// `RegisterForDetectionLOSGain`, `RegisterForDirectLOSGain` and their opposites.
    pub fn register(&mut self, listener: Listener, viewer: Handle, target: Handle, sight: Sight, nodes: Option<Nodes>) {
        let new = Watched { listener, viewer, target, sight, nodes };
        if let Some(place) = self.watched.iter().position(|old| old.is_about(listener, viewer, target)) {
            if self.watched[place].nodes.is_some() == nodes.is_some() {
                self.watched[place] = new;
                return;
            }
            self.watched.swap_remove(place);
        }
        self.watched.push(new);
    }

    /// Lets a script no longer wait for what somebody sees of something. This is `UnregisterForLOS`.
    pub fn unregister(&mut self, listener: Listener, viewer: Handle, target: Handle) {
        if let Some(place) = self.watched.iter().position(|old| old.is_about(listener, viewer, target)) {
            self.watched.swap_remove(place);
        }
    }

    /// Lets a script no longer wait for what anybody sees.
    pub fn unregister_all(&mut self, listener: Listener) {
        remove_fast(&mut self.watched, |watched| watched.listener == listener);
    }

    /// Lets nobody wait for a thing that is gone.
    pub(super) fn forget_thing(&mut self, thing: Handle) {
        self.watched.retain(|watched| watched.viewer != thing && watched.target != thing);
    }

    pub(super) fn rename(&mut self, from: Handle, to: Handle) {
        let things = self.watched.iter_mut().flat_map(|watched| [&mut watched.viewer, &mut watched.target]);
        for thing in things.filter(|thing| **thing == from) {
            *thing = to;
        }
    }

    pub(super) fn listeners_mut(&mut self) -> impl Iterator<Item = &mut Listener> {
        self.watched.iter_mut().map(|watched| &mut watched.listener)
    }

    /// Looks for one script after the other, until one look took a ray or all had their turn, and tells those who waited
    /// for what came out. Once in each frame, which goes on where the last one stopped.
    pub fn update(&mut self, eyes: &mut impl Eyes, requests: &mut Vec<Request>) {
        if self.next >= self.watched.len() {
            self.next = 0;
        }
        let mut start = self.next;
        while let Some(watched) = self.watched.get(self.next) {
            let look = watched.look(eyes);
            let took_ray = look.is_some_and(|look| look.took_ray);
            let told = look.and_then(|look| watched.tell(look));
            let is_told = told.is_some();
            requests.extend(told);
            if is_told {
                self.watched.swap_remove(self.next);
                if self.next >= self.watched.len() {
                    self.next = 0;
                }
                start = start.min(self.watched.len().saturating_sub(1));
            } else {
                self.next = (self.next + 1) % self.watched.len();
            }
            // If somebody was told, the one where it began gets another turn.
            if took_ray || !is_told && self.next == start {
                break;
            }
        }
    }
}

impl Watched {
    fn is_about(&self, listener: Listener, viewer: Handle, target: Handle) -> bool {
        self.listener == listener && self.viewer == viewer && self.target == target
    }

    fn look(&self, eyes: &mut impl Eyes) -> Option<Look> {
        match self.nodes {
            Some(nodes) => eyes.sees(self.viewer, self.target, nodes),
            None => eyes.detects(self.viewer, self.target),
        }
    }

    /// What the script is told, if it waited for this.
    fn tell(&self, look: Look) -> Option<Request> {
        let event = match (self.sight, look.is_seen) {
            (Sight::Gained, true) => "OnGainLOS",
            (Sight::Lost, false) => "OnLostLOS",
            (Sight::Gained, false) | (Sight::Lost, true) => return None,
        };
        let things = [self.viewer, self.target].map(|thing| object(Some(thing), REFERENCE));
        Some(self.listener.tell(event, things.into()))
    }
}
