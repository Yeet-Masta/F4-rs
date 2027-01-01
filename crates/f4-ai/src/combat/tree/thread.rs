//! Where one thread is, and what its nodes remember.

use bitflags::bitflags;
use f4_core::name::Name;
use f4_world::time::{TimeStamp, Timer};
use slotmap::new_key_type;

use super::{Forest, Machine, Mind, Next, NodeId, node::After, node::Claiming, node::Together};

new_key_type! {
    /// A [`Thread`] of a [`Machine`].
    pub struct ThreadKey;
}

/// How the last child of a node has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Well, or it has not ended.
    Normal,
    /// It did not work.
    Failed,
    /// The thread is being broken off, and goes up to its start.
    Aborted,
}

/// Which way a thread goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Course {
    /// It has left a node, and goes to the one above.
    Ascending,
    /// It is at a node.
    Updating,
    /// It is about to enter a node.
    Descending,
    /// It has left a node, and is about to enter it again.
    Restarting,
}

bitflags! {
    /// What else is known about a thread. The values are those of saves.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct Marks: u32 {
        /// A node waits for something, such as the end of other threads.
        const PAUSED = 1;
        /// Somebody more important has interrupted it.
        const SUSPENDED = 2;
        /// Its context is up to date in this frame.
        const CONTEXT_UPDATED = 4;
        /// Its context no longer holds.
        const CONTEXT_ENDED = 8;
    }
}

/// A context, by the thread that it is in and its place there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ContextPlace {
    pub(super) thread: ThreadKey,
    pub(super) depth: usize,
}

/// A walk through the trees, from the node where it began to the one where it is.
pub struct Thread<M: Mind> {
    /// What saves call it.
    pub(super) number: u32,
    pub(super) status: Status,
    pub(super) course: Course,
    pub(super) marks: Marks,
    /// Where it is, or goes. Nowhere if it has ended.
    pub(super) node: Option<NodeId>,
    /// Where it was before.
    pub(super) previous: Option<NodeId>,
    /// All nodes that it is in, the topmost first.
    pub(super) frames: Vec<Frame<M>>,
    /// The nearest context above, which can be in a thread above.
    pub(super) context: Option<ContextPlace>,
    /// The thread that started it.
    pub(super) parent: Option<ThreadKey>,
    pub(super) children: Vec<ThreadKey>,
}

/// A node that a thread is in.
pub(super) struct Frame<M: Mind> {
    pub(super) node: NodeId,
    pub(super) state: State<M::Memory>,
    /// How many nodes the machine had entered before, counted from 1.
    pub(super) entered: u64,
}

/// What a node remembers while a thread is in it.
#[derive(Debug, Default)]
pub(super) enum State<T> {
    /// Nothing, or a step is working with it.
    #[default]
    Nothing,
    Root {
        /// The node that called the tree.
        caller: Option<NodeId>,
    },
    /// The child that runs, for nodes that go through them in order.
    Child(Option<usize>),
    Choice(Choice),
    /// Threads that run at the same time.
    Together {
        threads: Vec<ThreadKey>,
        flags: Together,
        /// How many times each child was started, if the node starts them more than once.
        count: Option<u32>,
    },
    Watch {
        child: Option<ThreadKey>,
        chosen: Option<usize>,
        interval: f32,
        timer: Timer,
    },
    While {
        child: Option<ThreadKey>,
        /// When it was last asked whether it goes on.
        asked: TimeStamp,
    },
    Repeat {
        after: After,
        pause: f32,
        timer: Timer,
    },
    Idle(Timer),
    Await {
        after: After,
        waiting: bool,
    },
    Claim {
        resource: Name,
        priority: u32,
        manner: Claiming,
        child: Option<ThreadKey>,
    },
    Reset(Name),
    Reprioritize {
        resource: Name,
        priority: u32,
        /// 0 if the thread did not have the resource.
        previous: u32,
    },
    Context {
        memory: T,
        /// The context around it.
        outer: Option<ContextPlace>,
    },
    Do(T),
}

/// What a node remembers that chooses one child of several.
#[derive(Clone, Copy, Debug)]
pub(super) struct Choice {
    pub(super) chosen: Option<usize>,
    /// The children that the dice have chosen so far, as bits.
    pub(super) used: u32,
    /// When the node began.
    pub(super) began: TimeStamp,
}

impl<M: Mind> Thread<M> {
    /// Whether it has left the node where it began.
    pub fn has_ended(&self) -> bool {
        self.node.is_none()
    }

    /// The nodes that it is in, the topmost first.
    pub fn path(&self) -> impl Iterator<Item = NodeId> {
        self.frames.iter().map(|frame| frame.node)
    }

    /// Ends the node where it is, and goes to the one above.
    pub(super) fn ascend(&mut self, forest: &Forest<M::Task, M::Question>) {
        if let Some(node) = self.node {
            self.ascend_to(forest.node(node).parent);
        }
    }

    /// Ends the node where it is, and goes to another one, or nowhere.
    pub(super) fn ascend_to(&mut self, node: Option<NodeId>) {
        self.previous = self.node;
        self.node = node;
        self.course = Course::Ascending;
    }

    /// Goes to a child of the node where it is.
    pub(super) fn descend(&mut self, child: usize, forest: &Forest<M::Task, M::Question>) {
        if let Some(node) = self.node {
            self.descend_to(forest.node(node).children.get(child).copied());
        }
    }

    /// Goes to another node from the one where it is.
    pub(super) fn descend_to(&mut self, node: Option<NodeId>) {
        self.previous = self.node;
        self.node = node;
        self.course = Course::Descending;
    }

    /// Ends the node where it is, and then enters it again.
    pub(super) fn restart(&mut self, forest: &Forest<M::Task, M::Question>) {
        self.ascend(forest);
        self.course = Course::Restarting;
    }

    /// Notes whether something failed. Being broken off counts more.
    pub(super) fn set_failed(&mut self, failed: bool) {
        if self.status != Status::Aborted {
            self.status = if failed { Status::Failed } else { Status::Normal };
        }
    }

    /// Ends the node where it is as a failure.
    pub(super) fn fail(&mut self, forest: &Forest<M::Task, M::Question>) {
        self.set_failed(true);
        self.ascend(forest);
    }

    pub(super) fn pause(&mut self) {
        self.marks.insert(Marks::PAUSED);
    }

    /// Does what a task wants.
    pub(super) fn follow(&mut self, next: Next, forest: &Forest<M::Task, M::Question>) {
        match next {
            Next::Stay => {}
            Next::Pause => self.pause(),
            Next::Descend => self.descend(0, forest),
            Next::Ascend => self.ascend(forest),
            Next::Succeed => {
                self.set_failed(false);
                self.ascend(forest);
            }
            Next::Fail => self.fail(forest),
            Next::Restart => self.restart(forest),
        }
    }
}

impl<M: Mind> Machine<M> {
    /// Makes a thread that is nowhere yet.
    pub(super) fn add_thread_below(&mut self, parent: Option<ThreadKey>) -> ThreadKey {
        let number = self.next_number;
        self.next_number = number.wrapping_add(1);
        let key = self.threads.insert(Thread {
            number,
            status: Status::Normal,
            course: Course::Ascending,
            marks: Marks::empty(),
            node: None,
            previous: None,
            frames: Vec::new(),
            context: parent.and_then(|parent| self.threads[parent].context),
            parent,
            children: Vec::new(),
        });
        if let Some(parent) = parent {
            self.threads[parent].children.push(key);
        }
        key
    }

    /// Forgets a thread, and all that it has started.
    pub(super) fn remove(&mut self, key: ThreadKey) {
        let Some(thread) = self.threads.remove(key) else { return };
        if let Some(parent) = thread.parent.and_then(|parent| self.threads.get_mut(parent)) {
            parent.children.retain(|&child| child != key);
        }
        self.order.retain(|&other| other != key);
        thread.children.into_iter().for_each(|child| self.remove(child));
    }

    /// Lets a new thread run right after the one that runs now, in this frame and in the others.
    pub(super) fn add_to_order(&mut self, thread: ThreadKey) {
        self.add_all_to_order(&[thread]);
    }

    /// Lets new threads run right after the one that runs now, in this frame and in the others.
    pub(super) fn add_all_to_order(&mut self, threads: &[ThreadKey]) {
        let current = self.order.iter().position(|&key| Some(key) == self.current);
        let place = current.map_or(self.order.len(), |place| place + 1);
        self.order.splice(place..place, threads.iter().copied());
        threads.iter().rev().for_each(|&thread| self.enqueue(thread));
    }

    /// Lets a thread run as the next one in this frame, if a frame is going on.
    fn enqueue(&mut self, thread: ThreadKey) {
        if self.current.is_some() {
            if let Some(place) = self.queue.iter().position(|&other| other == thread) {
                self.queue.remove(place);
            }
            self.queue.push(thread);
        }
    }

    /// Lets a thread go on that waits for something.
    pub(super) fn resume(&mut self, key: ThreadKey) {
        let Some(thread) = self.threads.get_mut(key) else { return };
        if thread.marks.contains(Marks::PAUSED) || self.current != Some(key) {
            thread.marks.remove(Marks::PAUSED);
            if !thread.marks.contains(Marks::SUSPENDED) {
                self.enqueue(key);
            }
        }
    }

    /// Breaks off a thread, and all that it has started.
    pub(super) fn abort(&mut self, key: ThreadKey) {
        if self.threads.get(key).is_some_and(|thread| thread.status != Status::Aborted) {
            self.mark_aborted(key);
        }
        self.resume(key);
    }

    fn mark_aborted(&mut self, key: ThreadKey) {
        let thread = &mut self.threads[key];
        thread.status = Status::Aborted;
        thread.children.clone().into_iter().for_each(|child| self.mark_aborted(child));
    }

    /// Interrupts a thread, and all that it has started.
    pub(super) fn suspend(&mut self, key: ThreadKey) {
        let Some(thread) = self.threads.get_mut(key) else { return };
        thread.marks.insert(Marks::SUSPENDED);
        thread.children.clone().into_iter().for_each(|child| self.suspend(child));
    }

    /// Lets a thread go on that was interrupted, with all that it has started, unless the one above is interrupted too.
    pub(super) fn end_suspension(&mut self, key: ThreadKey) {
        let Some(thread) = self.threads.get(key) else { return };
        let above = thread.parent.and_then(|parent| self.threads.get(parent));
        if above.is_some_and(|parent| parent.marks.contains(Marks::SUSPENDED)) {
            return;
        }
        let thread = &mut self.threads[key];
        thread.marks.remove(Marks::SUSPENDED);
        let is_paused = thread.marks.contains(Marks::PAUSED);
        thread.children.clone().into_iter().for_each(|child| self.end_suspension(child));
        if !is_paused {
            self.enqueue(key);
        }
    }

    /// Whether a thread was started by another one, or by one that that one started.
    pub(super) fn is_below(&self, key: ThreadKey, other: ThreadKey) -> bool {
        let parent = |&key: &ThreadKey| self.threads.get(key).and_then(|thread| thread.parent);
        std::iter::successors(parent(&key), parent).any(|above| above == other)
    }

    /// Whether two threads are the same, or one is [below](Self::is_below) the other.
    pub(super) fn are_related(&self, a: ThreadKey, b: ThreadKey) -> bool {
        a == b || self.is_below(a, b) || self.is_below(b, a)
    }
}
