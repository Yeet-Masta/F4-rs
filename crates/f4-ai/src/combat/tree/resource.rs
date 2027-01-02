//! What only one thread can have at a time, such as the legs or the hands.

use std::num::NonZero;

use f4_core::name::Name;

use super::{Machine, Mind, Status, thread::ThreadKey};

/// The importance of whoever [seizes](super::Here::seize) something, or takes it away from all.
const ABOVE_ALL: u32 = u32::MAX;

/// Something that only one thread can have.
#[derive(Debug)]
pub(super) struct Resource {
    pub(super) name: Name,
    /// How many nodes are about it at the moment. It is forgotten with the last one.
    users: usize,
    /// The thread that was started for it, and not the one that asked.
    pub(super) owner: Option<ThreadKey>,
    /// Owners that were interrupted, the last one last.
    pub(super) interrupted: Vec<ThreadKey>,
    /// All who have asked, with their importance, the most important one last.
    pub(super) claims: Vec<(u32, ThreadKey)>,
}

/// What came of asking for a resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Claimed {
    /// It is there.
    Yes,
    /// It will be there when the owner has been broken off.
    Soon,
    /// Somebody more important has it.
    No,
}

impl Resource {
    fn new(name: Name) -> Self {
        Self { name, users: 0, owner: None, interrupted: Vec::new(), claims: Vec::new() }
    }

    /// Notes a new claim, and keeps the order. Of two that are equally important, the older one stays first, unless
    /// there are more: then it depends on where the search meets them.
    fn add_claim(&mut self, priority: u32, thread: ThreadKey) {
        let (mut low, mut high) = (0, self.claims.len());
        while low < high {
            let middle = (low + high - 1) / 2;
            match self.claims[middle].0.cmp(&priority) {
                std::cmp::Ordering::Less => low = middle + 1,
                std::cmp::Ordering::Equal => {
                    low = middle;
                    break;
                }
                std::cmp::Ordering::Greater => high = middle,
            }
        }
        self.claims.insert(low, (priority, thread));
    }

    fn remove_claim(&mut self, thread: ThreadKey) {
        if let Some(place) = self.claims.iter().position(|&(_, other)| other == thread) {
            self.claims.remove(place);
        }
    }
}

impl<M: Mind> Machine<M> {
    /// The importance of what has a resource, or wants it. 0 if nobody does.
    pub fn priority_of(&self, resource: Name) -> u32 {
        self.resource(resource).and_then(|resource| resource.claims.last()).map_or(0, |&(priority, _)| priority)
    }

    fn resource(&self, name: Name) -> Option<&Resource> {
        self.resources.iter().find(|resource| resource.name == name)
    }

    /// Forgets owners that are not there any more. One can end while it is interrupted, or give back what somebody else
    /// has by then.
    fn forget_gone_owners(&mut self, name: Name) {
        let Some(resource) = self.resources.iter_mut().find(|resource| resource.name == name) else { return };
        resource.owner = resource.owner.filter(|&owner| self.threads.contains_key(owner));
        resource.interrupted.retain(|&owner| self.threads.contains_key(owner));
    }

    /// Finds a resource, or makes it if nobody needed it so far.
    pub(super) fn resource_mut(&mut self, name: Name) -> &mut Resource {
        let place = self.resources.iter().position(|resource| resource.name == name).unwrap_or_else(|| {
            self.resources.push(Resource::new(name));
            self.resources.len() - 1
        });
        &mut self.resources[place]
    }

    /// Keeps a resource for a node.
    pub(super) fn use_resource(&mut self, name: Name) {
        self.resource_mut(name).users += 1;
    }

    /// Lets a node forget about a resource.
    pub(super) fn leave_resource(&mut self, name: Name) {
        let resource = self.resource_mut(name);
        resource.users = resource.users.saturating_sub(1);
        if resource.users == 0 {
            self.resources.retain(|resource| resource.name != name);
        }
    }

    /// Asks for a resource. Whoever has it is broken off or interrupted if this is more important.
    pub(super) fn claim(&mut self, name: Name, thread: ThreadKey, priority: u32, interrupts: bool) -> Claimed {
        self.forget_gone_owners(name);
        let resource = self.resource_mut(name);
        resource.add_claim(priority, thread);
        let is_first = resource.claims.last().is_some_and(|&(_, first)| first == thread);
        let Some(owner) = resource.owner else {
            return if is_first { Claimed::Yes } else { Claimed::No };
        };
        if thread == owner || self.is_below(thread, owner) {
            return Claimed::Yes;
        }
        if !is_first {
            return Claimed::No;
        }
        if !interrupts {
            self.abort(owner);
            return Claimed::Soon;
        }
        self.suspend(owner);
        self.resource_mut(name).interrupted.push(owner);
        Claimed::Yes
    }

    /// Takes a claim back. If the owner was started for it, the next one gets the resource.
    pub(super) fn release(&mut self, name: Name, thread: ThreadKey) {
        let resource = self.resource_mut(name);
        resource.remove_claim(thread);
        let Some(&(_, first)) = resource.claims.last() else {
            resource.owner = None;
            return;
        };
        let Some(owner) = resource.owner else { return };
        let Some(owning) = self.threads.get(owner) else { return };
        if owning.parent == Some(thread) {
            self.clear_owner(name, Some(owner));
        } else if owning.status != Status::Aborted
            && (owner == thread || self.is_below(thread, owner))
            && !self.are_related(first, owner)
        {
            // It had the resource only for the claim that is gone now, and somebody else waits for it.
            self.abort(owner);
        }
    }

    /// Notes that the owner has ended. Who was interrupted goes on, or else the most important one that waits. But who
    /// was interrupted is broken off if the most important one is not about the same.
    pub(super) fn clear_owner(&mut self, name: Name, thread: Option<ThreadKey>) {
        self.forget_gone_owners(name);
        let resource = self.resource_mut(name);
        if resource.owner != thread {
            return;
        }
        resource.owner = None;
        let Some(&(_, first)) = resource.claims.last() else { return };
        let Some(interrupted) = resource.interrupted.pop() else {
            self.resume(first);
            return;
        };
        resource.owner = Some(interrupted);
        self.end_suspension(interrupted);
        if !self.are_related(interrupted, first) {
            self.abort(interrupted);
        }
    }

    /// Takes a resource away from everybody. Says whether nobody is left who was interrupted, so that the thread need
    /// not wait for them.
    pub(super) fn reset(&mut self, name: Name, thread: ThreadKey) -> bool {
        let resource = self.resource_mut(name);
        resource.claims.push((ABOVE_ALL, thread));
        let (nobody_waits, owner) = (resource.interrupted.is_empty(), resource.owner);
        self.clear_owner(name, owner);
        nobody_waits
    }

    /// Ends what [`reset`](Self::reset) did. The first thread of the most important claim owns the resource again.
    pub(super) fn finish_reset(&mut self, name: Name, thread: ThreadKey) {
        let resource = self.resource_mut(name);
        resource.remove_claim(thread);
        if resource.owner.is_none()
            && let Some(&(_, first)) = resource.claims.last()
        {
            let child = self.threads.get(first).and_then(|first| first.children.first().copied());
            self.resource_mut(name).owner = child;
        }
    }

    /// Changes how important the most important claim is, if the thread was started for it and it stays the most
    /// important one. Gives the importance that it had.
    pub(super) fn reprioritize(&mut self, name: Name, thread: ThreadKey, priority: u32) -> Option<NonZero<u32>> {
        let resource = self.resource(name)?;
        let (&(previous, first), others) = resource.claims.split_last()?;
        let stays_first = others.last().is_none_or(|&(next, _)| next <= priority);
        if !stays_first || !self.is_below(thread, first) {
            return None;
        }
        if let Some(claim) = self.resource_mut(name).claims.last_mut() {
            claim.0 = priority;
        }
        NonZero::new(previous)
    }

    /// Takes a resource away from all others until [`give_back`](Self::give_back). Says whether it worked. If no node
    /// is about it at the moment, this has no effect on later ones.
    pub(super) fn seize(&mut self, name: Name, thread: ThreadKey) -> bool {
        self.use_resource(name);
        let resource = self.resource_mut(name);
        let is_seized = resource.claims.last().is_some_and(|&(priority, _)| priority == ABOVE_ALL);
        if !is_seized
            && let Some(parent) = self.threads[thread].parent
            && self.claim(name, parent, ABOVE_ALL, true) == Claimed::Yes
        {
            self.own(name, thread);
        }
        let is_ours = self.resource(name).is_some_and(|resource| resource.owner == Some(thread));
        self.leave_resource(name);
        is_ours
    }

    /// Ends what [`seize`](Self::seize) did.
    pub(super) fn give_back(&mut self, name: Name, thread: ThreadKey) {
        if self.resource(name).is_some_and(|resource| resource.owner == Some(thread))
            && let Some(parent) = self.threads[thread].parent
        {
            self.release(name, parent);
        }
    }

    /// Makes a thread the owner, unless it was started by the owner.
    pub(super) fn own(&mut self, name: Name, thread: ThreadKey) {
        let owner = self.resource(name).and_then(|resource| resource.owner);
        if owner.is_none_or(|owner| !self.is_below(thread, owner)) {
            self.resource_mut(name).owner = Some(thread);
        }
    }
}
