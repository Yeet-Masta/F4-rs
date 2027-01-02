//! Saves the machine, and loads it again.
//!
//! What a save has is in [`f4_save::scripts`]. [`Machine::save`] turns the machine into that, and [`Machine::load`] puts
//! it back. Between two calls of the machine nothing runs, so it can be saved at any time.
//!
//! The original has to stop its stacks before it saves, as they run on other threads, and that changes their order.
//! Scripts can see it: what would have gone on first goes on last. The same happens here, see [`Frozen`].

mod function;
mod problem;
mod read;
#[cfg(test)]
mod tests;
mod write;

use std::mem;

use f4_core::name::Name;
use f4_save::scripts::{Callback, Freezing, Thing};

pub use self::{problem::LoadProblem, read::Loaded};
use super::{
    Given, Machine,
    stack::{Execution, State},
};
use crate::{
    Handle, Natives, StackId, Surroundings, Ticket,
    heap::Variable,
    time::{Span, Time},
};

/// What the machine does not know itself, but a save has to say.
///
/// Whoever knows what forms say about scripts and asks for results has to implement this.
pub trait Keeper {
    /// Who wants the result with this number. If this gives nothing, nobody gets it after loading.
    fn callback(&self, ticket: Ticket) -> Option<Callback>;

    /// The number for a result that somebody wants, by what a save says about it. Nothing if nobody is there for it.
    fn ticket(&mut self, callback: &Callback) -> Option<Ticket>;

    /// What a script of a save is on today. Forms that the game has made can have another number than in the save.
    fn handle(&self, thing: Thing) -> Option<Handle> {
        Handle::from_bits(thing.0)
    }

    /// What its forms say about the scripts of a thing. Scripts that still have to begin anew when the game is loaded begin
    /// with that, and those that are new on their things take from it what never changes.
    fn given(&self, handle: Handle) -> Given<'_>;

    /// Where the scripts of a thing were before, if the game has moved them to it since the save.
    fn moved_from(&self, _handle: Handle) -> Option<Handle> {
        None
    }

    /// The class of the game itself that fits a thing best, such as `Actor`. It takes the place of a script that does
    /// not exist any more.
    fn class_of(&self, _handle: Handle) -> Option<Name> {
        None
    }
}

/// What was stopped to save the game. The next update lets it go on, after it has called what scripts asked for.
#[derive(Debug, Default)]
pub(super) struct Frozen {
    /// Whether nothing was updated since the game was saved or loaded.
    stands_still: bool,
    /// Stacks that were in the middle of a function, in the order in which they go on. That is the reverse of the order in
    /// which they would have had their turns.
    stacks: Vec<StackId>,
    /// Waits that ended meanwhile, with what the functions of the game give. The last one counts first.
    pub returns: Vec<(StackId, Variable)>,
}

impl Frozen {
    /// Whether nothing was updated since the game was saved or loaded.
    pub fn stands_still(&self) -> bool {
        self.stands_still
    }

    /// The numbers of all stacks in here.
    fn stack_ids(&mut self) -> impl Iterator<Item = &mut StackId> {
        self.stacks.iter_mut().chain(self.returns.iter_mut().map(|(stack, _)| stack))
    }
}

impl Machine {
    /// Stops all stacks that would go on with a function.
    fn freeze<E: Surroundings>(&mut self, natives: &Natives<E>, engine: &mut E) {
        if !mem::replace(&mut self.frozen.stands_still, true) {
            self.stacks.values_mut().for_each(|stack| stack.freezing = Freezing::Begun);
        }
        for id in mem::take(&mut self.ready) {
            self.with_stack(natives, engine, id, |execution| execution.take_turn());
        }
    }

    /// Ends the time in which everything stands still.
    ///
    /// Only stacks that wait forget that they were to stop. One that has something in the queue of errands does not, so it
    /// stops before its next step, as if the game was saved then. The original does the same.
    pub(super) fn begin_to_thaw(&mut self) {
        if mem::take(&mut self.frozen.stands_still) {
            let waiting = self.stacks.values_mut().filter(|stack| stack.state != State::Running);
            waiting.for_each(|stack| stack.freezing = Freezing::No);
        }
    }

    /// Lets the stacks go on that were stopped to save the game, as long as a part of the time lasts. Then waits end that
    /// were over while everything stood still.
    pub(super) fn thaw<E: Surroundings>(
        &mut self,
        natives: &Natives<E>,
        engine: &mut E,
        time: &mut Time<'_>,
        span: Span,
    ) {
        let mut frozen = mem::take(&mut self.frozen.stacks).into_iter();
        let mut staying = Vec::new();
        while time.is_left(span)
            && let Some(id) = frozen.next()
        {
            let mut is_shut = false;
            self.with_stack(natives, engine, id, |execution| is_shut = !execution.go_on_after_freezing());
            if is_shut {
                staying.push(id);
            }
        }
        staying.extend(frozen);
        self.frozen.stacks = staying;
        while !self.frozen.returns.is_empty() && (self.crowd.is_hurrying() || time.is_left(span)) {
            if let Some((stack, result)) = self.frozen.returns.pop() {
                self.end_wait(natives, engine, stack, result);
            }
        }
    }
}

impl<E: Surroundings> Execution<'_, E> {
    /// Stops in the middle of a function.
    pub(super) fn stop(&mut self) {
        self.stack.freezing = Freezing::Done;
        self.machine.frozen.stacks.insert(0, self.id);
    }

    /// Gives the stack its turns again. Returns whether it is in its object. If not, another one is, and this one has to
    /// wait.
    fn go_on_after_freezing(&mut self) -> bool {
        let is_in = self.stack.object().is_none_or(|object| self.enter(object));
        if is_in && !self.stack.frames.is_empty() {
            self.stack.freezing = Freezing::No;
            self.machine.ready.push(self.id);
        }
        is_in
    }
}
