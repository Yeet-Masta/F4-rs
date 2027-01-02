//! Functions of `ScriptObject` with which scripts say what they listen to. The machine has them itself, as no other part
//! of the game knows who listens.

use f4_core::name::Name;

use super::Deaf;
use crate::{
    Surroundings,
    class::{BASE, Function},
    heap::{ObjectId, Variable},
    machine::Execution,
    native::Severity,
    report::Problem,
};

/// A function that the machine has itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::machine) enum OwnFunction {
    RegisterForRemoteEvent,
    UnregisterForRemoteEvent,
    UnregisterForAllRemoteEvents,
    RegisterForCustomEvent,
    UnregisterForCustomEvent,
    UnregisterForAllCustomEvents,
    SendCustomEvent,
}

impl OwnFunction {
    const ALL: [(&str, Self); 7] = [
        ("RegisterForRemoteEvent", Self::RegisterForRemoteEvent),
        ("UnregisterForRemoteEvent", Self::UnregisterForRemoteEvent),
        ("UnregisterForAllRemoteEvents", Self::UnregisterForAllRemoteEvents),
        ("RegisterForCustomEvent", Self::RegisterForCustomEvent),
        ("UnregisterForCustomEvent", Self::UnregisterForCustomEvent),
        ("UnregisterForAllCustomEvents", Self::UnregisterForAllCustomEvents),
        ("SendCustomEvent", Self::SendCustomEvent),
    ];

    /// The function with this name, if the machine has it.
    fn named(name: Name) -> Option<Self> {
        Self::ALL.into_iter().find(|(known, _)| name.eq_ignore_ascii_case(known)).map(|(_, function)| function)
    }
}

/// What a script gives a function for something that it listens to.
struct Wish {
    source: Option<ObjectId>,
    event: Name,
}

impl Wish {
    fn new(arguments: &[Variable]) -> Option<Self> {
        match arguments {
            [Variable::Object(_, source), Variable::Text(event), ..] => {
                Some(Self { source: *source, event: Name::new(event) })
            }
            _ => None,
        }
    }
}

impl<E: Surroundings> Execution<'_, E> {
    /// The function of the machine itself that a script declares, if it is one.
    pub(in crate::machine) fn own_function(&self, function: &Function) -> Option<OwnFunction> {
        let class = self.machine.classes.class(function.class).name;
        if class == Name::new(BASE) && !function.is_global { OwnFunction::named(function.name) } else { None }
    }

    /// Calls a function of the machine itself. Gives nothing if the script declares other parameters than it has.
    pub(in crate::machine) fn call_own(
        &mut self,
        function: OwnFunction,
        receiver: ObjectId,
        arguments: &[Variable],
    ) -> Option<Variable> {
        match function {
            OwnFunction::RegisterForRemoteEvent => {
                let has_begun = self.listen_remotely(receiver, &Wish::new(arguments)?);
                return Some(Variable::Bool(has_begun));
            }
            OwnFunction::UnregisterForRemoteEvent => {
                let Wish { source, event } = Wish::new(arguments)?;
                let Some(source) = source else {
                    self.complain_of("Cannot unregister for an event from a None object");
                    return Some(Variable::None);
                };
                if let Some(source) = self.machine.handle(source) {
                    self.machine.listeners.remove_from_events(source, event, receiver);
                }
            }
            OwnFunction::UnregisterForAllRemoteEvents => self.machine.listeners.remove_from_all_events(receiver),
            OwnFunction::RegisterForCustomEvent => self.listen_to_script(receiver, &Wish::new(arguments)?),
            OwnFunction::UnregisterForCustomEvent => {
                let Wish { source, event } = Wish::new(arguments)?;
                match source {
                    Some(source) => self.machine.listeners.remove_from_script(source, event, receiver),
                    None => self.complain_of("Cannot unregister for a custom event on an None object"),
                }
            }
            OwnFunction::UnregisterForAllCustomEvents => self.machine.listeners.remove_from_all_scripts(receiver),
            OwnFunction::SendCustomEvent => {
                let [Variable::Text(event), Variable::Array(_, array)] = arguments else { return None };
                let array = array.and_then(|array| self.machine.heap.arrays.get(array));
                let items = array.map(|array| array.items.clone()).unwrap_or_default();
                self.machine.send_custom(self.engine, receiver, Name::new(event), &items);
            }
        }
        Some(Variable::None)
    }

    /// Returns whether the object listens now.
    fn listen_remotely(&mut self, listener: ObjectId, wish: &Wish) -> bool {
        // That the listener is on nothing counts before anything else.
        if self.machine.handle(listener).is_none() {
            self.complain_of("Cannot register unbound script to receive remote events");
            return false;
        }
        let Some(source) = wish.source else {
            self.complain_of("Cannot register for an event from a None object");
            return false;
        };
        let handle = self.machine.handle(source);
        let result = handle.ok_or(Deaf::NoEvent);
        let result = result.and_then(|handle| self.machine.listen(self.engine, listener, handle, wish.event));
        if result.is_err() {
            let (source, event) = (self.shown(source), wish.event);
            self.complain_of(format!("{source} does not receive \"{event}\" events, registration request ignored"));
        }
        result.is_ok()
    }

    fn listen_to_script(&mut self, listener: ObjectId, wish: &Wish) {
        if self.machine.handle(listener).is_none() {
            return self.complain_of("Cannot register unbound script to receive custom events");
        }
        let Some(source) = wish.source else {
            return self.complain_of("Cannot register for a custom event on an None object");
        };
        if self.machine.listen_to_script(listener, source, wish.event).is_err() {
            let (listener, event) = (self.shown(listener), wish.event);
            self.complain_of(format!("{listener} cannot register for {event} events, because it cannot handle them"));
        }
    }

    /// What the log calls an object.
    fn shown(&self, id: ObjectId) -> String {
        let class = self.machine.heap.objects.get(id).map(|object| object.class);
        let object = class.map_or(Variable::None, |class| Variable::Object(class, Some(id)));
        self.machine.text_of(self.engine, &object)
    }

    fn complain_of(&mut self, text: impl Into<String>) {
        self.report(Severity::Error, Problem::Native(text.into()));
    }
}
