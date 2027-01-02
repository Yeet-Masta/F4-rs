//! Which stack does something, and when.

use std::{mem, time::Duration};

use f4_core::name::Name;

use super::{
    Machine, PropertyError,
    calls::{Arguments, Called, Moment},
    stack::{Asker, Errand, Execution, Purpose, Request, Stack, State},
};
use crate::{
    Finished, Natives, Run, StackId, Surroundings, Value,
    class::{Body, Function},
    heap::{ObjectId, Variable},
    report::{Problem, Report},
    time::Time,
};

impl Machine {
    /// Begins to run a function that the game asks for. It is called in the next [`update`](Self::update). Returns whether
    /// there is such a function. If not, nobody gets an answer.
    pub fn run(&mut self, surroundings: &mut impl Surroundings, run: Run) -> bool {
        self.try_run(surroundings, run).is_some()
    }

    fn try_run(&mut self, surroundings: &mut impl Surroundings, run: Run) -> Option<()> {
        let Run { target, class, function: name, arguments, ticket } = run;
        let (called, function) = if let Some(handle) = target {
            let class = self.find_class(surroundings, class)?;
            let object = self.attached(handle, class, true)?;
            let found = self.heap.objects.get(object)?;
            let (_, function) = self.classes.method(found.class, found.state, name)?;
            (Called::Method { object: Some(object), name }, function)
        } else {
            let id = self.find_class(surroundings, class)?;
            (Called::Global { class, name }, self.classes.global(id, name)?)
        };
        if does_nothing(function) {
            self.finished.extend(ticket.map(|ticket| Finished { ticket, value: Value::None }));
            return Some(());
        }
        let request = Request { called, receiver: None, arguments: Arguments::Outside(arguments) };
        let stack = self.add_stack(request, ticket.map(Asker::Game));
        self.profile_queued(stack, 0, called);
        self.queue.push((stack, Errand::Call));
        Some(())
    }

    /// Lets the next update call a function that nobody waits for.
    pub(super) fn start(&mut self, called: Called, arguments: Arguments, purpose: Purpose) {
        let id = self.add_stack(Request { called, receiver: None, arguments }, None);
        if let Some(stack) = self.stacks.get_mut(&id) {
            stack.purpose = purpose;
        }
        self.profile_queued(id, 0, called);
        self.queue.push((id, Errand::Call));
    }

    /// Lets a script go on that waits for a function of the game, with what the function gives. Between saving and the next
    /// [`update`](Self::update), it only takes note of that.
    pub fn resume<E: Surroundings>(&mut self, natives: &Natives<E>, engine: &mut E, stack: StackId, value: Value) {
        let waiting = self.stacks.get(&stack).filter(|found| found.state == State::Latent);
        let kind = waiting.and_then(|found| found.frames.last()).map(|frame| frame.function.returns);
        let result = kind.and_then(|kind| self.variable_from(engine, value, kind)).unwrap_or_default();
        if self.frozen.stands_still() {
            self.frozen.returns.push((stack, result));
        } else {
            self.end_wait(natives, engine, stack, result);
        }
    }

    /// Lets a stack go on that waits for a function of the game.
    pub(super) fn end_wait<E: Surroundings>(
        &mut self,
        natives: &Natives<E>,
        engine: &mut E,
        stack: StackId,
        result: Variable,
    ) {
        if !self.stacks.contains_key(&stack) {
            self.log.push(Report::Gone(stack));
            return;
        }
        self.with_stack(natives, engine, stack, |execution| {
            if execution.stack.state == State::Latent {
                execution.end_latent(result);
            } else {
                execution.complain(Problem::NotLatent(stack));
            }
        });
    }

    /// The results that were asked for, in the order in which the functions ended.
    pub fn take_finished(&mut self) -> Vec<Finished> {
        mem::take(&mut self.finished)
    }

    /// Whether a stack still runs or waits.
    pub fn is_running(&self, stack: StackId) -> bool {
        self.stacks.contains_key(&stack)
    }

    /// Lets scripts run until all of them wait for something, or until the time is over.
    ///
    /// Each stack does a few steps, and then it is the turn of the next. All get a turn before the clock is looked at, so
    /// it can take somewhat longer.
    pub fn run_scripts<E: Surroundings>(&mut self, natives: &Natives<E>, engine: &mut E, mut time: Time<'_>) {
        let all = time.begin(1.0);
        loop {
            let ready = mem::take(&mut self.ready);
            for &stack in &ready {
                self.with_stack(natives, engine, stack, |execution| execution.take_turn());
            }
            if ready.is_empty() || !time.is_left(all) {
                break;
            }
        }
    }

    /// Lets objects begin anew, calls functions of the game, ends functions, and frees what nobody needs.
    ///
    /// The functions are those of the game that scripts want, and others that the game wants. Those that had to wait for
    /// another stack go on, too.
    ///
    /// What cannot be done in this time is done in the next update. One thing is always done.
    pub fn update<E: Surroundings>(&mut self, natives: &Natives<E>, engine: &mut E, mut time: Time<'_>) {
        self.crowd.look_at_memory(&self.memory);
        self.begin_to_thaw();
        self.do_resets(engine, &mut time);
        self.do_errands(natives, engine, &mut time);
        self.try_again(natives, engine, &mut time);
        self.free_unneeded(engine);
    }

    /// Does what is in the queue, also what gets into it meanwhile.
    fn do_errands<E: Surroundings>(&mut self, natives: &Natives<E>, engine: &mut E, time: &mut Time<'_>) {
        /// The part of the time for this.
        const SHARE: f32 = 0.45;

        let span = time.begin(SHARE);
        self.crowd.count_stacks(self.stacks.len());
        while let Some((stack, errand)) = self.queue.pop() {
            self.with_stack(natives, engine, stack, |execution| execution.run_errand(errand));
            if !time.is_left(span) {
                break;
            }
        }
    }

    /// Lets stacks try once more what they could not do before.
    fn try_again<E: Surroundings>(&mut self, natives: &Natives<E>, engine: &mut E, time: &mut Time<'_>) {
        /// The part of the time for this.
        const SHARE: f32 = 0.4;

        let mut span = time.begin(SHARE);
        self.thaw(natives, engine, time, span);
        let mut is_time_left = self.crowd.is_hurrying() || time.is_left(span);
        self.crowd.count_waiting(self.waiting.len() + self.left_over.len());
        // Those that do not get their turn now come after all that begin to wait before the next update.
        mem::swap(&mut self.waiting, &mut self.left_over);
        while is_time_left {
            let next = if self.crowd.is_hurrying() { self.left_over.pop_fairly() } else { self.left_over.pop() };
            let Some((stack, errand)) = next else { break };
            self.with_stack(natives, engine, stack, |execution| {
                execution.stack.state = State::Running;
                execution.run_errand(errand);
            });
            if self.crowd.is_hurrying() && self.left_over.has_line() {
                // Nobody may be left over, whatever that costs.
                span = time.begin(SHARE);
            } else {
                is_time_left = time.is_left(span);
            }
        }
    }

    /// Lets a stack do something, if it is still there.
    pub(super) fn with_stack<E>(
        &mut self,
        natives: &Natives<E>,
        engine: &mut E,
        id: StackId,
        action: impl FnOnce(&mut Execution<'_, E>),
    ) {
        let Some(stack) = self.stacks.remove(&id) else { return };
        let mut execution = Execution { machine: self, natives, engine, id, stack };
        action(&mut execution);
        let stack = execution.stack;
        if stack.state != State::Finished {
            self.stacks.insert(id, stack);
        }
    }

    fn add_stack(&mut self, request: Request, asker: Option<Asker>) -> StackId {
        let id = self.next_stack;
        self.stacks.insert(id, Stack::new(request, asker));
        let mut next = id;
        loop {
            next = StackId(next.0.wrapping_add(1));
            if !self.stacks.contains_key(&next) {
                break;
            }
            // Only after more than four billion stacks.
            self.log.push(Report::Used(next));
        }
        self.next_stack = next;
        id
    }

    /// Runs a function of an object, and everything that it calls, without looking at the clock. Returns its result, or
    /// nothing if it cannot run or waits for something that the game does later. All other stacks run meanwhile.
    ///
    /// This is for tests and tools. In the game, a script that never ends would stop everything.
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

    /// As [`call_method`](Self::call_method), for a function that needs no object.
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
        if self.variable_from(engine, value.clone(), found.kind).is_none() {
            return Err(PropertyError::Type { class, property: name });
        }
        self.call(natives, engine, Called::Set { object: Some(object), property: name }, vec![value]);
        Ok(())
    }

    fn call<E: Surroundings>(
        &mut self,
        natives: &Natives<E>,
        engine: &mut E,
        called: Called,
        arguments: Vec<Value>,
    ) -> Value {
        self.result = None;
        let request = Request { called, receiver: None, arguments: Arguments::Outside(arguments) };
        let stack = self.add_stack(request, Some(Asker::Caller));
        self.with_stack(natives, engine, stack, |execution| execution.run_errand(Errand::Call));
        self.settle(natives, engine, stack);
        if let Some(stack) = self.stacks.get_mut(&stack) {
            stack.asker = None;
        }
        self.result.take().unwrap_or_default()
    }

    /// Lets everything run until a stack is finished, or until nothing can go on without the game.
    fn settle<E: Surroundings>(&mut self, natives: &Natives<E>, engine: &mut E, stack: StackId) {
        let mut clock = || Duration::ZERO;
        let mut was_idle = false;
        while self.is_running(stack) {
            self.run_scripts(natives, engine, Time::new(Duration::ZERO, &mut clock));
            self.update(natives, engine, Time::new(Duration::ZERO, &mut clock));
            // Those that wait for each other try it once more.
            let is_idle = self.ready.is_empty() && self.queue.len() == 0;
            if is_idle && was_idle {
                break;
            }
            was_idle = is_idle;
        }
    }
}

impl<E: Surroundings> Execution<'_, E> {
    /// Does what the stack has to do before its innermost function can go on.
    fn run_errand(&mut self, errand: Errand) {
        match errand {
            Errand::Call => _ = self.attempt_call(Moment::Update),
            Errand::Return => _ = self.attempt_return(Moment::Update),
            Errand::GiveUp => _ = self.attempt_give_up(Moment::Update),
        }
    }
}

/// Whether a function has no steps. The original does not even make a stack for it.
pub(super) fn does_nothing(function: &Function) -> bool {
    match &function.body {
        Body::Script(code) => code.steps.is_empty(),
        Body::Native | Body::Get(_) | Body::Set(_) => false,
    }
}
