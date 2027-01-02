//! A tree of boxes that finds what is near without a look at everything.

use crate::shape::Bounds;

/// Items by their boxes.
#[derive(Clone, Debug)]
pub struct Tree<T> {
    /// The nodes, in no particular order.
    nodes: Vec<Node<T>>,
    /// Places in [`nodes`](Self::nodes) that are not in use.
    unused: Vec<u32>,
    root: Option<u32>,
}

/// A box with one item, or around two other nodes.
#[derive(Clone, Copy, Debug)]
struct Node<T> {
    bounds: Bounds,
    parent: Option<u32>,
    content: Content<T>,
}

#[derive(Clone, Copy, Debug)]
enum Content<T> {
    Item(T),
    Nodes([u32; 2]),
}

/// Where an item is in a [`Tree`], for taking it out again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Leaf(u32);

impl<T> Default for Tree<T> {
    fn default() -> Self {
        Self { nodes: Vec::new(), unused: Vec::new(), root: None }
    }
}

impl<T: Copy> Tree<T> {
    /// Puts some items into a tree at once, which makes a better one than adding them one by one.
    pub fn of(mut items: Vec<(Bounds, T)>) -> Self {
        let mut tree = Self { nodes: Vec::with_capacity(items.len() * 2), ..Self::default() };
        tree.root = tree.join(&mut items);
        tree
    }

    /// Makes the nodes for some items, and returns the one above all of them.
    fn join(&mut self, items: &mut [(Bounds, T)]) -> Option<u32> {
        match items {
            [] => None,
            [(bounds, item)] => Some(self.place(Node { bounds: *bounds, parent: None, content: Content::Item(*item) })),
            _ => {
                let middle = divide(items);
                let (low, high) = items.split_at_mut(middle);
                let (low, high) = (self.join(low)?, self.join(high)?);
                Some(self.place_above(low, high))
            }
        }
    }

    /// Puts a node above two others.
    fn place_above(&mut self, first: u32, second: u32) -> u32 {
        let bounds = self.node(first).bounds.with(self.node(second).bounds);
        let above = self.place(Node { bounds, parent: None, content: Content::Nodes([first, second]) });
        self.node_mut(first).parent = Some(above);
        self.node_mut(second).parent = Some(above);
        above
    }

    fn place(&mut self, node: Node<T>) -> u32 {
        if let Some(place) = self.unused.pop() {
            *self.node_mut(place) = node;
            place
        } else {
            self.nodes.push(node);
            // Nobody has room for more than 4 billion nodes.
            self.nodes.len() as u32 - 1
        }
    }

    fn node(&self, place: u32) -> &Node<T> {
        &self.nodes[place as usize]
    }

    fn node_mut(&mut self, place: u32) -> &mut Node<T> {
        &mut self.nodes[place as usize]
    }

    /// Adds an item, where it makes the boxes around it grow the least.
    pub fn add(&mut self, bounds: Bounds, item: T) -> Leaf {
        let leaf = self.place(Node { bounds, parent: None, content: Content::Item(item) });
        let Some(mut beside) = self.root else {
            self.root = Some(leaf);
            return Leaf(leaf);
        };
        while let Content::Nodes(nodes) = self.node(beside).content {
            let own = self.node(beside).bounds;
            let joined = area(own.with(bounds));
            // What every box below pays if the item goes further down.
            let growth = joined - area(own);
            let cost = nodes.map(|node| {
                let Node { bounds: own, content, .. } = *self.node(node);
                let joined = area(own.with(bounds));
                growth + if matches!(content, Content::Item(_)) { joined } else { joined - area(own) }
            });
            if joined < cost[0] && joined < cost[1] {
                break;
            }
            beside = nodes[usize::from(cost[1] < cost[0])];
        }
        let parent = self.node(beside).parent;
        let above = self.place_above(beside, leaf);
        self.replace(parent, beside, above);
        self.fit(parent);
        Leaf(leaf)
    }

    /// Takes an item out.
    pub fn remove(&mut self, Leaf(leaf): Leaf) {
        let Some(above) = self.node(leaf).parent else {
            self.root = None;
            self.unused.push(leaf);
            return;
        };
        let Content::Nodes(nodes) = self.node(above).content else { return };
        let beside = nodes[usize::from(nodes[0] == leaf)];
        let parent = self.node(above).parent;
        self.replace(parent, above, beside);
        self.fit(parent);
        self.unused.extend([leaf, above]);
    }

    /// Puts the node `new` where `old` was, below `parent` or at the root.
    fn replace(&mut self, parent: Option<u32>, old: u32, new: u32) {
        self.node_mut(new).parent = parent;
        match parent.map(|parent| &mut self.node_mut(parent).content) {
            Some(Content::Nodes(nodes)) => nodes[usize::from(nodes[1] == old)] = new,
            Some(Content::Item(_)) => {}
            None => self.root = Some(new),
        }
    }

    /// Makes the box of a node and of all above it as small as it can be, after something below has changed.
    fn fit(&mut self, mut node: Option<u32>) {
        while let Some(place) = node {
            if let Content::Nodes(nodes) = self.node(place).content {
                let [first, second] = nodes.map(|node| self.node(node).bounds);
                self.node_mut(place).bounds = first.with(second);
                self.exchange(nodes);
            }
            node = self.node(place).parent;
        }
    }

    /// Exchanges one of two neighbors with a node below the other one if that makes a box smaller. Without this, a tree
    /// to which items are added one by one is much slower than one that was made at once.
    fn exchange(&mut self, neighbors: [u32; 2]) {
        let [first, second] = neighbors;
        let mut best = None;
        for (moved, other) in [(first, second), (second, first)] {
            let Node { bounds, content: Content::Nodes(below), .. } = *self.node(other) else { continue };
            for (up, stays) in [(below[0], below[1]), (below[1], below[0])] {
                let gain = area(bounds) - area(self.node(moved).bounds.with(self.node(stays).bounds));
                if gain > best.map_or(0.0, |(gain, _)| gain) {
                    best = Some((gain, [moved, other, up, stays]));
                }
            }
        }
        let Some((_, [moved, other, up, stays])) = best else { return };
        let above = self.node(other).parent;
        self.replace(above, moved, up);
        self.replace(Some(other), up, moved);
        self.node_mut(other).bounds = self.node(moved).bounds.with(self.node(stays).bounds);
    }

    /// Calls `visit` for the items whose boxes are not farther away than `limit`, the nearest boxes first.
    ///
    /// `distance` says how far away a box is, which must not be more than what is in it. `visit` returns the limit from
    /// there on.
    pub fn visit(&self, mut limit: f32, distance: impl Fn(&Bounds) -> f32, mut visit: impl FnMut(T) -> f32) {
        /// Trees are seldom deeper, so this saves a lot of small allocations.
        const USUAL_DEPTH: usize = 32;

        let Some(root) = self.root else { return };
        let mut waiting = Vec::with_capacity(USUAL_DEPTH);
        let mut next = Some((distance(&self.node(root).bounds), root));
        while let Some((away, place)) = next.take().or_else(|| waiting.pop()) {
            if away > limit || away.is_nan() {
                continue;
            }
            match self.node(place).content {
                Content::Item(item) => limit = visit(item),
                Content::Nodes(nodes) => {
                    let [first, second] = nodes.map(|node| (distance(&self.node(node).bounds), node));
                    let (near, far) = if second.0 < first.0 { (second, first) } else { (first, second) };
                    if far.0 <= limit {
                        waiting.push(far);
                    }
                    next = Some(near);
                }
            }
        }
    }
}

/// A number that grows with the chance that something random meets a box.
fn area(bounds: Bounds) -> f32 {
    let size = bounds.max - bounds.min;
    size.x * size.y + size.y * size.z + size.z * size.x
}

/// Sorts at least two items into two groups that are apart, and returns where the second one starts.
fn divide<T>(items: &mut [(Bounds, T)]) -> usize {
    const GROUPS: usize = 12;

    let middles = Bounds::around(items.iter().map(|(bounds, _)| bounds.center()));
    let size = middles.max - middles.min;
    let axis = size.max_position();
    let half = items.len() / 2;
    if size[axis] <= 0.0 {
        return half;
    }
    let scale = GROUPS as f32 / size[axis];
    let group_of = |bounds: &Bounds| {
        let group = (bounds.center()[axis] - middles.min[axis]) * scale;
        (group as usize).min(GROUPS - 1)
    };
    let mut groups = [(Bounds::EMPTY, 0_usize); GROUPS];
    for (bounds, _) in items.iter() {
        let (around, count) = &mut groups[group_of(bounds)];
        *around = around.with(*bounds);
        *count += 1;
    }
    let cost = |groups: &[(Bounds, usize)]| {
        let (around, count) =
            groups.iter().fold((Bounds::EMPTY, 0), |(around, sum), &(own, count)| (around.with(own), sum + count));
        if count == 0 { f32::INFINITY } else { area(around) * count as f32 }
    };
    let costs = (1..GROUPS).map(|group| (cost(&groups[..group]) + cost(&groups[group..]), group));
    let Some((_, best)) = costs.min_by(|one, other| one.0.total_cmp(&other.0)) else { return half };
    items.sort_unstable_by_key(|(bounds, _)| group_of(bounds) >= best);
    let middle = items.partition_point(|(bounds, _)| group_of(bounds) < best);
    if (1..items.len()).contains(&middle) { middle } else { half }
}

#[cfg(test)]
mod tests {
    use f4_core::random::Random;
    use glam::Vec3;

    use super::*;

    fn any_box(random: &mut Random) -> Bounds {
        let corner = Vec3::from_array(std::array::from_fn(|_| random.signed_unit())) * 100.0;
        Bounds::around([corner, corner + Vec3::from_array(std::array::from_fn(|_| random.unit())) * 9.0])
    }

    /// The items whose boxes touch `bounds`, by looking at the tree, sorted.
    fn touching(tree: &Tree<u32>, bounds: Bounds) -> Vec<u32> {
        let mut found = Vec::new();
        let distance = |own: &Bounds| if own.touches(&bounds) { 0.0 } else { f32::INFINITY };
        tree.visit(0.0, distance, |item| {
            found.push(item);
            0.0
        });
        found.sort_unstable();
        found
    }

    #[test]
    fn finds_what_a_look_at_everything_finds() {
        let mut random = Random::new(1);
        let mut boxes: Vec<_> = (0..300).map(|item| (any_box(&mut random), item)).collect();
        let (at_once, later) = boxes.split_at(200);
        let mut tree = Tree::of(at_once.to_vec());
        let leaves: Vec<_> = later.iter().map(|&(bounds, item)| tree.add(bounds, item)).collect();
        for round in 0..2 {
            for _ in 0..200 {
                let bounds = any_box(&mut random);
                let expected: Vec<_> =
                    boxes.iter().filter(|(own, _)| own.touches(&bounds)).map(|&(_, item)| item).collect();
                assert_eq!(touching(&tree, bounds), expected, "round {round}");
            }
            if round == 0 {
                for &leaf in &leaves[..50] {
                    tree.remove(leaf);
                }
                boxes.drain(200..250);
            }
        }
    }

    #[test]
    fn a_limit_that_shrinks_leaves_out_what_is_farther() {
        let at = |x: f32| Bounds { min: Vec3::X * x, max: Vec3::X * x + Vec3::ONE };
        let tree = Tree::of((0..10_u8).map(|item| (at(f32::from(item) * 2.0), item)).collect());
        let mut visited = Vec::new();
        tree.visit(
            100.0,
            |bounds| bounds.min.x,
            |item| {
                visited.push(item);
                if item < 2 { 100.0 } else { 5.0 }
            },
        );
        assert_eq!(visited, [0, 1, 2]);
    }

    #[test]
    fn an_empty_tree_has_nothing() {
        let mut tree = Tree::default();
        let leaf = tree.add(Bounds::default(), 7);
        assert_eq!(touching(&tree, Bounds::default()), [7]);
        tree.remove(leaf);
        assert!(touching(&tree, Bounds::default()).is_empty());
        assert!(touching(&Tree::of(Vec::new()), Bounds::default()).is_empty());
    }
}
