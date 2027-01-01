//! The machine: objects with their scripts, and functions that run on them.
//!
//! Nothing here waits. A function that is called runs to its end, with all that it calls, on one stack. Functions of the
//! game that take time cannot be used yet.

mod arithmetic;
mod arrays;
mod calls;
mod cast;
mod convert;
mod structs;
mod text;
mod variables;

use std::{collections::HashMap, mem, sync::Arc};

use f4_core::name::Name;

use self::{calls::Called, variables::Misfit};
use crate::{
    Handle, Natives, StackId, Value,
    class::{Body, Callee, ClassId, Classes, Code, Function, Place, Step, Type},
    heap::{Heap, Object, ObjectId, Variable},
    native::Severity,
    report::{Problem, Report, Running, Target},
    surroundings::Surroundings,
};

/// Classes that were needed so far, and objects with their variables and states.
#[derive(Debug, Default)]
pub struct Machine {
    classes: Classes,
    heap: Heap,
    /// The scripts that things have, in the order in which they got them.
    attached: HashMap<Handle, Vec<ObjectId>>,
    log: Vec<Report>,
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
    /// Gets the script of a class, and those of all that it names. Returns whether objects can have it. If not, the
    /// [log](Self::take_log) says why.
    ///
    /// Nobody has to call this: what runs links classes when it needs them.
    pub fn link(&mut self, surroundings: &mut impl Surroundings, class: Name) -> bool {
        self.find_class(surroundings, class).is_some()
    }

    /// What was wrong since the last time, in order.
    pub fn take_log(&mut self) -> Vec<Report> {
        mem::take(&mut self.log)
    }

    /// Makes an object of a class, which is on nothing yet. Returns nothing if the class cannot be used.
    ///
    /// Its variables have what the script says, and its state is the one that the script begins in.
    pub fn create(&mut self, surroundings: &mut impl Surroundings, class: Name) -> Option<ObjectId> {
        let class = self.find_class(surroundings, class)?;
        let variables = self.classes.variables(class);
        let variables = variables.iter().map(|field| Variable::start(field.kind, field.start.as_ref())).collect();
        let is_valid = self.classes.family(class).all(|(id, _)| self.classes.is_linked(id));
        let state = self.classes.start_state(class);
        Some(self.heap.objects.insert(Object { class, handle: None, state, variables, is_valid }))
    }

    /// Puts an object on a thing of the game. Other scripts there can then find it by a cast.
    pub fn bind(&mut self, object: ObjectId, handle: Handle) {
        let Some(found) = self.heap.objects.get_mut(object) else { return };
        if let Some(old) = found.handle.replace(handle) {
            self.attached.entry(old).or_default().retain(|&other| other != object);
        }
        self.attached.entry(handle).or_default().push(object);
    }

    /// The scripts on a thing of the game, in the order in which they came there.
    pub fn objects_on(&self, handle: Handle) -> &[ObjectId] {
        self.attached.get(&handle).map_or(&[], Vec::as_slice)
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

    /// Runs a function of an object, and everything that it calls. Returns its result, or nothing if it cannot run.
    pub fn call_method<E: Surroundings>(
        &mut self,
        natives: &Natives<E>,
        engine: &mut E,
        object: ObjectId,
        function: Name,
        arguments: Vec<Value>,
    ) -> Value {
        self.call(natives, engine, Called::Method { object: Some(object), name: function }, arguments)
    }

    /// Runs a function that needs no object, and everything that it calls. Returns its result, or nothing if it cannot
    /// run.
    pub fn call_global<E: Surroundings>(
        &mut self,
        natives: &Natives<E>,
        engine: &mut E,
        class: Name,
        function: Name,
        arguments: Vec<Value>,
    ) -> Value {
        self.call(natives, engine, Called::Global { class, name: function }, arguments)
    }

    /// Reads a property of an object, which can run a function of it.
    ///
    /// # Errors
    ///
    /// If there is no such property, or others cannot read it.
    pub fn property<E: Surroundings>(
        &mut self,
        natives: &Natives<E>,
        engine: &mut E,
        object: ObjectId,
        name: Name,
    ) -> Result<Value, PropertyError> {
        let (class, found) = self.find_property(object, name)?;
        if !found.can_read {
            return Err(PropertyError::WriteOnly { class, property: name });
        }
        Ok(self.call(natives, engine, Called::Get { object: Some(object), property: name }, Vec::new()))
    }

    /// Changes a property of an object, which can run a function of it.
    ///
    /// # Errors
    ///
    /// If there is no such property, others cannot change it, or the value is of another type.
    pub fn set_property<E: Surroundings>(
        &mut self,
        natives: &Natives<E>,
        engine: &mut E,
        object: ObjectId,
        name: Name,
        value: Value,
    ) -> Result<(), PropertyError> {
        let (class, found) = self.find_property(object, name)?;
        if !found.can_write {
            return Err(PropertyError::ReadOnly { class, property: name });
        }
        if found.is_const {
            return Err(PropertyError::Const { class, property: name });
        }
        let value = self.variable_from(engine, value, found.kind);
        let value = value.ok_or(PropertyError::Type { class, property: name })?;
        let called = Called::Set { object: Some(object), property: name };
        Execution::new(self, natives, engine).start(called, |_, _| vec![value]);
        Ok(())
    }

    /// What others may do with a property, and the class of the object.
    fn find_property(&self, object: ObjectId, name: Name) -> Result<(Name, FoundProperty), PropertyError> {
        let missing = |class| PropertyError::Missing { class, property: name };
        let object = self.heap.objects.get(object).ok_or_else(|| missing(Name::new("None")))?;
        let class = self.classes.class(object.class).name;
        let (owner, property) = self.classes.property(object.class, name).ok_or_else(|| missing(class))?;
        let variable = property.variable.and_then(|place| self.classes.variable_at(owner, place));
        let is_const = variable.is_some_and(|variable| variable.is_const);
        let &crate::class::Property { kind, can_read, can_write, .. } = property;
        Ok((class, FoundProperty { kind, can_read, can_write, is_const }))
    }

    fn call<E: Surroundings>(
        &mut self,
        natives: &Natives<E>,
        engine: &mut E,
        called: Called,
        arguments: Vec<Value>,
    ) -> Value {
        let result = Execution::new(self, natives, engine).start(called, |execution, function| {
            let types = function.parameters.iter().map(|&(_, kind)| kind).chain(std::iter::repeat(Type::None));
            let convert = |(value, kind)| execution.argument_from(value, kind);
            arguments.into_iter().zip(types).map(convert).collect()
        });
        self.value_of(&result)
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

/// A function that runs.
#[derive(Debug)]
struct Frame {
    function: Arc<Function>,
    /// What it runs on. Its type is the class that has the function.
    receiver: Variable,
    /// The class of the object, or that of a function without one.
    class: ClassId,
    /// Where its variables begin among those of all functions.
    first: usize,
    /// What it does now.
    step: usize,
    /// The variable of the calling function that gets the result.
    to: Option<Place>,
}

/// What comes after a step.
enum Next {
    /// The one behind it.
    Following,
    /// The one with this number.
    Step(usize),
    /// Another function runs now.
    Function,
}

/// A call from outside that runs, with all that it needs.
struct Execution<'a, E> {
    machine: &'a mut Machine,
    natives: &'a Natives<E>,
    engine: &'a mut E,
    /// The functions that run, the innermost last.
    frames: Vec<Frame>,
    /// Their variables.
    variables: Vec<Variable>,
    /// What the last function returned.
    returned: Variable,
}

impl<'a, E: Surroundings> Execution<'a, E> {
    /// There is only one at a time, so it needs no number of its own.
    const STACK: StackId = StackId(0);

    fn new(machine: &'a mut Machine, natives: &'a Natives<E>, engine: &'a mut E) -> Self {
        Self { machine, natives, engine, frames: Vec::new(), variables: Vec::new(), returned: Variable::None }
    }

    /// Runs until all functions are done, and gives the result of the first.
    fn run(&mut self) -> Variable {
        while let Some(frame) = self.frames.last() {
            let function = Arc::clone(&frame.function);
            // Only functions in scripts have frames.
            let Body::Script(code) = &function.body else { break };
            self.run_function(code);
        }
        mem::take(&mut self.returned)
    }

    /// Runs a function until it ends or calls another one.
    fn run_function(&mut self, code: &Code) {
        while let Some(frame) = self.frames.last() {
            let now = frame.step;
            let next = match code.steps.get(now) {
                Some(step) => self.step(step),
                None => self.end(Variable::None),
            };
            let next = match next {
                Next::Following => now + 1,
                Next::Step(step) => step,
                Next::Function => return,
            };
            if let Some(frame) = self.frames.last_mut() {
                frame.step = next;
            }
            if self.machine.heap.is_crowded() {
                self.machine.heap.sweep(&self.variables);
            }
        }
    }

    fn step(&mut self, step: &Step) -> Next {
        match step {
            Step::Nothing => {}
            &Step::Jump { target } => return Next::Step(target),
            &Step::JumpIf { ref condition, expected, target } => {
                if let Some(condition) = self.value(condition)
                    && self.is_true(&condition) == expected
                {
                    return Next::Step(target);
                }
            }
            Step::Call { callee, to, arguments } => return self.call(callee, *to, arguments),
            Step::Return(value) => {
                let value = self.value(value).unwrap_or_default();
                return self.end(value);
            }
            &Step::Assign { to, ref value } => {
                let value = self.value(value);
                self.assign_or(Misfit::Nothing, to, value.unwrap_or_default());
            }
            &Step::Cast { to, ref value } => match self.value(value) {
                Some(value) => self.cast_into(to, &value),
                None => self.assign(to, Variable::None),
            },
            &Step::Is { to, ref value, kind } => {
                let value = self.value(value);
                let is = value.is_some_and(|value| self.is_type(&value, kind));
                self.assign(to, Variable::Bool(is));
            }
            Step::Integers { .. }
            | Step::Remainder { .. }
            | Step::Numbers { .. }
            | Step::Not { .. }
            | Step::NegateInteger { .. }
            | Step::NegateNumber { .. }
            | Step::Compare { .. }
            | Step::JoinTexts { .. } => self.calculate(step),
            Step::ArrayCreate { .. }
            | Step::ArrayLength { .. }
            | Step::ArrayGet { .. }
            | Step::ArraySet { .. }
            | Step::ArrayFind { .. }
            | Step::ArrayAdd { .. }
            | Step::ArrayInsert { .. }
            | Step::ArrayRemoveLast { .. }
            | Step::ArrayRemove { .. }
            | Step::ArrayClear { .. } => self.use_array(step),
            &Step::StructCreate { to } => self.create_struct(to),
            &Step::StructGet { to, from, member } => self.get_member(to, from, member),
            &Step::StructSet { to, member, ref value } => self.set_member(to, member, value),
        }
        Next::Following
    }

    /// Ends the innermost function. What called it goes on behind the call.
    fn end(&mut self, result: Variable) -> Next {
        if let Some(frame) = self.frames.pop() {
            self.variables.truncate(frame.first);
            self.finish_call(frame.to, result);
            if let Some(caller) = self.frames.last_mut() {
                caller.step += 1;
            }
        }
        Next::Function
    }

    /// Gives the result of a call to whoever called.
    fn finish_call(&mut self, to: Option<Place>, result: Variable) {
        match to {
            Some(to) => self.assign(to, result),
            None => self.returned = result,
        }
    }

    /// Writes an error into the log.
    fn complain(&mut self, problem: impl Into<Problem>) {
        self.report(Severity::Error, problem.into());
    }

    fn report(&mut self, severity: Severity, problem: Problem) {
        let classes = &self.machine.classes;
        let calls = self.frames.iter().rev().map(|frame| {
            let (source, line) = match &frame.function.body {
                Body::Script(code) => (Arc::clone(&code.source), code.lines.get(frame.step).copied()),
                Body::Native | Body::Get(_) | Body::Set(_) => (Arc::from("native"), None),
            };
            let object = match frame.receiver {
                Variable::Object(_, Some(object)) => self.machine.heap.objects.get(object),
                _ => None,
            };
            Running {
                target: object.map(|object| Target(object.handle)),
                class: classes.class(frame.class).name,
                state: frame.function.state,
                function: frame.function.name,
                source,
                line,
            }
        });
        let calls = calls.collect();
        self.machine.log.push(Report::Run { severity, problem, calls });
    }

    /// Calls what a step says.
    fn call(&mut self, callee: &Callee, to: Option<Place>, arguments: &[crate::class::Operand]) -> Next {
        let Some((called, arguments)) = self.prepare(callee, arguments) else {
            self.complain(crate::report::CallProblem::Unknown);
            self.finish_call(to, Variable::None);
            return Next::Following;
        };
        self.enter(called, to, |_, _| arguments)
    }
}
