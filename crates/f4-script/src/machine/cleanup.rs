//! Frees what nobody needs any more.

use super::{Machine, stack::Stack};
use crate::{Surroundings, heap::Reached};

impl Machine {
    /// Frees arrays, structs and objects that nothing leads to any more. `running` is the stack that runs, as it is not
    /// among the others.
    pub(super) fn sweep(&mut self, running: Option<&Stack>) -> Reached {
        let stacks = || self.stacks.values().chain(running);
        let returns = self.frozen.returns.iter().map(|(_, result)| result);
        let variables = stacks().flat_map(Stack::in_use).chain(returns);
        let loans = self.loans.iter().map(|loan| loan.object);
        let objects = stacks().flat_map(|stack| [stack.requested(), stack.unbinds]).flatten();
        let objects = objects.chain(self.nursery.objects()).chain(self.listeners.objects()).chain(loans);
        self.heap.sweep(variables, objects)
    }

    /// Frees what nobody needs, and takes objects off things that come and go if no variable has them.
    ///
    /// Only objects of a class of the game itself can be taken off. A thing gets another one when a script asks for it.
    /// Those of other scripts stay until the thing is gone, as they may have something to remember.
    pub(super) fn free_unneeded(&mut self, surroundings: &impl Surroundings) {
        if self.heap.is_due() {
            self.free_all_unneeded(surroundings);
        }
    }

    /// As [`free_unneeded`](Self::free_unneeded), but now.
    pub(super) fn free_all_unneeded(&mut self, surroundings: &impl Surroundings) {
        let reached = self.sweep(None);
        let Self { attached, heap, classes, .. } = self;
        attached.retain(|handle, objects| {
            if !handle.is_temporary() {
                return true;
            }
            let mut place = 0;
            while let Some(&id) = objects.get(place) {
                let class = heap.objects.get(id).map(|object| classes.class(object.class).name);
                let is_needed = reached.objects.contains_key(id)
                    || class.is_some_and(|class| surroundings.is_kind(*handle, class).is_none());
                if is_needed {
                    place += 1;
                } else {
                    // The last one takes its place, as in the original.
                    objects.swap_remove(place);
                    heap.objects.remove(id);
                }
            }
            !objects.is_empty()
        });
    }
}
