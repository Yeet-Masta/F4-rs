//! Which idle somebody plays.
//!
//! Nearly everything that people and creatures do with their bodies is an idle: a jump, a shot, sitting down. Each behavior
//! graph has a tree of them for each action, and each idle in it has conditions. [`IdleTrees::choose`] goes down the tree
//! as far as conditions are true. What it finds names the event that the [`graph`](crate::graph) gets.
//!
//! [`interactions`] finds all idles that could be used with something, such as the ways into a chair, [`files`] says where
//! these lead, and [`waiting`] has what comes after an idle that is one of several steps. Which file an idle plays if its
//! name has a `*` is a question for [`library::idles`](crate::library::idles).
//!
//! Nothing here knows what conditions ask: whoever calls says whether those of an idle are true.

pub mod extra;
pub mod files;
pub mod interactions;
pub mod waiting;

mod choice;

use std::{
    collections::{HashMap, HashSet},
    hash::Hash,
};

use bitflags::bitflags;
use f4_core::name::Name;

pub use self::choice::{Sequence, Wish};

bitflags! {
    /// How an idle is chosen.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct IdleFlags: u8 {
        /// It is in no tree, and never chosen for an action.
        const LOOSE = 1 << 0;
        /// Those below it are steps, which are played one after the other.
        const SEQUENCE = 1 << 1;
        /// If nothing below it fits, nothing else is tried in this tree, although it has no event.
        const BLOCKS = 1 << 3;
    }
}

/// What an idle is below.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Parent<I, A> {
    /// It is the first one of the tree for an action.
    Action(A),
    /// Another idle.
    Idle(I),
}

/// An idle, as its record says. `I` is an idle, `A` an action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Idle<I, A> {
    /// The behavior graph that it is for. Only that of the first one in a tree counts.
    pub graph: Option<Name>,
    /// The event that begins it. Without one, it only holds those below it together.
    pub event: Option<Name>,
    /// The file of the animation, if the graph does not know it. It can have parts that somebody replaces.
    pub animation: Option<String>,
    /// What it is below.
    pub parent: Option<Parent<I, A>>,
    /// The one that is tried before it, below the same parent.
    pub previous: Option<I>,
    /// How it is chosen.
    pub flags: IdleFlags,
    /// Whether a plugin has taken it away.
    pub is_deleted: bool,
}

#[derive(Clone, Debug)]
struct Node<I, A> {
    idle: Idle<I, A>,
    /// Those below it, in the order in which they are tried.
    children: Vec<I>,
    /// Whether there is a gap in front of the last one. It came after all others, and what it names was not there yet.
    has_gap: bool,
}

/// The trees of idles of all behavior graphs.
#[derive(Clone, Debug)]
pub struct IdleTrees<I, A> {
    idles: HashMap<I, Node<I, A>>,
    /// The first idle of each tree, by the graph and the action.
    roots: HashMap<(Name, A), I>,
}

impl<I: Copy + Eq + Hash, A: Copy + Eq + Hash> IdleTrees<I, A> {
    /// Makes the trees of idles in the order in which plugins have them. One that comes again replaces the one before.
    ///
    /// For each action of a graph, the last idle that is read for it counts. It stays there, also if a later plugin moves
    /// it somewhere else.
    pub fn new(idles: impl IntoIterator<Item = (I, Idle<I, A>)>) -> Self {
        let mut trees = Self { idles: HashMap::new(), roots: HashMap::new() };
        let mut read = Vec::new();
        for (id, idle) in idles {
            read.push(id);
            if let (Some(Parent::Action(action)), Some(graph)) = (idle.parent, idle.graph) {
                trees.roots.insert((graph, action), id);
            }
            trees.idles.insert(id, Node { idle, children: Vec::new(), has_gap: false });
        }
        let order = order_of_hanging(read);
        for &id in &order {
            trees.cut_circle(id);
        }
        for id in order {
            trees.hang(id);
        }
        trees
    }

    /// What the record of an idle says.
    pub fn idle(&self, id: I) -> Option<&Idle<I, A>> {
        self.idles.get(&id).map(|node| &node.idle)
    }

    /// The idles below another one, in the order in which they are tried.
    pub fn below(&self, id: I) -> &[I] {
        self.idles.get(&id).map_or(&[], |node| &node.children)
    }

    /// The first idle of the tree that a graph has for an action.
    pub fn root(&self, graph: Name, action: A) -> Option<I> {
        self.roots.get(&(graph, action)).copied()
    }

    /// The steps of an idle. Nothing stands for a gap, which the original has before some last ones: steps end there.
    fn steps(&self, id: I) -> impl ExactSizeIterator<Item = Option<I>> {
        let (children, gap) = self.idles.get(&id).map_or((&[][..], false), |node| (&node.children[..], node.has_gap));
        let last = children.len().saturating_sub(1);
        (0..children.len() + usize::from(gap)).map(move |index| match index {
            _ if !gap || index < last => children.get(index).copied(),
            _ if index == last => None,
            _ => children.last().copied(),
        })
    }

    fn parent(&self, id: I) -> Option<I> {
        match self.idle(id)?.parent? {
            Parent::Idle(parent) => self.idles.contains_key(&parent).then_some(parent),
            Parent::Action(_) => None,
        }
    }

    /// Takes an idle out of its place if it is below itself. The original would go around for ever.
    fn cut_circle(&mut self, id: I) {
        let above = std::iter::successors(self.parent(id), |&above| self.parent(above));
        if above.take(self.idles.len()).any(|above| above == id)
            && let Some(node) = self.idles.get_mut(&id)
        {
            node.idle.parent = None;
        }
    }

    /// Puts an idle below its parent: behind the one that it names, at the start if it names none, and at the end if the
    /// one that it names is not there yet.
    fn hang(&mut self, id: I) {
        let Some(Idle { previous, flags, is_deleted, .. }) = self.idle(id) else { return };
        if flags.contains(IdleFlags::LOOSE) {
            return;
        }
        let (previous, is_deleted) = (previous.filter(|previous| self.idles.contains_key(previous)), *is_deleted);
        let Some(parent) = self.parent(id) else { return };
        let mut children =
            self.idles.get_mut(&parent).map(|node| std::mem::take(&mut node.children)).unwrap_or_default();
        let place = match previous {
            _ if is_deleted => None,
            None => Some(0),
            Some(previous) => children.iter().position(|&child| child == previous).map(|place| place + 1),
        };
        children.insert(place.unwrap_or(children.len()), id);
        let has_moved = self.pull_followers(&mut children, id);
        if let Some(node) = self.idles.get_mut(&parent) {
            node.children = children;
            node.has_gap = place.is_none() && !has_moved;
        }
    }

    /// Moves the one that follows an idle behind it, then the one that follows that, until one is in its place already.
    /// Returns whether any was moved.
    fn pull_followers(&self, children: &mut Vec<I>, id: I) -> bool {
        let mut before = id;
        // The original never ends if they follow each other in a circle.
        for _ in 0..children.len() {
            let follows =
                |&child: &I| child != before && self.idle(child).is_some_and(|idle| idle.previous == Some(before));
            let Some(place) = children.iter().position(|&child| child == before) else { break };
            let Some(next) = children.iter().position(follows) else { break };
            if next == place + 1 {
                break;
            }
            let follower = children.remove(next);
            children.insert(if next < place { place } else { place + 1 }, follower);
            before = follower;
        }
        before != id
    }
}

/// The order in which the original puts idles into their trees. It matters for those that name no idle before them, or one
/// that comes later.
///
/// It takes each one out of its list when it is done, and puts the last one of the list into the gap.
fn order_of_hanging<I: Copy + Eq + Hash>(mut waiting: Vec<I>) -> Vec<I> {
    let mut seen = HashSet::new();
    let mut index = 0;
    while let Some(&id) = waiting.get(index) {
        // One that several plugins have is there several times.
        if seen.insert(id) {
            index += 1;
        } else {
            waiting.swap_remove(index);
        }
    }
    if let Some(others) = waiting.get_mut(1..) {
        others.reverse();
    }
    waiting
}

#[cfg(test)]
mod tests;
