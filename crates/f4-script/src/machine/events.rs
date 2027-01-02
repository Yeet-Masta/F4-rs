//! Tells scripts what happened.
//!
//! The scripts on a thing have a function for each event that they want to know of, such as `OnActivate`. Others can
//! listen too: to the events of something else, and to those that a script made up. They have to ask for it, and have a
//! function with a name that the compiler puts together.

mod functions;
pub mod happening;
mod listeners;

use std::sync::Arc;

use f4_core::name::Name;

pub(super) use self::listeners::{Events, Listeners};
use super::{
    Machine,
    calls::{Arguments, Called},
    schedule::does_nothing,
    stack::Purpose,
};
use crate::{
    Event, Handle, Natives, Request, Surroundings, Value,
    class::{BASE, ClassId, Element, Type},
    heap::{Array, ObjectId, Variable},
    profile::{Order, Watched},
};

/// Why somebody cannot listen to events.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Deaf {
    /// The one who wants to know is on nothing.
    #[error("the script is on nothing")]
    Unbound,
    /// What it wants to listen to has no events of this name.
    #[error("the source has no such events")]
    NoEvent,
    /// It has no function for these events.
    #[error("the script has no function for it")]
    NoFunction,
}

impl Machine {
    /// Does what the game asks. Requests have to come in the order in which the game made them.
    pub fn take<E: Surroundings>(&mut self, natives: &Natives<E>, engine: &mut E, request: Request) {
        match request {
            Request::Event(event) => self.send(engine, event),
            Request::Run(run) => _ = self.run(engine, run),
            Request::Return { stack, value } => self.resume(natives, engine, stack, value),
        }
    }

    /// Tells scripts that something happened. Their functions begin in the next [`update`](Self::update), in the order
    /// in which the scripts got on the thing. Those who listen to it from elsewhere come after them.
    ///
    /// A script whose state has no function for the event uses the one that belongs to no state. Without any, and if the
    /// function has no steps, it does not notice.
    pub fn send(&mut self, surroundings: &mut impl Surroundings, event: Event) {
        self.send_to_some(surroundings, event, |_, _| true);
    }

    /// As [`send`](Self::send), but only for those scripts that `wants` says yes to, which is given the class of each
    /// and what it is on.
    pub fn send_to_some(
        &mut self,
        surroundings: &mut impl Surroundings,
        event: Event,
        mut wants: impl FnMut(Name, Option<Handle>) -> bool,
    ) {
        let Event { target, class, name, arguments, also } = event;
        if let Some(class) = class {
            let class = self.find_class(surroundings, class);
            if let Some(object) = class.and_then(|class| self.own_script(target, class)) {
                self.dispatch(surroundings, object, name, Arguments::Outside(arguments));
            }
            return;
        }
        self.tell(surroundings, target, name, &arguments, &mut wants);
        for other in also {
            let sender = other.names_sender.then(|| self.sender(surroundings, target)).flatten();
            let arguments: Vec<_> = sender.into_iter().chain(arguments.iter().cloned()).collect();
            self.tell(surroundings, other.target, name, &arguments, &mut wants);
        }
    }

    /// Tells the scripts on one thing, and those who listen to it.
    fn tell(
        &mut self,
        surroundings: &mut impl Surroundings,
        target: Handle,
        name: Name,
        arguments: &[Value],
        wants: &mut impl FnMut(Name, Option<Handle>) -> bool,
    ) {
        for object in self.objects_on(target).to_vec() {
            if self.is_wanted(object, wants) {
                self.dispatch(surroundings, object, name, Arguments::Outside(arguments.to_vec()));
            }
        }
        let listeners = self.listeners.to_events(target, name).to_vec();
        if listeners.is_empty() {
            return;
        }
        let Some(owner) = self.owner_of_event(surroundings, target, name) else { return };
        let class = self.classes.class(owner).name;
        let function = Name::new(&format!("::remote_{class}_{name}"));
        let source = Value::Object { handle: target, class };
        for object in listeners {
            if self.is_wanted(object, wants) {
                let arguments = std::iter::once(&source).chain(arguments).cloned().collect();
                self.dispatch(surroundings, object, function, Arguments::Outside(arguments));
            }
        }
    }

    fn is_wanted(&self, id: ObjectId, wants: &mut impl FnMut(Name, Option<Handle>) -> bool) -> bool {
        let object = self.heap.objects.get(id);
        object.is_some_and(|object| wants(self.classes.class(object.class).name, object.handle))
    }

    /// The thing that an event is about, for those who can get it from several.
    fn sender(&self, surroundings: &impl Surroundings, handle: Handle) -> Option<Value> {
        /// What the functions of collections take.
        const REFERENCE: &str = "ObjectReference";

        let class = Name::new(REFERENCE);
        (surroundings.is_kind(handle, class) == Some(true)).then_some(Value::Object { handle, class })
    }

    /// Lets an object run its function for an event, if it has one that does something. What the event says is found now:
    /// an object in it stays the same one, whatever happens before the function begins.
    fn dispatch(&mut self, surroundings: &mut impl Surroundings, id: ObjectId, name: Name, arguments: Arguments) {
        let Some(object) = self.heap.objects.get(id) else { return };
        let Some((_, function)) = self.classes.method(object.class, object.state, name) else { return };
        if does_nothing(function) {
            return;
        }
        let function = Arc::clone(function);
        let variables = match arguments {
            Arguments::Inside(variables) => variables,
            Arguments::Outside(values) => self.arguments_for(surroundings, &function, values),
        };
        self.start(Called::Method { object: Some(id), name }, Arguments::Inside(variables), Purpose::Ordinary);
    }

    /// The class that a kind of thing has an event from: the first one of the family that knows it. The functions of
    /// those who listen have its name.
    fn owner_of_event(&mut self, surroundings: &mut impl Surroundings, source: Handle, event: Name) -> Option<ClassId> {
        let class = surroundings.kind(source)?;
        let class = self.find_class(surroundings, class)?;
        let has_event = |&(id, _): &(ClassId, _)| self.classes.own_method(id, event).is_some();
        self.classes.family(class).filter(has_event).last().map(|(id, _)| id)
    }

    /// Lets an object listen to the events of something else. It has to be told of all that other objects are, as long as
    /// it does not [end that](Self::stop_listening).
    ///
    /// Nobody checks whether it has a function for that.
    ///
    /// # Errors
    ///
    /// If the object is on nothing, or if there are no such events. Those that all scripts have do not count.
    pub fn listen(
        &mut self,
        surroundings: &mut impl Surroundings,
        listener: ObjectId,
        source: Handle,
        event: Name,
    ) -> Result<(), Deaf> {
        self.handle(listener).ok_or(Deaf::Unbound)?;
        let class = surroundings.kind(source).and_then(|class| self.find_class(surroundings, class));
        let owner = class.and_then(|class| {
            let mut family = self.classes.family(class);
            family.find(|&(id, _)| self.classes.own_method(id, event).is_some())
        });
        if owner.is_none_or(|(_, owner)| owner.name == Name::new(BASE)) {
            return Err(Deaf::NoEvent);
        }
        self.listeners.add_to_events(source, event, listener);
        Ok(())
    }

    /// Lets an object listen to events that another script makes up. The compiler puts the class of that before the name
    /// of the event.
    ///
    /// # Errors
    ///
    /// If the object is on nothing, or has no function for it.
    pub fn listen_to_script(&mut self, listener: ObjectId, source: ObjectId, event: Name) -> Result<(), Deaf> {
        self.handle(listener).ok_or(Deaf::Unbound)?;
        let class = self.heap.objects.get(listener).map(|object| object.class).ok_or(Deaf::Unbound)?;
        let function = remote_name(event);
        if !self.classes.family(class).any(|(id, _)| self.classes.own_method(id, function).is_some()) {
            return Err(Deaf::NoFunction);
        }
        if !event.is_empty() {
            self.listeners.add_to_script(source, event, listener);
        }
        Ok(())
    }

    /// Ends everything that an object listens to.
    pub fn stop_listening(&mut self, listener: ObjectId) {
        self.listeners.remove_from_all_events(listener);
        self.listeners.remove_from_all_scripts(listener);
    }

    /// Takes everything off a thing that is gone for good: its scripts, and what they listen to.
    pub fn forget(&mut self, handle: Handle) {
        for object in self.objects_on(handle).to_vec() {
            self.stop_listening(object);
        }
        self.unbind_all(handle);
        if let Some(profiler) = &mut self.profiler {
            profiler.obey(Order::End(Watched::Thing(handle)));
        }
    }

    /// Tells those who listen that a script made an event up.
    pub(super) fn send_custom(
        &mut self,
        surroundings: &mut impl Surroundings,
        source: ObjectId,
        event: Name,
        arguments: &[Variable],
    ) {
        let function = remote_name(event);
        // Found once for all of them, by the first one whose function can take the source.
        let mut sender = None;
        for listener in self.listeners.to_script(source, event).to_vec() {
            sender = sender.or_else(|| self.custom_sender(surroundings, listener, function, source));
            let Some(sender) = &sender else { continue };
            // Without arguments, listeners get no array at all, and not an empty one.
            let items = (!arguments.is_empty())
                .then(|| self.heap.arrays.insert(Array { element: Element::Any, items: arguments.to_vec() }));
            let arguments = vec![Variable::clone(sender), Variable::Array(Element::Any, items)];
            self.dispatch(surroundings, listener, function, Arguments::Inside(arguments));
        }
    }

    /// The source of an event, as the class that the function of a listener takes.
    fn custom_sender(
        &mut self,
        surroundings: &mut impl Surroundings,
        listener: ObjectId,
        function: Name,
        source: ObjectId,
    ) -> Option<Variable> {
        let class = self.heap.objects.get(listener)?.class;
        let of_family = self.classes.family(class).filter_map(|(id, _)| {
            match self.classes.own_method(id, function)?.parameters.first() {
                Some(&(_, Type::Object(class))) => Some(class),
                _ => None,
            }
        });
        let classes: Vec<_> = of_family.collect();
        classes.into_iter().find_map(|class| {
            let object = self.cast_object(surroundings, source, class)?;
            Some(Variable::Object(class, Some(object)))
        })
    }
}

/// The function that a listener has for an event that a script makes up.
fn remote_name(event: Name) -> Name {
    Name::new(&format!("::remote_{event}"))
}
