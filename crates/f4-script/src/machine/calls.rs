//! Finds functions and calls them: those of scripts, those of the game, and those of properties. Then it goes back to
//! whoever called.
//!
//! Only one stack at a time is in an object. It leaves it when it calls a function of another object or one without an
//! object, and then others can get in. To go back, it may have to wait.

use std::sync::Arc;

use f4_core::name::Name;

use super::{
    Execution, Machine,
    stack::{Asker, Errand, Frame, Purpose, State},
};
use crate::{
    Call, Finished, Scripted, Surroundings, Value, ValueType,
    class::{Body, Callee, ClassId, Function, Operand, Property, Step, Type},
    heap::{ObjectId, Variable},
    native::{CallError, Native, Outcome, Severity},
    profile::Step as ProfileStep,
    report::{CallProblem, Problem},
};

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

impl Called {
    /// The object that it is called on, if there is one.
    pub fn object(self) -> Option<ObjectId> {
        match self {
            Self::Method { object, .. }
            | Self::Parent { object, .. }
            | Self::Get { object, .. }
            | Self::Set { object, .. } => object,
            Self::Global { .. } => None,
        }
    }

    /// The name of the function or property.
    pub fn name(self) -> Name {
        match self {
            Self::Method { name, .. } | Self::Parent { name, .. } | Self::Global { name, .. } => name,
            Self::Get { property, .. } | Self::Set { property, .. } => property,
        }
    }
}

/// When something is tried.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Moment {
    /// While scripts run. Most functions of the game cannot be called now.
    Turn,
    /// While the machine does what scripts asked for.
    Update,
}

/// What became of a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Attempt {
    /// A function of a script runs now.
    Entered,
    /// The function is done, or could not be called. Whoever called it goes on at once.
    Returned,
    /// The stack goes on later.
    Waiting,
}

/// What the arguments of a call are before the function is known.
#[derive(Clone, Debug)]
pub(super) enum Arguments {
    /// Of a script.
    Inside(Vec<Variable>),
    /// Of the game.
    Outside(Vec<Value>),
}

/// A function that was found.
pub(super) struct Found {
    pub function: Arc<Function>,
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

impl Machine {
    /// What the game gives a function, as its parameters take it.
    pub(super) fn arguments_for(
        &mut self,
        engine: &mut impl Surroundings,
        function: &Function,
        values: Vec<Value>,
    ) -> Vec<Variable> {
        let types = function.parameters.iter().map(|&(_, kind)| kind).chain(std::iter::repeat(Type::None));
        values.into_iter().zip(types).map(|(value, kind)| self.argument_from(engine, value, kind)).collect()
    }

    /// Turns a value from outside into an argument of a type. What does not fit keeps its own type, so that the check of
    /// the arguments finds it.
    fn argument_from(&mut self, engine: &mut impl Surroundings, value: Value, kind: Type) -> Variable {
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
        self.variable_from(engine, value, kind).unwrap_or(plain)
    }
}

impl<E: Surroundings> Execution<'_, E> {
    /// Calls what the game asked for, or what the step of the innermost function says. Whatever goes wrong, the caller
    /// goes on with nothing in the place of the result.
    ///
    /// If the stack has to wait, all of this happens once more, and arguments can have changed until then.
    pub fn attempt_call(&mut self, moment: Moment) -> Attempt {
        let mut entered = None;
        self.try_call(moment, &mut entered).unwrap_or_else(|failure| {
            if let Failure::Problem(problem) = failure {
                self.complain(problem);
            }
            self.leave(entered);
            self.stack.returned = Variable::None;
            self.attempt_give_up(moment)
        })
    }

    /// `entered` is the object that the stack got into for this.
    fn try_call(&mut self, moment: Moment, entered: &mut Option<ObjectId>) -> Result<Attempt, Failure> {
        let (called, arguments) = self.wanted().ok_or(CallProblem::Unknown)?;
        if self.stack.frames.len() >= self.machine.depth {
            return Err(CallProblem::TooDeep.into());
        }
        let receiver = self.check_receiver(called)?;
        let previous = self.stack.object();
        if !self.is_open(receiver) {
            self.leave(previous);
            self.put_off(Errand::Call, moment);
            return Ok(Attempt::Waiting);
        }
        if receiver != previous {
            self.leave(previous);
            if let Some(receiver) = receiver {
                if !self.enter(receiver) {
                    self.put_off(Errand::Call, moment);
                    return Ok(Attempt::Waiting);
                }
                *entered = Some(receiver);
            }
        }

        let found = self.find(called)?;
        if moment == Moment::Turn && !self.is_immediate(&found.function) {
            self.queue(Errand::Call);
            self.leave(*entered);
            return Ok(Attempt::Waiting);
        }
        let mut arguments = match arguments {
            Arguments::Inside(variables) => variables,
            Arguments::Outside(values) => self.machine.arguments_for(self.engine, &found.function, values),
        };
        self.check(&found.function, &mut arguments)?;
        if !self.push(found, arguments) {
            self.suspend(State::Memory, Errand::Call);
            self.leave(*entered);
            return Ok(Attempt::Waiting);
        }
        self.stack.request = None;
        self.begin(moment)
    }

    /// Lets the function begin that was put on the stack last. All but those in scripts are done at once.
    fn begin(&mut self, moment: Moment) -> Result<Attempt, Failure> {
        let Some(frame) = self.stack.frames.last() else { return Err(CallProblem::Unknown.into()) };
        let (function, object, first) = (Arc::clone(&frame.function), frame.object(), frame.first);
        match function.body {
            Body::Script(_) => {
                if moment == Moment::Update {
                    self.machine.ready.push(self.id);
                }
                return Ok(Attempt::Entered);
            }
            Body::Get(place) => {
                let value = object.and_then(|object| self.property_variable(object, place).cloned());
                self.stack.returned = value.unwrap_or_default();
            }
            Body::Set(place) => {
                let value = self.stack.variables.get(first).cloned();
                if let Some(variable) = object.and_then(|object| self.property_variable(object, place))
                    && let Some(value) = value
                {
                    *variable = value;
                }
                self.stack.returned = Variable::None;
            }
            Body::Native => match self.call_native(&function) {
                Ok(Some(result)) => self.stack.returned = result,
                Ok(None) => return Ok(Attempt::Waiting),
                Err(failure) => {
                    self.pop();
                    return Err(failure);
                }
            },
        }
        Ok(if self.attempt_return(moment) { Attempt::Returned } else { Attempt::Waiting })
    }

    /// Ends the innermost function and goes back to the one that called it. Returns whether that goes on at once. If not,
    /// it gets its turn later, or the stack is finished.
    pub fn attempt_return(&mut self, moment: Moment) -> bool {
        let [from, to] = self.stack.last_objects();
        if !self.go_back(from, to, Errand::Return, moment) {
            return false;
        }
        self.pop();
        let goes_on = self.go_on(moment);
        if self.stack.state == State::Finished
            && let Some(object) = from
        {
            self.machine.end_step(object, self.stack.purpose);
        }
        goes_on
    }

    /// Goes back to the innermost function, as what it called never began.
    pub fn attempt_give_up(&mut self, moment: Moment) -> Attempt {
        let to = self.stack.object();
        let goes_on = self.go_back(None, to, Errand::GiveUp, moment) && self.go_on(moment);
        if goes_on { Attempt::Returned } else { Attempt::Waiting }
    }

    /// Leaves one object and gets into another. Returns whether that worked. If not, it is tried again.
    fn go_back(&mut self, from: Option<ObjectId>, to: Option<ObjectId>, errand: Errand, moment: Moment) -> bool {
        if !self.is_open(to) {
            self.put_off(errand, moment);
            return false;
        }
        if from == to {
            return true;
        }
        self.leave(from);
        let is_in = to.is_none_or(|to| self.enter(to));
        if !is_in {
            self.put_off(errand, moment);
        }
        is_in
    }

    /// Lets the innermost function go on behind its call, or finishes the stack if there is none left. Returns whether it
    /// goes on at once.
    fn go_on(&mut self, moment: Moment) -> bool {
        if self.stack.frames.is_empty() {
            self.finish();
            return false;
        }
        if moment == Moment::Update {
            self.stack.has_result = true;
            self.machine.ready.push(self.id);
        }
        moment == Moment::Turn
    }

    fn finish(&mut self) {
        self.stack.state = State::Finished;
        let value = self.machine.value_of(&self.stack.returned);
        match self.stack.asker {
            Some(Asker::Game(ticket)) => self.machine.finished.push(Finished { ticket, value }),
            Some(Asker::Caller) => self.machine.result = Some(value),
            None => {}
        }
        if let Some(object) = self.stack.unbinds.take() {
            self.machine.end_loan(object);
        }
    }

    /// Lets the script go on that waits for a function of the game, with what the function gives.
    pub fn end_latent(&mut self, result: Variable) {
        self.stack.state = State::Running;
        self.stack.returned = result;
        let [inner, outer] = self.stack.last_objects();
        if inner == outer
            && let Some(frame) = self.stack.frames.last_mut()
        {
            // The stack left the object when it began to wait, and has to get in again.
            frame.receiver = Variable::None;
        }
        self.attempt_return(Moment::Update);
    }

    /// Whether the stack does not have to wait until the `OnInit` of an object is over. Those that belong to the
    /// beginning of any object never do.
    fn is_open(&self, object: Option<ObjectId>) -> bool {
        let object = object.and_then(|object| self.machine.heap.objects.get(object));
        self.stack.purpose != Purpose::Ordinary || object.is_none_or(|object| object.is_ready)
    }

    /// Gets into an object, unless another stack is in it or it is about to begin anew. Who is in it stays there.
    pub fn enter(&mut self, object: ObjectId) -> bool {
        let Some(object) = self.machine.heap.objects.get_mut(object) else { return true };
        if object.awaits_reset {
            return object.inside == Some(self.id);
        }
        *object.inside.get_or_insert(self.id) == self.id
    }

    /// Leaves an object, if there is one and the stack is in it.
    fn leave(&mut self, object: Option<ObjectId>) {
        if let Some(object) = object.and_then(|object| self.machine.heap.objects.get_mut(object)) {
            object.inside.take_if(|inside| *inside == self.id);
        }
    }

    /// Tries something again later, as another stack is in the way.
    fn put_off(&mut self, errand: Errand, moment: Moment) {
        match moment {
            Moment::Turn => self.queue(errand),
            Moment::Update => self.suspend(State::Shut(errand), errand),
        }
    }

    /// Lets the next update do something.
    pub fn queue(&mut self, errand: Errand) {
        match errand {
            Errand::Call => self.profile_call(),
            Errand::Return | Errand::GiveUp => self.profile_frame(ProfileStep::Ending),
        }
        self.machine.queue.push((self.id, errand));
    }

    /// Lets the update after this one do something.
    fn suspend(&mut self, state: State, errand: Errand) {
        self.stack.state = state;
        self.machine.waiting.push((self.id, errand));
    }

    /// What is to be called, and with what. Returns nothing if that is not clear.
    pub(super) fn wanted(&mut self) -> Option<(Called, Arguments)> {
        if let Some(request) = &self.stack.request {
            return Some((request.called, request.arguments.clone()));
        }
        let frame = self.stack.frames.last()?;
        let function = Arc::clone(&frame.function);
        let Body::Script(code) = &function.body else { return None };
        let Step::Call { callee, arguments, .. } = code.steps.get(frame.step)? else { return None };
        let (called, arguments) = self.prepare(callee, arguments)?;
        Some((called, Arguments::Inside(arguments)))
    }

    /// The variable with the object that the step of the innermost function calls something on.
    pub fn called_variable(&mut self) -> Option<Variable> {
        let frame = self.stack.frames.last()?;
        let (function, receiver) = (Arc::clone(&frame.function), frame.receiver.clone());
        let Body::Script(code) = &function.body else { return None };
        let Step::Call { callee, .. } = code.steps.get(frame.step)? else { return None };
        match callee {
            Callee::Method { receiver, .. } | Callee::Get { receiver, .. } | Callee::Set { receiver, .. } => {
                self.value(receiver)
            }
            Callee::Parent { .. } => Some(receiver),
            Callee::Global { .. } => None,
        }
    }

    /// Finds out what a step calls, and with what. Returns nothing if that is not clear.
    fn prepare(&mut self, callee: &Callee, arguments: &[Operand]) -> Option<(Called, Vec<Variable>)> {
        let called = match *callee {
            Callee::Method { name, ref receiver } => Called::Method { object: self.receiver(receiver), name },
            Callee::Get { property, ref receiver } => Called::Get { object: self.receiver(receiver), property },
            Callee::Set { property, ref receiver } => Called::Set { object: self.receiver(receiver), property },
            Callee::Parent { name } => {
                let frame = self.stack.frames.last()?;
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

    fn property_variable(&mut self, object: ObjectId, place: usize) -> Option<&mut Variable> {
        self.machine.heap.objects.get_mut(object)?.variables.get_mut(place)
    }

    /// Puts a function on the stack. Returns whether there was memory for it.
    fn push(&mut self, found: Found, arguments: Vec<Variable>) -> bool {
        let Found { function, receiver, class } = found;
        let locals = function.locals();
        let size = arguments.len() + locals.len();
        let Some(mark) = self.machine.memory.reserve(&mut self.stack.pages, size) else { return false };
        let first = self.stack.variables.len();
        self.stack.variables.extend(arguments);
        self.stack.variables.extend(locals.iter().map(|&(_, kind)| Variable::empty(kind)));
        self.stack.frames.push(Frame { function, receiver, class, first, step: 0, mark });
        self.profile_frame(ProfileStep::Begun);
        true
    }

    /// Takes the innermost function off the stack.
    fn pop(&mut self) {
        self.profile_frame(ProfileStep::Ended);
        if let Some(frame) = self.stack.frames.pop() {
            self.stack.variables.truncate(frame.first);
            self.machine.memory.release(&mut self.stack.pages, frame.mark);
        }
    }

    /// The object that is meant, if it can be used. A function that needs none has none.
    fn check_receiver(&self, called: Called) -> Result<Option<ObjectId>, CallProblem> {
        if let Called::Global { .. } = called {
            return Ok(None);
        }
        let name = called.name();
        let id = called.object().ok_or(CallProblem::NoObject(name))?;
        let object = self.machine.heap.objects.get(id).ok_or(CallProblem::NoObject(name))?;
        if !object.is_valid {
            let class = if let Called::Parent { class, .. } = called { class } else { object.class };
            let class = self.machine.classes.class(class).name;
            return Err(CallProblem::BrokenObject { class, function: name });
        }
        Ok(Some(id))
    }

    /// Finds the function that is meant. It depends on the class of the object, and on its state.
    pub fn find(&mut self, called: Called) -> Result<Found, CallProblem> {
        let name = called.name();
        if let Called::Global { class: class_name, .. } = called {
            let class = self.machine.find_class(self.engine, class_name).ok_or(CallProblem::Unknown)?;
            let function = self.machine.classes.global(class, name);
            let function = function.ok_or(CallProblem::NoGlobal { function: name, class: class_name })?;
            return Ok(Found { function: Arc::clone(function), receiver: Variable::None, class });
        }
        let found = called.object().and_then(|id| Some((id, self.machine.heap.objects.get(id)?)));
        let (id, object) = found.ok_or(CallProblem::NoObject(name))?;
        let classes = &self.machine.classes;
        let class = if let Called::Parent { class, .. } = called { class } else { object.class };
        let class_name = classes.class(class).name;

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

    /// Whether a function can be called while scripts run.
    fn is_immediate(&self, function: &Function) -> bool {
        match function.body {
            Body::Script(_) | Body::Get(_) | Body::Set(_) => true,
            Body::Native => {
                self.own_function(function).is_some() || self.native_for(function).is_some_and(Native::is_immediate)
            }
        }
    }

    /// Calls the function of the game that is the innermost of the stack. It gets copies of everything. Returns nothing if
    /// the stack waits for it, or goes on later without it.
    fn call_native(&mut self, function: &Function) -> Result<Option<Variable>, Failure> {
        let name = function.name;
        let Some(frame) = self.stack.frames.last() else { return Err(CallProblem::Unknown.into()) };
        let (object, first) = (frame.object(), frame.first);
        if let (Some(own), Some(object)) = (self.own_function(function), object) {
            let arguments = self.stack.variables[first..].to_vec();
            if let Some(result) = self.call_own(own, object, &arguments) {
                return Ok(Some(result));
            }
        }
        let script = object
            .and_then(|object| self.machine.heap.objects.get(object))
            .map(|object| Scripted { handle: object.handle, class: self.machine.classes.class(object.class).name });
        let arguments = self.stack.variables[first..].iter().map(|argument| self.machine.value_of(argument)).collect();
        let Some(native) = self.native_for(function) else {
            self.complain(Problem::Unbound(name));
            return Ok(Some(Variable::None));
        };

        let (is_latent, mut complaints) = (native.is_latent(), Vec::new());
        let mut call = Call::new(self.id, &mut complaints);
        let outcome = native.call(&mut call, self.engine, script, arguments);
        let (answer, orders) = call.into_answer();
        if is_latent {
            self.stack.state = State::Latent;
            self.leave(object);
        }
        for complaint in complaints {
            self.write_down(complaint);
        }
        self.follow_orders(orders);
        let text = match outcome {
            Ok(Outcome::Done(value)) => {
                let result = self.machine.variable_from(self.engine, value, function.returns);
                return Ok(Some(result.unwrap_or_default()));
            }
            Ok(Outcome::Waiting) => {
                if let Some(value) = answer {
                    let result = self.machine.variable_from(self.engine, value, function.returns);
                    self.end_latent(result.unwrap_or_default());
                }
                return Ok(None);
            }
            Err(CallError::NotStarted) => format!("Latent function {name} did not successfully start - aborting call"),
            Err(error @ (CallError::NoObject | CallError::Argument(_) | CallError::Count { .. })) => {
                format!("Unable to call {name} - {error}")
            }
        };
        self.complain(Problem::Native(text));
        if is_latent {
            self.end_latent(Variable::None);
            return Ok(None);
        }
        Err(Failure::Reported)
    }
}

impl<'a, E: Surroundings> Execution<'a, E> {
    /// The function of the game that a script declares, if it has the same signature.
    fn native_for(&self, function: &Function) -> Option<&'a Native<E>> {
        let machine = &*self.machine;
        let fits = |kinds: &[ValueType]| {
            let types = function.parameters.iter().map(|&(_, kind)| machine.value_type(kind));
            kinds.iter().cloned().eq(types)
        };
        let native = self.natives.get(machine.classes.class(function.class).name, function.name)?;
        let is_same = fits(native.parameters())
            && *native.result() == machine.value_type(function.returns)
            && native.is_method() != function.is_global;
        is_same.then_some(native)
    }
}
