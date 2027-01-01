//! Finds functions and calls them: those of scripts, those of the game, and those of properties.

use std::sync::Arc;

use f4_core::name::Name;

use super::{Execution, Frame, Next};
use crate::{
    Call, Surroundings, Value, ValueType,
    class::{Body, Callee, ClassId, Function, Operand, Place, Property, Type},
    heap::{ObjectId, Variable},
    native::{CallError, Outcome, Severity},
    report::{CallProblem, Problem},
};

/// How deep functions can call each other, from the setting `iMaxStackDepth:Papyrus`.
const DEEPEST: usize = 100;

/// What is to be called.
#[derive(Clone, Copy, Debug)]
pub(super) enum Called {
    /// A function of an object.
    Method { object: Option<ObjectId>, name: Name },
    /// A function of an object, as `class` has it, which the class of the object extends.
    Parent { object: Option<ObjectId>, class: ClassId, name: Name },
    /// A function that needs no object.
    Global { class: Name, name: Name },
    /// What gives a property of an object.
    Get { object: Option<ObjectId>, property: Name },
    /// What changes a property of an object.
    Set { object: Option<ObjectId>, property: Name },
}

/// A function that was found.
struct Found {
    function: Arc<Function>,
    receiver: Variable,
    /// The class in which the search began.
    class: ClassId,
}

/// Why a call cannot go on.
enum Failure {
    Problem(CallProblem),
    /// The log already has it.
    Reported,
}

impl From<CallProblem> for Failure {
    fn from(problem: CallProblem) -> Self {
        Self::Problem(problem)
    }
}

impl<E: Surroundings> Execution<'_, E> {
    /// Calls something from outside and runs it to its end. `arguments` knows the function that was found.
    pub(super) fn start(
        &mut self,
        called: Called,
        arguments: impl FnOnce(&mut Self, &Function) -> Vec<Variable>,
    ) -> Variable {
        self.enter(called, None, arguments);
        self.run()
    }

    /// Finds out what a step calls, and with what. Returns nothing if that is not clear.
    pub(super) fn prepare(&mut self, callee: &Callee, arguments: &[Operand]) -> Option<(Called, Vec<Variable>)> {
        let called = match *callee {
            Callee::Method { name, ref receiver } => Called::Method { object: self.receiver(receiver), name },
            Callee::Get { property, ref receiver } => Called::Get { object: self.receiver(receiver), property },
            Callee::Set { property, ref receiver } => Called::Set { object: self.receiver(receiver), property },
            Callee::Parent { name } => {
                let frame = self.frames.last()?;
                let class = self.machine.classes.class(frame.function.class).parent?;
                let object = if let Variable::Object(_, object) = frame.receiver { object } else { None };
                Called::Parent { object, class, name }
            }
            Callee::Global { class, name } => {
                self.machine.find_class(self.engine, class)?;
                Called::Global { class, name }
            }
        };
        let arguments = arguments.iter().map(|argument| self.value(argument)).collect::<Option<_>>()?;
        Some((called, arguments))
    }

    /// The object that a function is called on, if it is one.
    fn receiver(&mut self, operand: &Operand) -> Option<ObjectId> {
        match self.value(operand) {
            Some(Variable::Object(_, object)) => object,
            _ => None,
        }
    }

    /// Calls a function. One in a script gets a frame, and all others are done at once. Whatever goes wrong, the caller
    /// goes on with nothing in the place of the result.
    pub(super) fn enter(
        &mut self,
        called: Called,
        to: Option<Place>,
        arguments: impl FnOnce(&mut Self, &Function) -> Vec<Variable>,
    ) -> Next {
        let found = self.find(called).map_err(Failure::from).and_then(|found| {
            let mut arguments = arguments(self, &found.function);
            self.check(&found.function, &mut arguments)?;
            Ok((found, arguments))
        });
        let result = match found {
            Ok((found, arguments)) => match found.function.body {
                Body::Script(_) => {
                    self.push(found, arguments, to);
                    return Next::Function;
                }
                Body::Get(place) => Ok(self.property_variable(&found.receiver, place).cloned().unwrap_or_default()),
                Body::Set(place) => {
                    if let (Some(variable), Some(value)) =
                        (self.property_variable(&found.receiver, place), arguments.into_iter().next())
                    {
                        *variable = value;
                    }
                    Ok(Variable::None)
                }
                Body::Native => self.call_native(found, arguments),
            },
            Err(failure) => Err(failure),
        };
        let result = result.unwrap_or_else(|failure| {
            if let Failure::Problem(problem) = failure {
                self.complain(problem);
            }
            Variable::None
        });
        self.finish_call(to, result);
        Next::Following
    }

    fn property_variable(&mut self, receiver: &Variable, place: usize) -> Option<&mut Variable> {
        let &Variable::Object(_, Some(object)) = receiver else { return None };
        self.machine.heap.objects.get_mut(object)?.variables.get_mut(place)
    }

    fn push(&mut self, found: Found, arguments: Vec<Variable>, to: Option<Place>) {
        let Found { function, receiver, class } = found;
        let first = self.variables.len();
        self.variables.extend(arguments);
        if let Body::Script(code) = &function.body {
            self.variables.extend(code.locals.iter().map(|&(_, kind)| Variable::empty(kind)));
        }
        self.frames.push(Frame { function, receiver, class, first, step: 0, to });
    }

    /// Finds the function that is meant. It depends on the class of the object, and on its state.
    fn find(&mut self, called: Called) -> Result<Found, CallProblem> {
        if self.frames.len() >= DEEPEST {
            return Err(CallProblem::TooDeep);
        }
        let (object, name) = match called {
            Called::Global { class: class_name, name } => {
                let class = self.machine.find_class(self.engine, class_name).ok_or(CallProblem::Unknown)?;
                let function = self.machine.classes.global(class, name);
                let function = function.ok_or(CallProblem::NoGlobal { function: name, class: class_name })?;
                return Ok(Found { function: Arc::clone(function), receiver: Variable::None, class });
            }
            Called::Method { object, name } | Called::Parent { object, name, .. } => (object, name),
            Called::Get { object, property } | Called::Set { object, property } => (object, property),
        };
        let found = object.and_then(|id| Some((id, self.machine.heap.objects.get(id)?)));
        let (id, object) = found.ok_or(CallProblem::NoObject(name))?;
        let classes = &self.machine.classes;
        let class = if let Called::Parent { class, .. } = called { class } else { object.class };
        let class_name = classes.class(class).name;
        if !object.is_valid {
            return Err(CallProblem::BrokenObject { class: class_name, function: name });
        }

        let property = |access, function_of: fn(&Property) -> Option<&Arc<Function>>| {
            let found = classes.property(class, name);
            let (owner, property) = found.ok_or(CallProblem::NoProperty { property: name, class: class_name })?;
            let missing = CallProblem::NoAccess { access, property: name, class: class_name };
            Ok((owner, function_of(property).ok_or(missing)?))
        };
        let (owner, function) = match called {
            Called::Get { .. } => property("getter", |property| property.get.as_ref())?,
            Called::Set { .. } => property("setter", |property| property.set.as_ref())?,
            Called::Method { .. } | Called::Parent { .. } | Called::Global { .. } => {
                let found = classes.method(class, object.state, name);
                found.ok_or(CallProblem::NoMethod { function: name, class: class_name })?
            }
        };
        Ok(Found { function: Arc::clone(function), receiver: Variable::Object(owner, Some(id)), class })
    }

    /// Checks whether arguments fit a function. Nothing fits everything, and becomes nothing of the right type if there is
    /// such a thing.
    fn check(&mut self, function: &Function, arguments: &mut [Variable]) -> Result<(), CallProblem> {
        let (wanted, given) = (function.parameters.len(), arguments.len());
        if wanted != given {
            let text = format!("Incorrect number of arguments passed. Expected {wanted}, got {given}. ");
            return Err(CallProblem::Arguments(text));
        }
        let (mut text, mut fits) = (String::new(), true);
        for (index, (argument, &(_, kind))) in arguments.iter_mut().zip(&function.parameters).enumerate() {
            if argument.kind() == kind {
            } else if *argument != Variable::None {
                text += &format!("Type mismatch for argument {}. ", index + 1);
                fits = false;
            } else if kind.can_be_none() {
                *argument = Variable::empty(kind);
            } else {
                text += &format!("Passing NONE to non-object argument {}. ", index + 1);
            }
        }
        if !fits {
            return Err(CallProblem::Arguments(text));
        }
        if !text.is_empty() {
            self.report(Severity::Warning, CallProblem::Arguments(text).into());
        }
        Ok(())
    }

    /// Calls a function of the game, which gets copies of everything.
    fn call_native(&mut self, found: Found, arguments: Vec<Variable>) -> Result<Variable, Failure> {
        let Found { function, receiver, class } = found;
        let name = function.name;
        let machine = &*self.machine;
        let native = self.natives.get(machine.classes.class(function.class).name, name);
        let fits = |kinds: &[ValueType]| {
            let types = function.parameters.iter().map(|&(_, kind)| machine.value_type(kind));
            kinds.iter().cloned().eq(types)
        };
        let native = native.filter(|native| {
            fits(native.parameters())
                && *native.result() == machine.value_type(function.returns)
                && native.is_method() != function.is_global
        });
        let Some(native) = native else {
            self.complain(Problem::Unbound(name));
            return Err(Failure::Reported);
        };

        let object = if let Variable::Object(_, Some(object)) = receiver { object.into() } else { None };
        let target = object.and_then(|object| machine.heap.objects.get(object)?.handle);
        let values: Vec<Value> = arguments.iter().map(|argument| machine.value_of(argument)).collect();
        // The log names the function of the game too.
        self.push(Found { function: Arc::clone(&function), receiver, class }, arguments, None);
        let mut complaints = Vec::new();
        let outcome = native.call(&mut Call::new(Self::STACK, &mut complaints), self.engine, target, values);
        for complaint in complaints {
            self.report(complaint.severity, Problem::Native(complaint.text));
        }
        let text = match &outcome {
            Ok(Outcome::Done(_)) => None,
            Ok(Outcome::Waiting) => Some(format!("Latent function {name} cannot be waited for yet")),
            Err(CallError::NotStarted) => {
                Some(format!("Latent function {name} did not successfully start - aborting call"))
            }
            Err(CallError::NoObject) => Some(format!(
                "Unable to call {name} - no native object bound to the script object, or object is of incorrect type"
            )),
            Err(error @ (CallError::Argument(_) | CallError::Count { .. })) => {
                Some(format!("Unable to call {name} - {error}"))
            }
        };
        if let Some(text) = text {
            self.complain(Problem::Native(text));
        }
        if let Some(frame) = self.frames.pop() {
            self.variables.truncate(frame.first);
        }
        match outcome {
            Ok(Outcome::Done(value)) => {
                Ok(self.machine.variable_from(self.engine, value, function.returns).unwrap_or_default())
            }
            Ok(Outcome::Waiting) | Err(_) => Err(Failure::Reported),
        }
    }

    /// Turns a value from outside into an argument of a type. What does not fit keeps its own type, so that the check of
    /// the arguments finds it.
    pub(super) fn argument_from(&mut self, value: Value, kind: Type) -> Variable {
        let plain = match &value {
            Value::Text(text) => Variable::Text(Arc::clone(text)),
            &Value::Integer(number) => Variable::Integer(number),
            &Value::Number(number) => Variable::Number(number),
            &Value::Bool(yes) => Variable::Bool(yes),
            // The check of the arguments decides what it means.
            Value::None => return Variable::None,
            // Nothing takes `Any` of these but what would have taken the value.
            Value::Object { .. } | Value::Struct { .. } | Value::List(_) => Variable::Any(None),
        };
        self.machine.variable_from(self.engine, value, kind).unwrap_or(plain)
    }
}
