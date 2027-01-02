//! What each kind of node does when a thread enters it, goes on with it, breaks it off and leaves it.

use std::mem;

use f4_core::name::Name;
use f4_world::time::{TimeStamp, Timer};

use super::{
    After, By, Claiming, Holds, Kind, Machine, Mind, Moment, NodeId, Status, Then, Together,
    resource::Claimed,
    thread::{Choice, ContextPlace, Course, Frame, Marks, State, ThreadKey},
};

/// How many steps all threads together can make in a frame.
///
/// Trees can go round without ever staying anywhere, such as a [loop](Kind::Loop) whose children all end at once. What
/// is left then goes on in the next frame.
const MOST_STEPS: u32 = 100_000;

impl<M: Mind> Machine<M> {
    /// Lets threads run until none is left for this frame.
    pub(super) fn run_queue(&mut self, moment: &mut Moment<'_, M>) {
        let mut steps = 0;
        while let Some(key) = self.queue.pop() {
            if !self.begin_frame(key, moment) {
                continue;
            }
            let outer = self.current.replace(key);
            while !self.step(key, moment) && steps < MOST_STEPS {
                steps += 1;
            }
            if self.threads[key].has_ended() {
                self.order.retain(|&other| other != key);
            }
            self.current = outer;
            if steps >= MOST_STEPS {
                self.queue.clear();
            }
        }
    }

    /// Says whether a thread can run, and brings its context up to date if it is the first one that needs it.
    fn begin_frame(&mut self, key: ThreadKey, moment: &mut Moment<'_, M>) -> bool {
        let Some(thread) = self.threads.get_mut(key) else { return false };
        let can_run = !thread.marks.intersects(Marks::PAUSED | Marks::SUSPENDED);
        thread.marks.remove(Marks::CONTEXT_UPDATED);
        if can_run
            && let Some(context) = thread.context
            && let Some(above) = self.threads.get(context.thread)
            && !above.marks.contains(Marks::CONTEXT_UPDATED)
            && above.status != Status::Aborted
        {
            self.update_context(context, moment);
            let above = &mut self.threads[context.thread];
            above.marks.insert(Marks::CONTEXT_UPDATED);
            if above.status == Status::Aborted {
                above.marks.insert(Marks::CONTEXT_ENDED);
            }
        }
        can_run
    }

    /// Asks a context whether it still holds, and ends what is below it if not.
    fn update_context(&mut self, context: ContextPlace, moment: &mut Moment<'_, M>) {
        let ContextPlace { thread: key, depth } = context;
        let forest = moment.forest;
        let Some(frame) = self.threads[key].frames.get_mut(depth) else { return };
        let Kind::Context(task) = &forest.node(frame.node).kind else { return };
        let mut state = mem::take(&mut frame.state);
        let outer = self.current.replace(key);
        if let State::Context { memory, .. } = &mut state {
            let (mind, mut here) = self.at(key, moment);
            let holds = mind.update_context(task, memory, &mut here);
            if holds == Holds::NoLonger {
                self.end_context(context, moment);
            }
        }
        self.current = outer;
        self.threads[key].frames[depth].state = state;
    }

    /// Ends a context that no longer holds: at once if the thread is at it, and otherwise by breaking off what is below.
    /// That is also the way if the thread is only about to enter the node below.
    fn end_context(&mut self, context: ContextPlace, moment: &Moment<'_, M>) {
        let thread = &mut self.threads[context.thread];
        let is_last = thread.frames.len() == context.depth + 1;
        if is_last && thread.course != Course::Descending {
            thread.fail(moment.forest);
        } else {
            self.abort(context.thread);
        }
    }

    /// Lets a thread go on by one node. Says whether that was all for this frame.
    fn step(&mut self, key: ThreadKey, moment: &mut Moment<'_, M>) -> bool {
        let forest = moment.forest;
        let thread = &mut self.threads[key];
        if thread.course == Course::Descending
            && thread.status != Status::Aborted
            && let Some(node) = thread.node
        {
            thread.course = Course::Updating;
            // It is at that node already if a save has sent it to one that is not there any more.
            if thread.frames.last().is_none_or(|last| last.node != node) {
                self.enter(key, node, moment);
            }
        }

        let thread = &self.threads[key];
        if thread.course == Course::Updating && !thread.marks.intersects(Marks::PAUSED | Marks::SUSPENDED) {
            if thread.status == Status::Aborted {
                self.abort_node(key, moment);
            } else {
                self.update_node(key, moment);
            }
        }

        let course = self.threads[key].course;
        let is_restarting = course == Course::Restarting;
        match course {
            Course::Ascending | Course::Restarting => {
                self.threads[key].course = Course::Updating;
                self.exit(key, moment);
                if is_restarting {
                    let thread = &mut self.threads[key];
                    thread.course = Course::Descending;
                    mem::swap(&mut thread.node, &mut thread.previous);
                }
            }
            Course::Descending => {
                let thread = &mut self.threads[key];
                if thread.status == Status::Aborted {
                    // It never entered the node, so there is nothing to leave.
                    thread.ascend(forest);
                    thread.course = Course::Updating;
                }
            }
            Course::Updating => {
                let thread = &mut self.threads[key];
                thread.previous = thread.node;
            }
        }

        let thread = &mut self.threads[key];
        if thread.frames.is_empty() && !is_restarting {
            thread.node = None;
            if let Some(parent) = thread.parent {
                self.resume(parent);
            }
        }
        let thread = &self.threads[key];
        thread.node == thread.previous || thread.node.is_none() || is_restarting
    }

    /// Enters a node.
    fn enter(&mut self, key: ThreadKey, node: NodeId, moment: &mut Moment<'_, M>) {
        self.add_frame(key, node);
        let state = self.begin(key, node, moment);
        if let Some(frame) = self.threads[key].frames.last_mut() {
            frame.state = state;
        }
    }

    pub(super) fn add_frame(&mut self, key: ThreadKey, node: NodeId) {
        self.entered += 1;
        self.threads[key].frames.push(Frame { node, state: State::Nothing, entered: self.entered });
    }

    /// Does what a node does first, and gives what it has to remember.
    fn begin(&mut self, key: ThreadKey, node: NodeId, moment: &mut Moment<'_, M>) -> State<M::Memory> {
        let forest = moment.forest;
        match &forest.node(node).kind {
            Kind::Root => {
                let caller = self.threads[key].previous;
                self.threads[key].descend(0, forest);
                State::Root { caller }
            }
            Kind::Link(tree) => {
                let root = moment.mind.own_tree(*tree).or_else(|| forest.root(*tree));
                let thread = &mut self.threads[key];
                match root {
                    Some(root) => thread.descend_to(Some(root)),
                    None => thread.fail(forest),
                }
                State::Nothing
            }
            Kind::Sequence | Kind::Loop => {
                self.threads[key].descend(0, forest);
                State::Child(Some(0))
            }
            Kind::Choose { .. } => {
                let mut choice = Choice { chosen: None, used: 0, began: TimeStamp::now(moment.clock) };
                self.choose_next(key, node, &mut choice, moment);
                State::Choice(choice)
            }
            Kind::Watch(interval) => {
                let timer = Timer::start(*interval, moment.clock);
                let chosen = self.choose(key, node, By::Condition, None, &mut 0, moment);
                let child = chosen.map(|chosen| self.add_child(key, chosen, true, moment));
                if child.is_none() {
                    self.threads[key].fail(forest);
                }
                State::Watch { child, chosen, interval: *interval, timer }
            }
            Kind::While => {
                let asked = TimeStamp::now(moment.clock);
                let goes_on = self.has_value(key, node, moment);
                let child = goes_on.then(|| self.add_child(key, 0, true, moment));
                if child.is_none() {
                    self.threads[key].fail(forest);
                }
                State::While { child, asked }
            }
            Kind::If { test, or_fail } => {
                if self.test(key, test, moment) {
                    self.threads[key].descend(0, forest);
                } else {
                    if *or_fail {
                        self.threads[key].status = Status::Failed;
                    }
                    self.threads[key].ascend(forest);
                }
                State::Nothing
            }
            Kind::Parallel(together) => self.begin_together(key, 1, None, *together, moment),
            Kind::Spawn { count, together } => {
                let count = self.whole(key, count, moment);
                self.begin_together(key, count, Some(count), *together, moment)
            }
            Kind::Repeat { after, pause } => {
                self.threads[key].descend(0, forest);
                State::Repeat { after: *after, pause: *pause, timer: Timer::STOPPED }
            }
            Kind::Idle(seconds) => State::Idle(Timer::start(self.amount(key, seconds, moment), moment.clock)),
            Kind::Pause => {
                self.threads[key].pause();
                State::Nothing
            }
            Kind::Await(_) => {
                self.threads[key].pause();
                State::Await { after: After::all(), waiting: true }
            }
            Kind::Claim { resource, priority, manner } => {
                self.begin_claim(key, *resource, *priority as u32, *manner, moment)
            }
            Kind::Reset(resource) => {
                self.use_resource(*resource);
                if !self.reset(*resource, key) {
                    self.threads[key].pause();
                }
                State::Reset(*resource)
            }
            Kind::Reprioritize { resource, priority } => self.begin_priority(key, *resource, *priority as u32, moment),
            Kind::Wait | Kind::Check(_) | Kind::Tell(_) | Kind::WaitWhile(_) => State::Nothing,
            Kind::Context(task) => self.begin_context(key, task, moment),
            Kind::Do(task) => {
                let (mind, mut here) = self.at(key, moment);
                let (memory, next) = mind.enter(task, &mut here);
                self.threads[key].follow(next, forest);
                State::Do(memory)
            }
        }
    }

    /// Starts all children, `count` times each.
    fn begin_together(
        &mut self,
        key: ThreadKey,
        times: u32,
        count: Option<u32>,
        flags: Together,
        moment: &Moment<'_, M>,
    ) -> State<M::Memory> {
        let children = self.threads[key].node.map_or(0, |node| moment.forest.node(node).children.len());
        let places = (0..times).flat_map(|_| 0..children);
        let threads: Vec<_> = places.map(|child| self.add_child(key, child, false, moment)).collect();
        self.add_all_to_order(&threads);
        self.threads[key].pause();
        State::Together { threads, flags, count }
    }

    fn begin_claim(
        &mut self,
        key: ThreadKey,
        resource: Name,
        priority: u32,
        manner: Claiming,
        moment: &Moment<'_, M>,
    ) -> State<M::Memory> {
        self.use_resource(resource);
        let interrupts = manner.contains(Claiming::INTERRUPT);
        let waits = match self.claim(resource, key, priority, interrupts) {
            Claimed::Yes => false,
            Claimed::Soon => true,
            Claimed::No if manner.intersects(Claiming::INTERRUPT | Claiming::NOW_OR_NEVER) => {
                self.threads[key].fail(moment.forest);
                false
            }
            Claimed::No => true,
        };
        if waits {
            self.threads[key].pause();
        }
        State::Claim { resource, priority, manner, child: None }
    }

    fn begin_priority(
        &mut self,
        key: ThreadKey,
        resource: Name,
        priority: u32,
        moment: &Moment<'_, M>,
    ) -> State<M::Memory> {
        self.use_resource(resource);
        let previous = self.reprioritize(resource, key, priority);
        let thread = &mut self.threads[key];
        if previous.is_some() {
            thread.descend(0, moment.forest);
        } else {
            thread.fail(moment.forest);
        }
        State::Reprioritize { resource, priority, previous: previous.map_or(0, Into::into) }
    }

    fn begin_context(&mut self, key: ThreadKey, task: &M::Task, moment: &mut Moment<'_, M>) -> State<M::Memory> {
        let forest = moment.forest;
        let (mind, mut here) = self.at(key, moment);
        let (mut memory, mut holds) = mind.enter_context(task, &mut here);
        let outer = self.surround_with_context(key);
        if holds == Holds::Still {
            let (mind, mut here) = self.at(key, moment);
            holds = mind.update_context(task, &mut memory, &mut here);
        }
        let thread = &mut self.threads[key];
        if holds == Holds::NoLonger {
            thread.fail(forest);
        } else if thread.status != Status::Failed {
            thread.descend(0, forest);
        }
        State::Context { memory, outer }
    }

    /// Makes the node that a thread has just entered its context, and gives the one that it had.
    pub(super) fn surround_with_context(&mut self, key: ThreadKey) -> Option<ContextPlace> {
        let thread = &mut self.threads[key];
        let depth = thread.frames.len().saturating_sub(1);
        thread.context.replace(ContextPlace { thread: key, depth })
    }

    /// Starts a thread for a child of the node where a thread is.
    fn add_child(&mut self, key: ThreadKey, child: usize, runs_now: bool, moment: &Moment<'_, M>) -> ThreadKey {
        let thread = self.add_thread_below(Some(key));
        self.send_child(key, thread, child, moment);
        if runs_now {
            self.add_to_order(thread);
        }
        thread
    }

    /// Sends a thread to a child of the node where another one is.
    fn send_child(&mut self, key: ThreadKey, thread: ThreadKey, child: usize, moment: &Moment<'_, M>) {
        let parent = self.threads[key].node;
        let node = parent.and_then(|parent| moment.forest.node(parent).children.get(child).copied());
        let thread = &mut self.threads[thread];
        thread.status = Status::Normal;
        thread.descend_to(node);
        thread.previous = parent;
    }

    /// Goes on with the node where a thread is.
    fn update_node(&mut self, key: ThreadKey, moment: &mut Moment<'_, M>) {
        let forest = moment.forest;
        let Some(node) = self.threads[key].node else { return };
        let mut state = self.take_state(key);
        match (&forest.node(node).kind, &mut state) {
            (Kind::Root, State::Root { caller }) => self.threads[key].ascend_to(*caller),
            (Kind::Sequence, State::Child(child)) => {
                let next = child.map_or(0, |child| child + 1);
                *child = Some(next);
                let thread = &mut self.threads[key];
                if thread.status != Status::Failed && next < forest.node(node).children.len() {
                    thread.descend(next, forest);
                } else {
                    thread.ascend(forest);
                }
            }
            (Kind::Loop, State::Child(child)) => {
                let thread = &mut self.threads[key];
                if thread.status == Status::Failed {
                    thread.ascend(forest);
                } else {
                    let next = child.map_or(0, |child| child + 1) % forest.node(node).children.len().max(1);
                    *child = Some(next);
                    thread.descend(next, forest);
                }
            }
            (Kind::Choose { then, .. }, State::Choice(choice)) => {
                self.update_choice(key, node, *then, choice, moment);
            }
            (Kind::Watch(_), State::Watch { .. }) => self.update_watch(key, node, &mut state, moment),
            (Kind::While, State::While { child, asked }) => self.update_while(key, node, *child, asked, moment),
            (Kind::Parallel(_) | Kind::Spawn { .. }, State::Together { threads, flags, .. }) => {
                self.update_together(key, threads, flags, moment);
            }
            (Kind::Repeat { .. }, State::Repeat { after, pause, timer }) => {
                self.update_repeat(key, *after, *pause, timer, moment);
            }
            (Kind::Idle(_), State::Idle(timer)) => {
                if timer.is_over(moment.clock) {
                    self.threads[key].ascend(forest);
                }
            }
            (Kind::Await(_), State::Await { after, waiting }) => self.update_await(key, *after, waiting, moment),
            (Kind::Claim { .. }, State::Claim { resource, manner, child, .. }) => {
                self.update_claim(key, *resource, manner, child, moment);
            }
            (Kind::Wait, _) => {
                if self.has_value(key, node, moment) {
                    self.threads[key].ascend(forest);
                }
            }
            (Kind::Check(test), _) => {
                if !self.test(key, test, moment) {
                    self.threads[key].status = Status::Failed;
                }
                self.threads[key].ascend(forest);
            }
            (Kind::Tell(question), _) => {
                let (mind, mut here) = self.at(key, moment);
                mind.test(question, &mut here);
                self.threads[key].ascend(forest);
            }
            (Kind::WaitWhile(test), _) => {
                if !self.test(key, test, moment) {
                    self.threads[key].ascend(forest);
                }
            }
            (Kind::Do(task), State::Do(memory)) => {
                let (mind, mut here) = self.at(key, moment);
                let next = mind.update(task, memory, &mut here);
                self.threads[key].follow(next, forest);
            }
            // The rest ends with its child, or as soon as it goes on.
            _ => self.threads[key].ascend(forest),
        }
        self.put_state(key, state);
    }

    /// Breaks off the node where a thread is. It may take some frames until its own threads have ended.
    fn abort_node(&mut self, key: ThreadKey, moment: &mut Moment<'_, M>) {
        let forest = moment.forest;
        let Some(node) = self.threads[key].node else { return };
        let mut state = self.take_state(key);
        match (&forest.node(node).kind, &mut state) {
            (Kind::Root, State::Root { caller }) => self.threads[key].ascend_to(*caller),
            (_, State::Watch { child: Some(child), .. } | State::While { child: Some(child), .. })
            | (_, State::Claim { child: Some(child), .. })
                if !self.threads[*child].has_ended() =>
            {
                self.abort(*child);
                self.threads[key].pause();
            }
            (_, State::Together { threads, flags, .. }) => {
                self.forget_ended(threads);
                if threads.is_empty() {
                    self.threads[key].ascend(forest);
                } else if !flags.contains(Together::ENDING) {
                    self.end_together(key, threads, flags);
                }
            }
            (Kind::Context(_), _) => {
                // Only what is below the context was broken off, if that was because of the context itself.
                let thread = &self.threads[key];
                let above = thread.parent.and_then(|parent| self.threads.get(parent));
                let all_aborted = above.is_some_and(|parent| parent.status == Status::Aborted);
                let thread = &mut self.threads[key];
                if thread.marks.contains(Marks::CONTEXT_ENDED) && !all_aborted {
                    thread.status = Status::Normal;
                    thread.marks.remove(Marks::CONTEXT_ENDED);
                }
                thread.fail(forest);
            }
            (Kind::Do(task), State::Do(memory)) => {
                let (mind, mut here) = self.at(key, moment);
                let next = mind.abort(task, memory, &mut here);
                self.threads[key].follow(next, forest);
            }
            _ => self.threads[key].ascend(forest),
        }
        self.put_state(key, state);
    }

    /// Forgets a thread. Most often it has ended. If not, all its tasks can clean up first.
    pub(super) fn discard(&mut self, key: ThreadKey, moment: &mut Moment<'_, M>) {
        self.leave_all(key, moment);
        self.remove(key);
    }

    /// Leaves all nodes that a thread is in, and before that those of the threads that it has started.
    fn leave_all(&mut self, key: ThreadKey, moment: &mut Moment<'_, M>) {
        for child in self.threads[key].children.clone() {
            self.leave_all(child, moment);
        }
        while !self.threads[key].frames.is_empty() {
            self.exit(key, moment);
        }
    }

    /// Leaves the last node that a thread has entered.
    fn exit(&mut self, key: ThreadKey, moment: &mut Moment<'_, M>) {
        let Some(frame) = self.threads[key].frames.pop() else { return };
        match frame.state {
            State::Nothing
            | State::Root { .. }
            | State::Child(_)
            | State::Choice(_)
            | State::Repeat { .. }
            | State::Idle(_)
            | State::Await { .. } => {}
            State::Together { threads, .. } => threads.into_iter().for_each(|thread| self.discard(thread, moment)),
            State::Watch { child, .. } | State::While { child, .. } => {
                if let Some(child) = child {
                    self.discard(child, moment);
                }
            }
            State::Claim { resource, child, .. } => {
                self.release(resource, key);
                if let Some(child) = child {
                    self.discard(child, moment);
                }
                self.leave_resource(resource);
            }
            State::Reset(resource) => {
                self.finish_reset(resource, key);
                self.leave_resource(resource);
            }
            State::Reprioritize { resource, previous, .. } => {
                if previous != 0 {
                    self.reprioritize(resource, key, previous);
                }
                self.leave_resource(resource);
            }
            State::Context { memory, outer } => {
                self.leave_task(key, frame.node, memory, moment);
                self.threads[key].context = outer;
            }
            State::Do(memory) => self.leave_task(key, frame.node, memory, moment),
        }
    }

    fn leave_task(&mut self, key: ThreadKey, node: NodeId, memory: M::Memory, moment: &mut Moment<'_, M>) {
        let forest = moment.forest;
        if let Kind::Context(task) | Kind::Do(task) = &forest.node(node).kind {
            let (mind, mut here) = self.at(key, moment);
            mind.exit(task, memory, &mut here);
        }
    }

    fn take_state(&mut self, key: ThreadKey) -> State<M::Memory> {
        self.threads[key].frames.last_mut().map_or(State::Nothing, |frame| mem::take(&mut frame.state))
    }

    fn put_state(&mut self, key: ThreadKey, state: State<M::Memory>) {
        if let Some(frame) = self.threads[key].frames.last_mut() {
            frame.state = state;
        }
    }

    fn update_choice(
        &mut self,
        key: ThreadKey,
        node: NodeId,
        then: Then,
        choice: &mut Choice,
        moment: &mut Moment<'_, M>,
    ) {
        let forest = moment.forest;
        let thread = &mut self.threads[key];
        let failed = thread.status == Status::Failed;
        let is_over = then == Then::TryOthersAtOnce && choice.began.elapsed(moment.clock) > 0.0;
        if then == Then::End || (failed && is_over) {
            thread.ascend(forest);
        } else if failed {
            thread.set_failed(false);
            self.choose_next(key, node, choice, moment);
        } else if then == Then::TryOthersAndRepeat {
            thread.restart(forest);
        } else {
            thread.ascend(forest);
        }
    }

    fn update_watch(&mut self, key: ThreadKey, node: NodeId, state: &mut State<M::Memory>, moment: &mut Moment<'_, M>) {
        let State::Watch { child: Some(child), chosen, interval, timer } = state else { return };
        let child_thread = &self.threads[*child];
        let status = child_thread.status;
        if child_thread.has_ended() {
            match (status, *chosen) {
                (Status::Aborted, Some(chosen)) => {
                    self.send_child(key, *child, chosen, moment);
                    self.add_to_order(*child);
                    *timer = Timer::start(*interval, moment.clock);
                }
                (Status::Aborted, None) | (Status::Failed, _) => self.threads[key].fail(moment.forest),
                (Status::Normal, _) => self.threads[key].ascend(moment.forest),
            }
        } else if timer.is_over(moment.clock) && status != Status::Aborted {
            let first = self.choose(key, node, By::Condition, None, &mut 0, moment);
            if first == *chosen {
                *timer = Timer::start(*interval, moment.clock);
            } else {
                *chosen = first;
                self.abort(*child);
                self.threads[key].pause();
            }
        }
    }

    fn update_while(
        &mut self,
        key: ThreadKey,
        node: NodeId,
        child: Option<ThreadKey>,
        asked: &mut TimeStamp,
        moment: &mut Moment<'_, M>,
    ) {
        let Some(child) = child else { return };
        let child_thread = &self.threads[child];
        if child_thread.has_ended() {
            match child_thread.status {
                Status::Normal => self.threads[key].ascend(moment.forest),
                Status::Failed | Status::Aborted => self.threads[key].fail(moment.forest),
            }
            return;
        }
        if !self.has_value(key, node, moment) {
            self.abort(child);
            self.threads[key].pause();
        }
        *asked = TimeStamp::now(moment.clock);
    }

    /// Goes on when one of the node's threads has ended.
    fn update_together(
        &mut self,
        key: ThreadKey,
        threads: &mut Vec<ThreadKey>,
        flags: &mut Together,
        moment: &Moment<'_, M>,
    ) {
        if self.forget_ended(threads) {
            self.threads[key].set_failed(true);
        }
        if threads.is_empty() {
            self.threads[key].ascend(moment.forest);
            return;
        }
        let is_enough = self.threads[key].status == Status::Failed || !flags.contains(Together::WAIT_FOR_ALL);
        if is_enough && !flags.contains(Together::ENDING) {
            self.end_together(key, threads, flags);
        } else {
            self.threads[key].pause();
        }
    }

    /// Forgets threads that have ended. Says whether one of them failed.
    fn forget_ended(&mut self, threads: &mut Vec<ThreadKey>) -> bool {
        let mut has_failure = false;
        threads.retain(|&thread| {
            let has_ended = self.threads[thread].has_ended();
            if has_ended {
                has_failure |= self.threads[thread].status == Status::Failed;
                self.remove(thread);
            }
            !has_ended
        });
        has_failure
    }

    /// Breaks off the threads of a node, and waits for them.
    fn end_together(&mut self, key: ThreadKey, threads: &[ThreadKey], flags: &mut Together) {
        flags.insert(Together::ENDING);
        threads.iter().rev().for_each(|&thread| self.abort(thread));
        self.threads[key].pause();
    }

    fn update_repeat(&mut self, key: ThreadKey, after: After, pause: f32, timer: &mut Timer, moment: &Moment<'_, M>) {
        let forest = moment.forest;
        let thread = &mut self.threads[key];
        if timer.is_started() {
            if timer.is_over(moment.clock) {
                *timer = Timer::STOPPED;
                thread.descend(0, forest);
            }
            return;
        }
        if !repeats(after, thread.status) {
            thread.ascend(forest);
            return;
        }
        thread.set_failed(false);
        if pause > 0.0 {
            *timer = Timer::start(pause, moment.clock);
        } else {
            thread.descend(0, forest);
        }
    }

    fn update_await(&mut self, key: ThreadKey, after: After, waiting: &mut bool, moment: &mut Moment<'_, M>) {
        let forest = moment.forest;
        let (_, here) = self.at(key, moment);
        let is_after_child = here.is_after_child();
        let thread = &mut self.threads[key];
        if !is_after_child {
            thread.descend(0, forest);
        } else if repeats(after, thread.status) {
            thread.set_failed(false);
            *waiting = true;
            thread.pause();
        } else {
            thread.ascend(forest);
        }
    }

    fn update_claim(
        &mut self,
        key: ThreadKey,
        resource: Name,
        manner: &mut Claiming,
        child: &mut Option<ThreadKey>,
        moment: &mut Moment<'_, M>,
    ) {
        let Some(running) = *child else {
            let started = self.add_child(key, 0, true, moment);
            *child = Some(started);
            self.own(resource, started);
            manner.insert(Claiming::ACTIVE);
            self.threads[key].pause();
            return;
        };
        match self.threads[running].status {
            Status::Aborted => {
                self.clear_owner(resource, Some(running));
                self.discard(running, moment);
                *child = None;
                manner.remove(Claiming::ACTIVE);
                if manner.intersects(Claiming::INTERRUPT | Claiming::ONCE) {
                    self.threads[key].fail(moment.forest);
                } else {
                    self.threads[key].pause();
                }
            }
            Status::Failed => self.threads[key].fail(moment.forest),
            Status::Normal => self.threads[key].ascend(moment.forest),
        }
    }
}

/// Whether a node begins again after its child has ended.
fn repeats(after: After, status: Status) -> bool {
    after.contains(if status == Status::Failed { After::FAILURE } else { After::SUCCESS })
}
