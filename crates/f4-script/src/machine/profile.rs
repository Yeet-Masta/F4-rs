//! Where functions begin and end, for whoever [measures](crate::profile) them.

use f4_core::name::Name;

use super::{
    Machine,
    calls::Called,
    stack::{Execution, Frame},
};
use crate::{
    Handle, StackId, Surroundings,
    heap::{ObjectId, Variable},
    native::Severity,
    profile::{Order, Profiler, Step, Subject, Watched},
    report::Problem,
};
/// The original does not look for the state before the function begins.
const UNKNOWN_STATE: &str = "??";

/// Why an [`Order`] is not followed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProfileError {
    /// The machine has no [`Profiler`], as `bEnableProfiling:Papyrus` is off.
    #[error("Script profiling is disabled - profiling request ignored")]
    Disabled,
    /// There is no such class.
    #[error("Script {0} does not exist - ignoring profiling request")]
    NoClass(Name),
}

impl Machine {
    /// Lets scripts be measured from now on, or not any more.
    pub fn set_profiler(&mut self, profiler: Option<Profiler>) {
        self.profiler = profiler.map(Box::new);
    }

    /// Ends all that is measured, and gives who measured it to another machine.
    pub fn end_profiling(&mut self) -> Option<Profiler> {
        let mut profiler = *self.profiler.take()?;
        profiler.end_all();
        Some(profiler)
    }

    /// Who measures scripts, if somebody does.
    pub fn profiler(&mut self) -> Option<&mut Profiler> {
        self.profiler.as_deref_mut()
    }

    /// Begins or ends measuring.
    ///
    /// # Errors
    ///
    /// If nobody measures scripts, or if a class to be measured cannot be used.
    pub fn profile(&mut self, surroundings: &mut impl Surroundings, order: Order) -> Result<(), ProfileError> {
        if self.profiler.is_none() {
            return Err(ProfileError::Disabled);
        }
        if let Order::Begin(Watched::Class(class) | Watched::Begun { class, .. }) = order
            && self.find_class(surroundings, class).is_none()
        {
            return Err(ProfileError::NoClass(class));
        }
        if let Some(profiler) = &mut self.profiler {
            profiler.obey(order);
        }
        Ok(())
    }

    /// Writes into all files of the profiler that scripts stand still while the player travels, or that they go on.
    pub fn profile_pause(&mut self, is_paused: bool) {
        if let Some(profiler) = &mut self.profiler {
            profiler.note_pause(is_paused);
        }
    }

    /// What an object is on, if there is an object.
    fn target(&self, object: Option<ObjectId>) -> Option<Option<Handle>> {
        Some(self.heap.objects.get(object?)?.handle)
    }

    /// Notes that a call waits for the next update. `depth` is how many functions call it.
    pub(super) fn profile_queued(&mut self, stack: StackId, depth: usize, called: Called) {
        if self.profiler.is_none() {
            return;
        }
        let class = match called {
            Called::Global { class, .. } => Some(class),
            Called::Parent { class, .. } => Some(self.classes.class(class).name),
            Called::Method { object, .. } | Called::Get { object, .. } | Called::Set { object, .. } => {
                object.and_then(|object| self.class_of(object))
            }
        };
        let Some(class) = class else { return };
        let target = self.target(called.object());
        let subject = Subject { stack, depth, target, class, state: Name::new(UNKNOWN_STATE), function: called.name() };
        if let Some(profiler) = &mut self.profiler {
            profiler.note(Step::Asked, subject);
        }
    }
}

impl<E: Surroundings> Execution<'_, E> {
    /// Notes something about the innermost function, if there is one.
    pub(super) fn profile_frame(&mut self, step: Step) {
        if self.machine.profiler.is_none() {
            return;
        }
        let Some((frame, outer)) = self.stack.frames.split_last() else { return };
        let Frame { function, receiver, .. } = frame;
        let target = if let Variable::Object(_, object) = receiver { self.machine.target(*object) } else { None };
        let subject = Subject {
            stack: self.id,
            depth: outer.len(),
            target,
            class: self.machine.classes.class(function.class).name,
            state: function.state,
            function: function.name,
        };
        if let Some(profiler) = &mut self.machine.profiler {
            profiler.note(step, subject);
        }
    }

    /// Notes that the next call of the stack waits for an update.
    pub(super) fn profile_call(&mut self) {
        if self.machine.profiler.is_none() {
            return;
        }
        let Some((called, _)) = self.wanted() else { return };
        self.machine.profile_queued(self.id, self.stack.frames.len(), called);
    }

    /// Does what a function of the game said about measuring, and writes into the log why not.
    pub(super) fn follow_orders(&mut self, orders: Vec<Order>) {
        for order in orders {
            if let Err(error) = self.machine.profile(self.engine, order) {
                let severity = match error {
                    ProfileError::Disabled => Severity::Warning,
                    ProfileError::NoClass(_) => Severity::Error,
                };
                self.report(severity, Problem::Native(error.to_string()));
            }
        }
    }
}
