//! A mesh that others are hung into, and which knows what each object hangs on.

use std::collections::HashSet;

use f4_core::{maths::Transform, name::Name};
use f4_formats::nif::{
    Block, Link, Nif,
    object::{ConnectNames, ConnectPoints, Node, Object, Placed},
};

use crate::mesh::extra::below;

/// A mesh with the parent of each object.
#[derive(Clone, Debug)]
pub(super) struct Tree {
    pub mesh: Nif,
    /// What each block hangs on. What is loaded and not attached yet hangs on nothing, as the root does.
    parents: Vec<Option<usize>>,
}

impl Tree {
    /// Begins with a mesh, and gives its root. Nothing if there is nothing to see in it.
    pub fn new(mesh: Nif) -> Option<(Self, usize)> {
        let mut tree = Self { mesh: Nif { blocks: Vec::new(), roots: Vec::new() }, parents: Vec::new() };
        let root = tree.take_in(mesh)?;
        tree.mesh.roots = vec![Link(Some(root))];
        Some((tree, root))
    }

    /// Takes in another mesh, which hangs on nothing yet, and gives its root. If it has several, or one that can have no
    /// children, a new node holds them.
    pub fn take_in(&mut self, mesh: Nif) -> Option<usize> {
        let roots = self.mesh.append(mesh);
        self.parents.resize(self.mesh.blocks.len(), None);
        self.find_parents(&roots);
        let is_placed = |root: &Link| self.mesh.get(*root).is_some_and(|block| block.placed().is_some());
        let tops: Vec<Link> = roots.iter().copied().filter(is_placed).collect();
        if let [Link(Some(root))] = roots[..]
            && self.node(root).is_some()
        {
            return Some(root);
        }
        if tops.is_empty() {
            return None;
        }
        let object = Object { name: Name::new(""), extra_data: Vec::new(), controller: Link(None) };
        let placed = Placed { object, flags: 0, transform: Transform::IDENTITY, collision: Link(None) };
        let root = self.add(Block::NiNode(Box::new(Node { placed, children: tops })));
        for child in self.children(root) {
            self.parents[child] = Some(root);
        }
        Some(root)
    }

    /// Notes what everything below the roots of a new mesh hangs on. Each object hangs on one other, as a file with a
    /// circle must not stop the program.
    fn find_parents(&mut self, roots: &[Link]) {
        let mut left: Vec<usize> = roots.iter().filter_map(|root| root.0).collect();
        let mut seen: HashSet<usize> = left.iter().copied().collect();
        while let Some(object) = left.pop() {
            let Some(node) = self.mesh.blocks.get_mut(object).and_then(Block::node_mut) else { continue };
            for link in &mut node.children {
                let Some(child) = link.0 else { continue };
                if seen.insert(child) {
                    self.parents[child] = Some(object);
                    left.push(child);
                } else {
                    *link = Link(None);
                }
            }
        }
    }

    /// Adds a block that hangs on nothing.
    pub fn add(&mut self, block: Block) -> usize {
        self.mesh.blocks.push(block);
        self.parents.push(None);
        self.mesh.blocks.len() - 1
    }

    pub fn node(&self, object: usize) -> Option<&Node> {
        self.mesh.blocks.get(object)?.node()
    }

    pub fn placed(&self, object: usize) -> Option<&Placed> {
        self.mesh.blocks.get(object)?.placed()
    }

    pub fn placed_mut(&mut self, object: usize) -> Option<&mut Placed> {
        self.mesh.blocks.get_mut(object)?.placed_mut()
    }

    pub fn parent(&self, object: usize) -> Option<usize> {
        *self.parents.get(object)?
    }

    pub fn name(&self, object: usize) -> Option<Name> {
        Some(self.placed(object)?.object.name)
    }

    /// Gives an object another name. Sequences that change it go on doing so.
    pub fn rename(&mut self, object: usize, name: Name) {
        let Some(old) = self.name(object).filter(|old| *old != name) else { return };
        for manager in self.managers_of(object) {
            for block in &mut self.mesh.blocks {
                let Block::NiControllerSequence(sequence) = block else { continue };
                if sequence.manager.0 == Some(manager) {
                    let changed = sequence.items.iter_mut().filter(|item| item.object == old);
                    changed.for_each(|item| item.object = name);
                }
            }
        }
        if let Some(placed) = self.placed_mut(object) {
            placed.object.name = name;
        }
    }

    /// The managers whose sequences find an object by its name.
    fn managers_of(&self, object: usize) -> Vec<usize> {
        let knows = |block: &Block| {
            let Block::NiControllerManager(manager) = block else { return false };
            let Some(Block::NiDefaultAVObjectPalette(names)) = self.mesh.get(manager.names) else { return false };
            let name = self.name(object);
            // The last one of a name counts.
            let named = names.objects.iter().rfind(|named| named.object.0.and_then(|named| self.name(named)) == name);
            named.is_some_and(|named| named.object.0 == Some(object))
        };
        (0..self.mesh.blocks.len()).filter(|&block| knows(&self.mesh.blocks[block])).collect()
    }

    /// The children of a node that are there.
    pub fn children(&self, object: usize) -> Vec<usize> {
        self.node(object).into_iter().flat_map(|node| &node.children).filter_map(|child| child.0).collect()
    }

    /// What an object and everything above it hang on in the end.
    pub fn top(&self, object: usize) -> usize {
        let mut top = object;
        while let Some(parent) = self.parent(top) {
            top = parent;
        }
        top
    }

    /// Whether an object is another one or hangs on it.
    pub fn is_below(&self, object: usize, above: usize) -> bool {
        let mut next = Some(object);
        while let Some(object) = next {
            if object == above {
                return true;
            }
            next = self.parent(object);
        }
        false
    }

    /// The first object with a name from another one down.
    pub fn find(&self, from: usize, name: Name) -> Option<usize> {
        if name.is_empty() {
            return None;
        }
        below(&self.mesh, from).into_iter().find(|&object| self.name(object) == Some(name))
    }

    /// Hangs an object on a node, in the first place that is free there. It leaves what it hung on.
    pub fn attach(&mut self, parent: usize, child: usize) {
        self.detach(child);
        let Some(node) = self.mesh.blocks.get_mut(parent).and_then(Block::node_mut) else { return };
        match node.children.iter_mut().find(|place| place.0.is_none()) {
            Some(free) => *free = Link(Some(child)),
            None => node.children.push(Link(Some(child))),
        }
        self.parents[child] = Some(parent);
    }

    /// Takes an object off what it hangs on. Its place there stays free.
    pub fn detach(&mut self, child: usize) {
        let Some(parent) = self.parents.get_mut(child).and_then(Option::take) else { return };
        let Some(node) = self.mesh.blocks[parent].node_mut() else { return };
        if let Some(place) = node.children.iter().position(|other| other.0 == Some(child)) {
            node.children[place] = Link(None);
        }
    }

    /// The places that an object has for parts.
    pub fn points(&self, object: usize) -> Option<&ConnectPoints> {
        self.extra_data(object).find_map(|block| match block {
            Block::BSConnectPointParents(points) => Some(&**points),
            _ => None,
        })
    }

    /// The places where an object belongs, if it is a part.
    pub fn belongs_to(&self, object: usize) -> Option<&ConnectNames> {
        self.extra_data(object).find_map(|block| match block {
            Block::BSConnectPointChildren(names) => Some(&**names),
            _ => None,
        })
    }

    fn extra_data(&self, object: usize) -> impl Iterator<Item = &Block> {
        let links = self.placed(object).map(|placed| &placed.object.extra_data);
        links.into_iter().flatten().filter_map(|&link| self.mesh.get(link))
    }
}
