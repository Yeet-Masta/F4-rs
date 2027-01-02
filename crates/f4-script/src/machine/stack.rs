//! Functions that run one inside the other, and what they do when it is their turn.

use std::{mem, sync::Arc};

use f4_save::scripts::Freezing;

use super::{
    Machine,
    calls::{Arguments, Attempt, Called, Moment},
    memory::{Mark, Pages},
    variables::Misfit,
};
use crate::{
    Natives, StackId, Surroundings,
    class::{Body, ClassId, Code, Function, Step},
    heap::{ObjectId, Variable},
    native::Severity,
    report::{Problem, Report, Running, Target},
    request::Ticket,
};

/// A script that runs or waits, with all functions that it is in.
#[derive(Debug)]
pub(super) struct Stack {
    /// What the game called, until that function begins.
    pub request: Option<Request>,
    /// The functions, the innermost last.
    pub frames: Vec<Frame>,
    /// Their variables.
    pub variables: Vec<Variable>,
    /// What the last function returned.
    pub returned: Variable,
    pub state: State,
    /// Whether the innermost function has to take what the one that it called returned.
    pub has_result: bool,
    /// The memory of the functions.
    pub pages: Pages,
    /// Who wants to know what comes out.
    pub asker: Option<Asker>,
    /// Whether it was told to stop, so that the game could be saved.
    pub freezing: Freezing,
    pub purpose: Purpose,
    /// What is taken off its thing once the stack has ended.
    pub unbinds: Option<ObjectId>,
}

/// A function that the game called.
#[derive(Debug)]
pub(super) struct Request {
    pub called: Called,
    /// The class that the save has for the variable with the object, if the call comes from one.
    pub receiver: Option<ClassId>,
    pub arguments: Arguments,
}

/// What a stack is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Purpose {
    /// Anything that happens in the life of an object. It has to wait until an object is ready.
    #[default]
    Ordinary,
    /// Sets a property of an object that is not ready.
    Property,
    /// The `OnInit` of an object.
    Init,
}

/// Who wants to know the result of a stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Asker {
    /// The game, which gets it with this number.
    Game(Ticket),
    /// Whoever called a function of the [`Machine`] that does not return before.
    Caller,
}

/// What a stack does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum State {
    /// It goes on as soon as it has its turn.
    Running,
    /// All functions are done.
    Finished,
    /// There is no memory for the next function.
    Memory,
    /// A function of the game takes time.
    Latent,
    /// Another stack is in the object that it wants to go to.
    Shut(Errand),
}

/// What a stack has to do before its innermost function can go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Errand {
    /// Call the next function.
    Call,
    /// Go back to the function that called the innermost one.
    Return,
    /// Go back to the innermost function, as what it called never began.
    GiveUp,
}

/// A function that runs.
#[derive(Debug)]
pub(super) struct Frame {
    pub function: Arc<Function>,
    /// What it runs on. Its type is the class that has the function.
    pub receiver: Variable,
    /// The class of the object, or that of a function without one.
    pub class: ClassId,
    /// Where its variables begin among those of all functions.
    pub first: usize,
    /// What it does now.
    pub step: usize,
    /// The memory that there was without it.
    pub mark: Mark,
}

impl Frame {
    /// The object that it runs on.
    pub fn object(&self) -> Option<ObjectId> {
        if let Variable::Object(_, object) = self.receiver { object } else { None }
    }
}

impl Stack {
    /// A stack that calls this as soon as it can.
    pub fn new(request: Request, asker: Option<Asker>) -> Self {
        Self {
            request: Some(request),
            frames: Vec::new(),
            variables: Vec::new(),
            returned: Variable::None,
            state: State::Running,
            has_result: false,
            pages: Pages::default(),
            asker,
            freezing: Freezing::No,
            purpose: Purpose::default(),
            unbinds: None,
        }
    }

    /// Everything that it can still use.
    pub fn in_use(&self) -> impl Iterator<Item = &Variable> {
        let receivers = self.frames.iter().map(|frame| &frame.receiver);
        let requested = match &self.request {
            Some(Request { arguments: Arguments::Inside(variables), .. }) => variables.as_slice(),
            Some(Request { arguments: Arguments::Outside(_), .. }) | None => &[],
        };
        self.variables.iter().chain(receivers).chain(requested).chain([&self.returned])
    }

    /// The object that the game called, if its function has not begun.
    pub fn requested(&self) -> Option<ObjectId> {
        self.request.as_ref().and_then(|request| request.called.object())
    }

    /// The object that the innermost function runs on.
    pub fn object(&self) -> Option<ObjectId> {
        self.frames.last().and_then(Frame::object)
    }

    /// The objects of the innermost function and of the one that called it.
    pub fn last_objects(&self) -> [Option<ObjectId>; 2] {
        let mut objects = self.frames.iter().rev().map(Frame::object);
        [(); 2].map(|()| objects.next().flatten())
    }
}

/// What comes after a step.
enum Next {
    /// The one behind it.
    Following,
    /// The one with this number.
    Step(usize),
    /// Another function goes on.
    Function,
    /// The stack has to wait.
    Nothing,
}

/// Why a function does not go on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pause {
    /// Another one of the stack does.
    Function,
    /// The turn is over.
    Turn,
    /// The stack has to wait.
    Stack,
}

/// A stack that does something, with all that it needs. While it does, the machine has all stacks but this one.
pub(super) struct Execution<'a, E> {
    pub machine: &'a mut Machine,
    pub natives: &'a Natives<E>,
    pub engine: &'a mut E,
    pub id: StackId,
    pub stack: Stack,
}

impl<E: Surroundings> Execution<'_, E> {
    /// Goes on for as many steps as each stack gets. If it could do more, it gets another turn after all others.
    pub fn take_turn(&mut self) {
        /// This is how the original stops endless loops from stopping everything else.
        const STEPS: u32 = 100;

        if mem::take(&mut self.stack.has_result) {
            self.take_result();
        }
        if self.stack.freezing == Freezing::Begun {
            self.stop();
            return;
        }
        let mut left = STEPS;
        let mut pause = Pause::Function;
        while pause == Pause::Function {
            let Some(frame) = self.stack.frames.last() else { return };
            let function = Arc::clone(&frame.function);
            // Only functions in scripts go on.
            let Body::Script(code) = &function.body else { return };
            pause = self.run_function(code, &mut left);
        }
        if pause == Pause::Turn {
            self.machine.ready.push(self.id);
        }
    }

    /// Runs a function until it ends, calls another one, or has no steps left.
    fn run_function(&mut self, code: &Code, left: &mut u32) -> Pause {
        while let Some(frame) = self.stack.frames.last() {
            if *left == 0 {
                return Pause::Turn;
            }
            *left -= 1;
            let now = frame.step;
            let next = match code.steps.get(now) {
                Some(step) => self.step(step),
                None => self.end(Variable::None),
            };
            let next = match next {
                Next::Following => now + 1,
                Next::Step(step) => step,
                Next::Function => return Pause::Function,
                Next::Nothing => return Pause::Stack,
            };
            if let Some(frame) = self.stack.frames.last_mut() {
                frame.step = next;
            }
            if self.machine.heap.is_crowded() {
                self.machine.sweep(Some(&self.stack));
            }
        }
        Pause::Stack
    }

    fn step(&mut self, step: &Step) -> Next {
        match *step {
            Step::Nothing => {}
            Step::Jump { target } => return Next::Step(target),
            Step::JumpIf { ref condition, expected, target } => {
                if let Some(condition) = self.value(condition)
                    && self.is_true(&condition) == expected
                {
                    return Next::Step(target);
                }
            }
            Step::Call { .. } => return self.call(),
            Step::Return(ref value) => {
                let value = self.value(value).unwrap_or_default();
                return self.end(value);
            }
            Step::Assign { to, ref value } => {
                let value = self.value(value);
                self.assign_or(Misfit::Nothing, to, value.unwrap_or_default());
            }
            Step::Cast { to, ref value } => match self.value(value) {
                Some(value) => self.cast_into(to, &value),
                None => self.assign(to, Variable::None),
            },
            Step::Is { to, ref value, kind } => {
                let value = self.value(value);
                let is = value.is_some_and(|value| self.is_type(&value, kind));
                self.assign(to, Variable::Bool(is));
            }
            Step::Calculate { to, ref calculation } => self.calculate(to, calculation),
            Step::Array(ref step) => self.use_array(step),
            Step::StructCreate { to } => self.create_struct(to),
            Step::StructGet { to, from, member } => self.get_member(to, from, member),
            Step::StructSet { to, member, ref value } => self.set_member(to, member, value),
        }
        Next::Following
    }

    /// Calls what the step says at which the innermost function is.
    fn call(&mut self) -> Next {
        match self.attempt_call(Moment::Turn) {
            Attempt::Entered => Next::Function,
            Attempt::Returned => {
                self.take_result();
                Next::Function
            }
            Attempt::Waiting => Next::Nothing,
        }
    }

    /// Ends the innermost function. What called it goes on behind the call, if it can. The outermost one ends when the
    /// machine looks at its queue.
    fn end(&mut self, result: Variable) -> Next {
        self.stack.returned = result;
        if self.stack.frames.len() <= 1 {
            self.queue(Errand::Return);
            return Next::Nothing;
        }
        if self.attempt_return(Moment::Turn) {
            self.take_result();
            Next::Function
        } else {
            Next::Nothing
        }
    }

    /// Gives the innermost function the result of its call, and lets it go on behind that.
    fn take_result(&mut self) {
        let Some(frame) = self.stack.frames.last() else { return };
        let function = Arc::clone(&frame.function);
        if let Body::Script(code) = &function.body
            && let Some(&Step::Call { to: Some(to), .. }) = code.steps.get(frame.step)
        {
            let result = self.stack.returned.clone();
            self.assign(to, result);
        }
        if let Some(frame) = self.stack.frames.last_mut() {
            frame.step += 1;
        }
    }

    /// Writes an error into the log.
    pub fn complain(&mut self, problem: impl Into<Problem>) {
        self.report(Severity::Error, problem.into());
    }

    /// Writes into the log, with all functions that run.
    pub fn report(&mut self, severity: Severity, problem: Problem) {
        let calls = self.stack.frames.iter().rev().map(|frame| self.machine.running(frame)).collect();
        self.machine.log.push(Report::Run { severity, problem, calls });
    }
}

impl Machine {
    /// What the log says about a function that runs.
    pub(super) fn running(&self, frame: &Frame) -> Running {
        let (source, line) = match &frame.function.body {
            Body::Script(code) => (Arc::clone(&code.source), code.lines.get(frame.step).or(code.lines.last()).copied()),
            Body::Native | Body::Get(_) | Body::Set(_) => (Arc::from("<native>"), None),
        };
        let object = frame.object().and_then(|object| self.heap.objects.get(object));
        Running {
            target: object.map(|object| Target(object.handle)),
            class: self.classes.class(frame.class).name,
            state: frame.function.state,
            function: frame.function.name,
            source,
            line,
        }
    }
}
