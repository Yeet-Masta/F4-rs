//! What waits to be put on or taken off until its model is read.

use f4_forms::{FormId, Link, combat::EquipSlot};

use super::{Body, Dressing, Gear, PutOn, TakeOff};

/// A change that waits.
#[derive(Clone, Debug, PartialEq)]
pub enum Waiting {
    /// Something is to be put on.
    On(PutOn),
    /// Something is to be taken off.
    Off(TakeOff),
}

impl Waiting {
    /// What it is about.
    pub fn object(&self) -> FormId {
        match self {
            Self::On(wanted) => wanted.object,
            Self::Off(wanted) => wanted.object,
        }
    }

    fn stack(&self) -> Option<usize> {
        match self {
            Self::On(wanted) => Some(wanted.stack),
            Self::Off(wanted) => wanted.stack,
        }
    }

    fn slot(&self) -> Option<Link<EquipSlot>> {
        match self {
            Self::On(wanted) => wanted.slot,
            Self::Off(wanted) => wanted.slot,
        }
    }

    /// Whether both are the same change, maybe of another count.
    fn is_same(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
            && self.object() == other.object()
            && self.stack() == other.stack()
            && self.slot() == other.slot()
    }
}

impl Gear {
    /// Adds a change behind the others, unless it waits already.
    pub(super) fn wait(&mut self, new: Waiting) {
        if !self.waiting.iter().any(|waiting| waiting.is_same(&new)) {
            self.waiting.push(new);
        }
    }

    /// Forgets the first change that waits for a stack of something, as the stack is gone.
    pub fn forget(&mut self, object: FormId, stack: usize) {
        let is_it = |waiting: &Waiting| waiting.object() == object && waiting.stack() == Some(stack);
        if let Some(place) = self.waiting.iter().position(is_it) {
            self.waiting.remove(place);
        }
    }
}

impl<B: Body> Dressing<'_, '_, B> {
    /// Does all changes that wait and whose models are there. The others go on waiting.
    pub fn do_waiting(&mut self, is_ready: impl Fn(&Waiting) -> bool) {
        let mut place = 0;
        while let Some(waiting) = self.gear.waiting.get(place) {
            if is_ready(waiting) {
                let change = self.gear.waiting.remove(place);
                self.do_change(change);
            } else {
                place += 1;
            }
        }
    }

    /// Puts on all that waits for that, whether its model is there or not, and forgets what was to be taken off.
    pub fn put_on_waiting(&mut self) {
        while !self.gear.waiting.is_empty() {
            let change = self.gear.waiting.remove(0);
            if matches!(change, Waiting::On(_)) {
                self.do_change(change);
            }
        }
    }

    fn do_change(&mut self, change: Waiting) {
        match change {
            Waiting::On(wanted) => {
                self.put_on(&PutOn { may_wait: false, ..wanted });
            }
            // As in the original, it is the one that is worn by now, whichever stack was meant.
            Waiting::Off(wanted) => {
                self.take_off(&TakeOff { assembly: None, stack: None, may_wait: false, ..wanted });
            }
        }
    }
}
