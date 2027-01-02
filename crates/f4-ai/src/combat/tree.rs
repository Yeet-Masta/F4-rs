//! How somebody who fights chooses what to do next: by walking through trees.
//!
//! A [`Forest`] has all trees, and never changes. A [`Machine`] is where one fighter is in them, and a [`Mind`] is what
//! the fighter knows and can do. So the machine decides *when* something is done, and the mind *what* that is.
//!
//! # How a tree is walked
//!
//! A [thread](Thread) stands at one node and remembers all nodes above it. In each frame it goes on until a node wants
//! to stay where it is. A node goes down to a child, or ends, and then the thread goes back up to the node above, which
//! sees whether that [failed](Status). Nodes that do several things at the same time start a thread for each, and wait.
//! These are not threads of the processor: one after the other runs, always in the same order.
//!
//! # How something is broken off
//!
//! A thread that is [broken off](Machine::abort_at) goes up node by node, and each can clean up. It is the same way
//! when a node above chooses another child, when somebody more important needs a [resource](Machine::priority_of), and
//! when the whole fight ends. A [context](Kind::Context) that no longer holds breaks off only what is below it, and
//! the node above it goes on as after a failure.
//!
//! An interrupted thread keeps its place instead. It goes on when whoever interrupted it has ended.

mod choose;
mod forest;
mod node;
pub mod outline;
mod resource;
mod save;
mod steps;
#[cfg(test)]
mod tests;
mod thread;

use f4_core::{name::Name, random::Random};
use f4_formats::Result;
use f4_save::{Reader, Writer};
use f4_world::time::Clock;
use slotmap::SlotMap;

pub use self::{
    forest::{Forest, Mistake, NodeId, Placed},
    node::{After, By, Claiming, Kind, Node, Number, Priority, Test, Then, Together, Value},
    thread::{Status, Thread, ThreadKey},
};
use self::{resource::Resource, thread::State};

/// Gives meaning to the tasks and questions of trees: what somebody knows, and can do.
///
/// Whatever it wants from others, such as to fire a weapon, it keeps as a request for its owner. Nothing may come back
/// to the [`Machine`] before it has finished its step.
pub trait Mind: Sized {
    /// What a node does that the tree does not know how to do.
    type Task;
    /// What the tree wants to know.
    type Question;
    /// What a task or a context remembers from its start to its end.
    type Memory;
    /// Something that happened to the fighter.
    type Event;

    /// Answers yes or no.
    fn test(&mut self, question: &Self::Question, here: &mut Here<'_, Self>) -> bool;

    /// Answers with a whole number.
    fn choice(&mut self, question: &Self::Question, here: &mut Here<'_, Self>) -> u32;

    /// Answers with a number.
    fn amount(&mut self, question: &Self::Question, here: &mut Here<'_, Self>) -> f32;

    /// Starts a task.
    fn enter(&mut self, task: &Self::Task, here: &mut Here<'_, Self>) -> (Self::Memory, Next);

    /// Goes on with a task: right after its start, when a child of it has ended, and then in each frame.
    fn update(&mut self, task: &Self::Task, memory: &mut Self::Memory, here: &mut Here<'_, Self>) -> Next;

    /// Breaks a task off. It may stay for some more frames to finish what it does.
    fn abort(&mut self, _task: &Self::Task, _memory: &mut Self::Memory, _here: &mut Here<'_, Self>) -> Next {
        Next::Ascend
    }

    /// Cleans up after a task or a context, however it ended.
    fn exit(&mut self, _task: &Self::Task, _memory: Self::Memory, _here: &mut Here<'_, Self>) {}

    /// Starts a context. [`Here::context`] still is the one around it.
    fn enter_context(&mut self, task: &Self::Task, here: &mut Here<'_, Self>) -> (Self::Memory, Holds);

    /// Brings a context up to date: right after its start, and then in each frame before the first thread below it
    /// runs.
    fn update_context(&mut self, _task: &Self::Task, _memory: &mut Self::Memory, _here: &mut Here<'_, Self>) -> Holds {
        Holds::Still
    }

    /// Tells a task or a context that goes on what has happened.
    fn hear(
        &mut self,
        _task: &Self::Task,
        _memory: &mut Self::Memory,
        _event: &Self::Event,
        _here: &mut Here<'_, Self>,
    ) {
    }

    /// Whether an event is the one that a [waiting node](Kind::Await) waits for.
    fn is_awaited(&mut self, _task: &Self::Task, _event: &Self::Event, _here: &mut Here<'_, Self>) -> bool {
        false
    }

    /// Another tree than the usual one of that name, if this fighter has one.
    fn own_tree(&self, _name: Name) -> Option<NodeId> {
        None
    }

    /// Writes what a task or a context remembers.
    fn save(&self, task: &Self::Task, memory: &Self::Memory, clock: Clock, writer: &mut Writer<'_>);

    /// Reads what [`save`](Self::save) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load(&mut self, task: &Self::Task, reader: &mut Reader<'_>, here: &mut Here<'_, Self>) -> Result<Self::Memory>;
}

/// What a task wants to happen next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// It goes on in the next frame.
    Stay,
    /// It goes on when somebody [wakes](Here::resume) its thread, or when it is broken off.
    Pause,
    /// Its first child runs, and then it goes on.
    Descend,
    /// It ends. That counts as a failure if its child failed.
    Ascend,
    /// It ends well, even if its child failed.
    Succeed,
    /// It fails.
    Fail,
    /// It starts from the beginning in the next frame.
    Restart,
}

/// Whether what a context is about is still there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holds {
    /// The tasks below can go on.
    Still,
    /// Everything below is broken off.
    NoLonger,
}

/// What a [`Machine`] needs from outside for each step.
#[derive(Debug)]
pub struct Moment<'a, M: Mind> {
    /// All trees.
    pub forest: &'a Forest<M::Task, M::Question>,
    /// What time it is.
    pub clock: Clock,
    /// The dice.
    pub random: &'a mut Random,
    /// What the fighter knows and can do.
    pub mind: &'a mut M,
}

/// Where a task runs, or a question is asked.
pub struct Here<'a, M: Mind> {
    machine: &'a mut Machine<M>,
    thread: ThreadKey,
    forest: &'a Forest<M::Task, M::Question>,
    /// What time it is.
    pub clock: Clock,
    /// The dice.
    pub random: &'a mut Random,
}

/// Where somebody who fights is in the trees.
pub struct Machine<M: Mind> {
    threads: SlotMap<ThreadKey, Thread<M>>,
    /// The thread that all others come from.
    main: Option<ThreadKey>,
    /// All threads that have not ended, in the order in which they run in a frame.
    order: Vec<ThreadKey>,
    /// The threads that are yet to run in this frame, the next one last.
    queue: Vec<ThreadKey>,
    /// The one that runs now.
    current: Option<ThreadKey>,
    resources: Vec<Resource>,
    /// What saves will call the next thread.
    next_number: u32,
    /// How many nodes were entered so far.
    entered: u64,
}

impl<M: Mind> Default for Machine<M> {
    fn default() -> Self {
        Self {
            threads: SlotMap::with_key(),
            main: None,
            order: Vec::new(),
            queue: Vec::new(),
            current: None,
            resources: Vec::new(),
            next_number: 0,
            entered: 0,
        }
    }
}

impl<M: Mind> Machine<M> {
    /// Breaks off whatever goes on, and goes to the top of a tree. The first node is entered with the next
    /// [`update`](Self::update).
    pub fn start(&mut self, root: NodeId, moment: &mut Moment<'_, M>) {
        self.stop(moment);
        let main = self.add_thread_below(None);
        self.threads[main].descend_to(Some(root));
        self.main = Some(main);
        self.order.push(main);
    }

    /// Lets a frame pass. Begins again at the top if everything has ended.
    pub fn update(&mut self, moment: &mut Moment<'_, M>) {
        // Who was woken between two frames runs in its turn, and only once.
        self.queue.clear();
        self.queue.extend(self.order.iter().rev());
        self.run_queue(moment);
        if let Some(main) = self.main.and_then(|main| self.threads.get(main))
            && main.node.is_none()
            && let Some(root) = main.previous
        {
            self.start(root, moment);
        }
    }

    /// Breaks off whatever goes on, and lets all of it clean up at once.
    pub fn stop(&mut self, moment: &mut Moment<'_, M>) {
        let Some(main) = self.main.take() else { return };
        if self.threads[main].node.is_some() {
            self.queue.push(main);
            self.abort(main);
            self.run_queue(moment);
        }
        // Tasks may want to finish something first, and for that there is no time.
        self.discard(main, moment);
        self.queue.clear();
    }

    /// Breaks off every thread that is at a node or below it, for example because its tree is replaced. They clean up
    /// with the next [`update`](Self::update).
    pub fn abort_at(&mut self, node: NodeId) {
        let Some(main) = self.main else { return };
        let mut found = Vec::new();
        self.find_at(main, node, &mut found);
        found.into_iter().for_each(|thread| self.abort(thread));
    }

    /// Collects the topmost threads that are at a node or below it.
    fn find_at(&self, key: ThreadKey, node: NodeId, found: &mut Vec<ThreadKey>) {
        let thread = &self.threads[key];
        if thread.frames.iter().any(|frame| frame.node == node) {
            found.push(key);
        } else {
            thread.children.iter().for_each(|&child| self.find_at(child, node, found));
        }
    }

    /// Tells everything that goes on what has happened, in the order in which it began.
    pub fn tell(&mut self, event: &M::Event, moment: &mut Moment<'_, M>) {
        let mut listeners = Vec::new();
        for (key, thread) in &self.threads {
            listeners.extend(thread.frames.iter().enumerate().map(|(depth, frame)| (frame.entered, key, depth)));
        }
        listeners.sort_unstable();
        for (entered, key, depth) in listeners {
            // What was told before may have ended it.
            let frame = self.threads.get(key).and_then(|thread| thread.frames.get(depth));
            if frame.is_some_and(|frame| frame.entered == entered) {
                let outer = self.current.replace(key);
                self.tell_frame(key, depth, event, moment);
                self.current = outer;
            }
        }
    }

    fn tell_frame(&mut self, key: ThreadKey, depth: usize, event: &M::Event, moment: &mut Moment<'_, M>) {
        let frame = &mut self.threads[key].frames[depth];
        match &moment.forest.node(frame.node).kind {
            Kind::Await(task) if matches!(frame.state, State::Await { waiting: true, .. }) => {
                let (mind, mut here) = self.at(key, moment);
                if mind.is_awaited(task, event, &mut here) {
                    if let State::Await { waiting, .. } = &mut self.threads[key].frames[depth].state {
                        *waiting = false;
                    }
                    self.resume(key);
                }
            }
            Kind::Do(task) | Kind::Context(task) => {
                let mut state = std::mem::take(&mut frame.state);
                if let State::Do(memory) | State::Context { memory, .. } = &mut state {
                    let (mind, mut here) = self.at(key, moment);
                    mind.hear(task, memory, event, &mut here);
                }
                self.threads[key].frames[depth].state = state;
            }
            _ => {}
        }
    }

    /// Splits a moment into the mind and the place where it is asked something.
    fn at<'a>(&'a mut self, thread: ThreadKey, moment: &'a mut Moment<'_, M>) -> (&'a mut M, Here<'a, M>) {
        let here =
            Here { machine: self, thread, forest: moment.forest, clock: moment.clock, random: &mut *moment.random };
        (&mut *moment.mind, here)
    }

    /// All threads, in the order in which they run.
    pub fn threads(&self) -> impl Iterator<Item = &Thread<M>> {
        self.order.iter().filter_map(|&key| self.threads.get(key))
    }
}

impl<M: Mind> Here<'_, M> {
    /// The node that the thread is at.
    pub fn node(&self) -> Option<&Placed<M::Task, M::Question>> {
        self.machine.threads[self.thread].node.map(|node| self.forest.node(node))
    }

    /// The node where the first thread began that the node here has started, such as the child that a
    /// [watching node](Kind::Watch) has chosen.
    pub fn running_child(&self) -> Option<&Placed<M::Task, M::Question>> {
        let first = self.machine.threads[self.thread].children.first()?;
        let frame = self.machine.threads.get(*first)?.frames.first()?;
        Some(self.forest.node(frame.node))
    }

    /// What the nearest [context](Kind::Context) above remembers.
    pub fn context(&mut self) -> Option<&mut M::Memory> {
        let context = self.machine.threads[self.thread].context?;
        match &mut self.machine.threads.get_mut(context.thread)?.frames.get_mut(context.depth)?.state {
            State::Context { memory, .. } => Some(memory),
            _ => None,
        }
    }

    /// Which of several threads that were started at the same time this is, from 0. Only the main one has no place.
    pub fn place(&self) -> Option<usize> {
        let parent = self.machine.threads[self.thread].parent?;
        self.machine.threads[parent].children.iter().position(|&child| child == self.thread)
    }

    /// Whether the task that runs now has just been started, by the node above it.
    pub fn is_first_update(&self) -> bool {
        let thread = &self.machine.threads[self.thread];
        thread.node.is_some_and(|node| self.forest.node(node).parent == thread.previous)
    }

    /// Whether the task that runs now goes on because its child has ended.
    pub fn is_after_child(&self) -> bool {
        let thread = &self.machine.threads[self.thread];
        thread.node.is_some() && thread.previous.is_some_and(|child| self.forest.node(child).parent == thread.node)
    }

    /// Whether the last child failed, or the thread is being broken off.
    pub fn status(&self) -> Status {
        self.machine.threads[self.thread].status
    }

    /// Lets it not matter any more that the last child failed.
    pub fn forget_failure(&mut self) {
        self.machine.threads[self.thread].set_failed(false);
    }

    /// Breaks the whole thread off. It begins to go up after this step.
    pub fn abort(&mut self) {
        self.machine.abort(self.thread);
    }

    /// Lets the thread stay where it is until somebody [wakes](Self::resume) it, as [`Next::Pause`] does. Contexts need
    /// this, as they only say whether they hold.
    pub fn pause(&mut self) {
        self.machine.threads[self.thread].pause();
    }

    /// Lets the thread go on that a task has [paused](Next::Pause).
    pub fn resume(&mut self) {
        self.machine.resume(self.thread);
    }

    /// The importance of what has a resource, or wants it. 0 if nobody does.
    pub fn priority_of(&self, resource: Name) -> u32 {
        self.machine.priority_of(resource)
    }

    /// Takes a resource away from everybody else, whoever it is, until [`give_back`](Self::give_back). Says whether
    /// that worked: two cannot do that at the same time.
    pub fn seize(&mut self, resource: Name) -> bool {
        self.machine.seize(resource, self.thread)
    }

    /// Ends what [`seize`](Self::seize) did.
    pub fn give_back(&mut self, resource: Name) {
        self.machine.give_back(resource, self.thread);
    }
}
