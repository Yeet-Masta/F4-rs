//! All trees, ready to be walked.

use std::collections::HashMap;

use f4_core::name::Name;

use super::node::{By, Kind, Node, Value};

/// A node of a [`Forest`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId(u32);

/// A node that knows its surroundings.
#[derive(Clone, Debug)]
pub struct Placed<T, Q> {
    /// What saves call it.
    pub name: Name,
    /// What the node above may ask it.
    pub value: Option<Value<Q>>,
    /// What happens there.
    pub kind: Kind<T, Q>,
    /// The node above. Only the top of a tree has none.
    pub parent: Option<NodeId>,
    /// The nodes directly below, in order.
    pub children: Vec<NodeId>,
}

/// Trees that can call each other. They never change, and everybody who fights uses the same ones.
#[derive(Clone, Debug)]
pub struct Forest<T, Q> {
    nodes: Vec<Placed<T, Q>>,
    /// The top of each tree.
    roots: HashMap<Name, NodeId>,
}

/// Why trees cannot be walked.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Mistake {
    /// A node has more or fewer children than its kind can have.
    #[error("{0} cannot have {1} children")]
    Children(Name, usize),
    /// A node has no value, or one of another kind than somebody asks for.
    #[error("{0} has no value that fits")]
    Value(Name),
    /// A node calls a tree that is not there.
    #[error("{0} calls {1}, which is no tree")]
    Link(Name, Name),
    /// The top of a tree is not a [root](Kind::Root), or there is one below it.
    #[error("{0} is a root in the wrong place, or none in its place")]
    Root(Name),
    /// Two trees have the same name.
    #[error("there are two trees with the name {0}")]
    Twice(Name),
}

/// How many children a node can have.
enum Children {
    None,
    One,
    Two,
    Some,
}

impl<T, Q> Forest<T, Q> {
    /// Plants trees by their names.
    ///
    /// # Errors
    ///
    /// If one of them cannot be walked.
    pub fn new(trees: impl IntoIterator<Item = (Name, Node<T, Q>)>) -> Result<Self, Mistake> {
        let mut forest = Self { nodes: Vec::new(), roots: HashMap::new() };
        for (name, tree) in trees {
            let root = forest.plant(tree, None)?;
            if forest.roots.insert(name, root).is_some() {
                return Err(Mistake::Twice(name));
            }
        }
        for node in &forest.nodes {
            if let Kind::Link(tree) = node.kind
                && !forest.roots.contains_key(&tree)
            {
                return Err(Mistake::Link(node.name, tree));
            }
        }
        Ok(forest)
    }

    /// The top of a tree.
    pub fn root(&self, tree: Name) -> Option<NodeId> {
        self.roots.get(&tree).copied()
    }

    /// The node behind a number, which has to be from this forest.
    pub fn node(&self, id: NodeId) -> &Placed<T, Q> {
        &self.nodes[id.0 as usize]
    }

    /// Finds the top of a tree by the name of that node, as saves have it.
    pub(super) fn root_named(&self, name: &[u8]) -> Option<NodeId> {
        // Names of trees differ, and so do those of their roots, unless somebody wants it otherwise.
        self.roots.values().copied().filter(|&root| self.is_named(root, name)).min_by_key(|root| root.0)
    }

    /// Finds the place of a child by its name, as saves have it.
    pub(super) fn place_of_child(&self, parent: NodeId, name: &[u8]) -> Option<usize> {
        self.node(parent).children.iter().position(|&child| self.is_named(child, name))
    }

    fn is_named(&self, id: NodeId, name: &[u8]) -> bool {
        self.node(id).name.as_bytes().eq_ignore_ascii_case(name)
    }

    fn plant(&mut self, node: Node<T, Q>, parent: Option<NodeId>) -> Result<NodeId, Mistake> {
        check(&node, parent.is_none())?;
        // Nobody has four billion nodes.
        let id = NodeId(self.nodes.len() as u32);
        let Node { name, value, kind, children } = node;
        self.nodes.push(Placed { name, value, kind, parent, children: Vec::new() });
        let children = children.into_iter().map(|child| self.plant(child, Some(id))).collect::<Result<_, _>>()?;
        self.nodes[id.0 as usize].children = children;
        Ok(id)
    }
}

/// Looks for what would make a node impossible to walk.
fn check<T, Q>(node: &Node<T, Q>, is_top: bool) -> Result<(), Mistake> {
    if matches!(node.kind, Kind::Root) != is_top {
        return Err(Mistake::Root(node.name));
    }

    let count = node.children.len();
    let fits = match allowed_children(&node.kind) {
        Some(Children::None) => count == 0,
        Some(Children::One) => count == 1,
        Some(Children::Two) => count == 2,
        Some(Children::Some) => count > 0,
        None => true,
    };
    if !fits {
        return Err(Mistake::Children(node.name, count));
    }

    let (own, children) = needed_values(&node.kind);
    if own.is_some_and(|needed| !needed.is(node.value.as_ref())) {
        return Err(Mistake::Value(node.name));
    }
    let wrong = children.and_then(|needed| node.children.iter().find(|child| !needed.is(child.value.as_ref())));
    wrong.map_or(Ok(()), |child| Err(Mistake::Value(child.name)))
}

/// How many children a kind of node can have, if the tree knows.
fn allowed_children<T, Q>(kind: &Kind<T, Q>) -> Option<Children> {
    match kind {
        Kind::Link(_)
        | Kind::Wait
        | Kind::Idle(_)
        | Kind::Pause
        | Kind::Reset(_)
        | Kind::Check(_)
        | Kind::Tell(_)
        | Kind::WaitWhile(_) => Some(Children::None),
        Kind::Root
        | Kind::While
        | Kind::If { .. }
        | Kind::Repeat { .. }
        | Kind::Await(_)
        | Kind::Claim { .. }
        | Kind::Reprioritize { .. }
        | Kind::Context(_) => Some(Children::One),
        Kind::Choose { by: By::Coin, .. } => Some(Children::Two),
        Kind::Sequence | Kind::Loop | Kind::Choose { .. } | Kind::Watch(_) | Kind::Parallel(_) | Kind::Spawn { .. } => {
            Some(Children::Some)
        }
        // Some tasks run what is below them, and others do not.
        Kind::Do(_) => None,
    }
}

/// What somebody wants to know from a value.
#[derive(Clone, Copy)]
enum Needed {
    Amount,
    Whole,
}

impl Needed {
    fn is<Q>(self, value: Option<&Value<Q>>) -> bool {
        match (self, value) {
            (Self::Amount, Some(Value::Amount(_))) | (Self::Whole, Some(Value::Choice(_) | Value::Test(_))) => true,
            (_, Some(Value::Amount(_) | Value::Choice(_) | Value::Test(_)) | None) => false,
        }
    }
}

/// The value that a kind of node needs itself, and that which its children need.
fn needed_values<T, Q>(kind: &Kind<T, Q>) -> (Option<Needed>, Option<Needed>) {
    match kind {
        Kind::Watch(_) => (None, Some(Needed::Whole)),
        Kind::While | Kind::Wait => (Some(Needed::Whole), None),
        Kind::Choose { by, .. } => match by {
            By::Order => (None, None),
            By::Condition => (None, Some(Needed::Whole)),
            By::Match => (Some(Needed::Whole), Some(Needed::Whole)),
            By::Place => (Some(Needed::Whole), None),
            By::Coin => (Some(Needed::Amount), None),
            By::Chance | By::Weight => (None, Some(Needed::Amount)),
        },
        Kind::Root
        | Kind::Link(_)
        | Kind::Sequence
        | Kind::Loop
        | Kind::If { .. }
        | Kind::Parallel(_)
        | Kind::Spawn { .. }
        | Kind::Repeat { .. }
        | Kind::Idle(_)
        | Kind::Pause
        | Kind::Await(_)
        | Kind::Claim { .. }
        | Kind::Reset(_)
        | Kind::Reprioritize { .. }
        | Kind::Check(_)
        | Kind::Tell(_)
        | Kind::WaitWhile(_)
        | Kind::Context(_)
        | Kind::Do(_) => (None, None),
    }
}

impl<T, Q> Node<T, Q> {
    /// Translates every task and every question, for example from names to what somebody can do.
    ///
    /// # Errors
    ///
    /// The first error of `task` or `question`.
    pub fn try_map<T2, Q2, E>(
        self,
        task: &mut impl FnMut(Name, T) -> Result<T2, E>,
        question: &mut impl FnMut(Name, Q) -> Result<Q2, E>,
    ) -> Result<Node<T2, Q2>, E> {
        let name = self.name;
        let mut ask = |asked| question(name, asked);
        let value = self.value.map(|value| value.try_map(&mut ask)).transpose()?;
        let kind = match self.kind {
            Kind::Root => Kind::Root,
            Kind::Link(tree) => Kind::Link(tree),
            Kind::Sequence => Kind::Sequence,
            Kind::Loop => Kind::Loop,
            Kind::Choose { by, then } => Kind::Choose { by, then },
            Kind::Watch(interval) => Kind::Watch(interval),
            Kind::While => Kind::While,
            Kind::If { test, or_fail } => Kind::If { test: test.try_map(&mut ask)?, or_fail },
            Kind::Parallel(together) => Kind::Parallel(together),
            Kind::Spawn { count, together } => Kind::Spawn { count: count.try_map(&mut ask)?, together },
            Kind::Repeat { after, pause } => Kind::Repeat { after, pause },
            Kind::Wait => Kind::Wait,
            Kind::Idle(seconds) => Kind::Idle(seconds.try_map(&mut ask)?),
            Kind::Pause => Kind::Pause,
            Kind::Await(event) => Kind::Await(task(name, event)?),
            Kind::Claim { resource, priority, manner } => Kind::Claim { resource, priority, manner },
            Kind::Reset(resource) => Kind::Reset(resource),
            Kind::Reprioritize { resource, priority } => Kind::Reprioritize { resource, priority },
            Kind::Check(test) => Kind::Check(test.try_map(&mut ask)?),
            Kind::Tell(asked) => Kind::Tell(ask(asked)?),
            Kind::WaitWhile(test) => Kind::WaitWhile(test.try_map(&mut ask)?),
            Kind::Context(context) => Kind::Context(task(name, context)?),
            Kind::Do(done) => Kind::Do(task(name, done)?),
        };
        let children =
            self.children.into_iter().map(|child| child.try_map(task, question)).collect::<Result<_, _>>()?;
        Ok(Node { name, value, kind, children })
    }
}
