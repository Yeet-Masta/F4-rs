//! Questions about the trees of idles that plugins ask.

use std::{collections::HashSet, hash::Hash};

use f4_core::name::Name;

use super::{Idle, IdleFlags, IdleTrees};

impl<I: Copy + Eq + Hash, A: Copy + Eq + Hash> IdleTrees<I, A> {
    /// Whether an idle is the first one of some tree of a graph.
    pub fn is_root(&self, graph: Name, id: I) -> bool {
        self.roots.iter().any(|(&(other, _), &root)| other == graph && root == id)
    }

    /// The actions whose trees in a graph begin with this idle. There is more than one only if a plugin moved it, and none
    /// if it is below another idle now.
    pub fn actions_of_root(&self, graph: Name, id: I) -> HashSet<A> {
        let roots = self.roots.iter().filter(|((other, _), root)| *other == graph && **root == id);
        roots.filter(|_| self.parent(id).is_none()).map(|(&(_, action), _)| action).collect()
    }

    /// The idles of a graph that are in no tree.
    pub fn loose(&self, graph: Name) -> HashSet<I> {
        let is_loose = |idle: &Idle<I, A>| idle.flags.contains(IdleFlags::LOOSE) && idle.graph == Some(graph);
        self.idles.iter().filter(|(_, node)| is_loose(&node.idle)).map(|(&id, _)| id).collect()
    }
}
