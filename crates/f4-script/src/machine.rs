//! The machine: objects with their scripts, and functions that run on them.
//!
//! A function runs on a stack, with all that it calls. There can be many, and each waits when it has to, such as for a
//! function of the game that takes time. Only one at a time can be in an object, but while a function of another object
//! runs, others get in. All of it happens in two steps of the frame: [`Machine::run_scripts`] lets each stack do a
//! little, one after the other, and [`Machine::update`] does what scripts asked of the game.

mod arithmetic;
mod arrays;
mod binding;
mod calls;
mod cast;
mod cleanup;
mod convert;
mod crowd;
mod events;
mod memory;
mod profile;
mod queue;
pub mod saved;
mod schedule;
mod stack;
mod structs;
#[cfg(test)]
mod tests;
mod text;
mod trace;
mod variables;

use std::{
    collections::{BTreeMap, HashMap, hash_map::Entry},
    mem,
};

use f4_core::name::Name;

use self::{
    binding::Nursery,
    crowd::Crowd,
    events::Listeners,
    memory::Memory,
    queue::Queue,
    saved::Frozen,
    stack::{Errand, Execution, Stack},
};
pub use self::{
    binding::{BindProblem, Given, Place, Refusal, Skip, add_scripts},
    events::{Deaf, happening},
    profile::ProfileError,
};
use crate::{
    Finished, Handle, Native, Natives, StackId, Value,
    class::{About, AboutStruct, ClassId, Classes, Property, Type},
    heap::{Heap, ObjectId, Variable},
    profile::Profiler,
    report::Report,
    surroundings::Surroundings,
    time::Limits,
};

/// Classes that were needed so far, objects with their variables and states, and the stacks of functions that run.
#[derive(Debug)]
pub struct Machine {
    classes: Classes,
    heap: Heap,
    /// The scripts that things have, in the order in which they got them.
    attached: HashMap<Handle, Vec<ObjectId>>,
    log: Vec<Report>,

    /// All stacks that are not finished.
    stacks: BTreeMap<StackId, Stack>,
    /// The number of the next one.
    next_stack: StackId,
    /// Stacks that go on with the next step of their function, in this order.
    ready: Vec<StackId>,
    /// Stacks that want to call or return, which [`update`](Self::update) does.
    queue: Queue<(StackId, Errand)>,
    /// Stacks that could not go on, and try it again in the next update.
    waiting: Queue<(StackId, Errand)>,
    /// Those that were left over when the last update ran out of time. They come after all in `waiting`.
    left_over: Queue<(StackId, Errand)>,
    /// What was stopped to save the game, until the next update.
    frozen: Frozen,
    /// What the game asked for and has not taken yet.
    finished: Vec<Finished>,
    /// The result for whoever called a function that does not return before.
    result: Option<Value>,
    /// How deep functions can call each other.
    depth: usize,
    memory: Memory,
    crowd: Crowd,
    nursery: Nursery,
    listeners: Listeners,
    /// Who measures how long scripts take, if somebody does.
    profiler: Option<Box<Profiler>>,
    loans: Vec<Loan>,
}

/// An object that is only on its thing while some stacks run. Only saves have them so far: the original does this for
/// fragments, such as those of quests.
#[derive(Debug)]
struct Loan {
    object: ObjectId,
    /// How many stacks have to end before it is taken off.
    stacks: u32,
}

impl Default for Machine {
    fn default() -> Self {
        Self::new(&Limits::default())
    }
}

/// Why a property cannot be used from outside of scripts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PropertyError {
    /// The object has no property of this name.
    #[error("{class} does not have a property named {property}.")]
    Missing {
        /// The class of the object.
        class: Name,
        /// The name.
        property: Name,
    },
    /// Only scripts can change it.
    #[error("Property {property} on object {class} is read-only, cannot set a value.")]
    ReadOnly {
        /// The class of the object.
        class: Name,
        /// The property.
        property: Name,
    },
    /// Only scripts can read it.
    #[error("Property {property} on object {class} is write-only, cannot obtain a value.")]
    WriteOnly {
        /// The class of the object.
        class: Name,
        /// The property.
        property: Name,
    },
    /// Its variable never changes.
    #[error("Property {property} on object {class} is an auto-property for a const variable, cannot set a value.")]
    Const {
        /// The class of the object.
        class: Name,
        /// The property.
        property: Name,
    },
    /// The value is of another type.
    #[error("The type of property {property} on object {class} does not match the passed-in type.")]
    Type {
        /// The class of the object.
        class: Name,
        /// The property.
        property: Name,
    },
}

impl Machine {
    /// A machine without classes, objects and stacks.
    pub fn new(limits: &Limits) -> Self {
        /// How many calls and returns are done in the order in which scripts asked for them.
        const QUEUED: usize = 1024;
        /// The same for stacks that could not go on.
        const WAITING: usize = 128;
        Self {
            classes: Classes::default(),
            heap: Heap::default(),
            attached: HashMap::new(),
            log: Vec::new(),
            stacks: BTreeMap::new(),
            next_stack: StackId(0),
            ready: Vec::new(),
            queue: Queue::new(QUEUED),
            waiting: Queue::new(WAITING),
            left_over: Queue::new(WAITING),
            frozen: Frozen::default(),
            finished: Vec::new(),
            result: None,
            depth: limits.depth.clamp(50, 500).unsigned_abs() as usize,
            memory: Memory::new(limits),
            crowd: Crowd::default(),
            nursery: Nursery::default(),
            listeners: Listeners::default(),
            profiler: None,
            loans: Vec::new(),
        }
    }

    /// Gets the script of a class, and those of all that it names. Returns whether objects can have it. If not, the
    /// [log](Self::take_log) says why.
    ///
    /// Nobody has to call this: what runs links classes when it needs them.
    pub fn link(&mut self, surroundings: &mut impl Surroundings, class: Name) -> bool {
        self.find_class(surroundings, class).is_some()
    }

    /// Says that the game has a function, before its class is linked. The log then says if the script of the class does not
    /// have it, or declares something else.
    pub fn expect_native<E>(&mut self, class: Name, function: Name, native: &Native<E>) {
        let mut problems = Vec::new();
        self.classes.expect_native(class, function, native, &mut problems);
        self.log.extend(problems.into_iter().map(Report::Link));
    }

    /// Says that the game has all these functions, as [`expect_native`](Self::expect_native) does for one.
    ///
    /// This comes before the first script: a function that a script declares but that nobody told of is only found when
    /// it is called.
    pub fn expect_natives<E>(&mut self, natives: &Natives<E>) {
        for (class, function, native) in natives.iter() {
            self.expect_native(class, function, native);
        }
    }

    /// What a class has, if it was linked and can be used.
    pub fn about(&self, class: Name) -> Option<About<'_>> {
        self.classes.about(class)
    }

    /// What a struct has, by its name as `Class#Struct`, if its class was linked and it can be used.
    pub fn about_struct(&self, name: Name) -> Option<AboutStruct<'_>> {
        self.classes.about_struct(name)
    }

    /// What was wrong since the last time, in order.
    pub fn take_log(&mut self) -> Vec<Report> {
        mem::take(&mut self.log)
    }

    /// Makes an object of a class, which is on nothing yet. Returns nothing if the class cannot be used.
    ///
    /// Its variables have what the script says, and its state is the one that the script begins in. It can be used at
    /// once: its `OnInit` does not run, as for an object from a save. [`attach`](Self::attach) makes those of forms.
    pub fn create(&mut self, surroundings: &mut impl Surroundings, class: Name) -> Option<ObjectId> {
        let class = self.find_class(surroundings, class)?;
        let object = self.make(class);
        if let Some(object) = self.heap.objects.get_mut(object) {
            object.is_ready = true;
        }
        Some(object)
    }

    /// Puts an object on a thing of the game. Other scripts there can then find it by a cast.
    pub fn bind(&mut self, object: ObjectId, handle: Handle) {
        let Some(found) = self.heap.objects.get_mut(object) else { return };
        found.is_dropped = false;
        if let Some(old) = found.handle.replace(handle) {
            self.detach(object, old);
        }
        self.attached.entry(handle).or_default().push(object);
    }

    /// Takes an object off its thing. It goes away when no script has it any more.
    pub fn unbind(&mut self, object: ObjectId) {
        let Some(found) = self.heap.objects.get_mut(object) else { return };
        if let Some(handle) = found.handle.take() {
            found.is_dropped = true;
            self.detach(object, handle);
        }
    }

    /// Takes an object off its thing, as a stack has ended that it was there for. If it is there for others too, it stays.
    fn end_loan(&mut self, object: ObjectId) {
        if let Some(place) = self.loans.iter().position(|loan| loan.object == object) {
            let loan = &mut self.loans[place];
            loan.stacks = loan.stacks.wrapping_sub(1);
            if loan.stacks != 0 {
                return;
            }
            self.loans.remove(place);
        }
        self.unbind(object);
    }

    /// Takes all objects off a thing that is gone. They forget all other objects, arrays and structs. What still runs in
    /// one goes on, and it goes on saying what it was on.
    pub fn unbind_all(&mut self, handle: Handle) {
        for object in self.attached.remove(&handle).unwrap_or_default() {
            let Some(object) = self.heap.objects.get_mut(object) else { continue };
            object.is_dropped = true;
            for variable in &mut object.variables {
                if let Variable::Object(..) | Variable::Struct(..) | Variable::Array(..) = variable {
                    *variable = Variable::empty(variable.kind());
                }
            }
        }
    }

    /// Removes an object from those on a thing. The last one takes its place, as in the original.
    fn detach(&mut self, object: ObjectId, handle: Handle) {
        let Entry::Occupied(mut objects) = self.attached.entry(handle) else { return };
        if let Some(place) = objects.get().iter().position(|&other| other == object) {
            objects.get_mut().swap_remove(place);
        }
        if objects.get().is_empty() {
            objects.remove();
        }
    }

    /// The scripts on a thing of the game, in the order in which they came there.
    pub fn objects_on(&self, handle: Handle) -> &[ObjectId] {
        self.attached.get(&handle).map_or(&[], Vec::as_slice)
    }

    /// What an object is on.
    pub fn handle(&self, object: ObjectId) -> Option<Handle> {
        self.heap.objects.get(object)?.handle
    }

    /// The name of an object's class.
    pub fn class_of(&self, object: ObjectId) -> Option<Name> {
        Some(self.classes.class(self.heap.objects.get(object)?.class).name)
    }

    /// The state that an object is in, or an empty name.
    pub fn state(&self, object: ObjectId) -> Option<Name> {
        Some(self.heap.objects.get(object)?.state)
    }

    /// What a variable of an object has, whether others may see it or not.
    pub fn variable(&self, object: ObjectId, name: Name) -> Option<Value> {
        let object = self.heap.objects.get(object)?;
        let place = self.classes.variable(object.class, name)?;
        Some(self.value_of(object.variables.get(place)?))
    }

    /// All variables of an object with their names, those of parents first.
    pub fn variables(&self, object: ObjectId) -> Vec<(Name, Value)> {
        let Some(object) = self.heap.objects.get(object) else { return Vec::new() };
        let fields = self.classes.variables(object.class);
        fields.iter().zip(&object.variables).map(|(field, variable)| (field.name, self.value_of(variable))).collect()
    }

    /// What others may do with a property, and the class of the object.
    fn find_property(&self, object: ObjectId, name: Name) -> Result<(Name, FoundProperty), PropertyError> {
        let missing = |class| PropertyError::Missing { class, property: name };
        let object = self.heap.objects.get(object).ok_or_else(|| missing(Name::new("None")))?;
        let class = self.classes.class(object.class).name;
        let (owner, property) = self.classes.property(object.class, name).ok_or_else(|| missing(class))?;
        let variable = property.variable.and_then(|place| self.classes.variable_at(owner, place));
        let is_const = variable.is_some_and(|variable| variable.is_const);
        let &Property { kind, can_read, can_write, .. } = property;
        Ok((class, FoundProperty { kind, can_read, can_write, is_const }))
    }

    /// The class with this name, which is linked if that has not been done.
    fn find_class(&mut self, surroundings: &mut impl Surroundings, name: Name) -> Option<ClassId> {
        let mut problems = Vec::new();
        let class = self.classes.link(name, &mut |class| surroundings.script(class), &mut problems);
        self.log.extend(problems.into_iter().map(Report::Link));
        class
    }
}

/// What others may do with a property.
struct FoundProperty {
    kind: Type,
    can_read: bool,
    can_write: bool,
    is_const: bool,
}
