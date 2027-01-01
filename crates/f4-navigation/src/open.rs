//! The search for the cheapest way (A*), for ways over triangles and for those around corners.

use std::{
    collections::{HashMap, hash_map::Entry},
    hash::Hash,
};

use crate::queue::Queue;

/// A place that a search has seen.
#[derive(Debug)]
pub(crate) struct Node<P, L> {
    pub(crate) place: P,
    /// What the way from the start costs.
    pub(crate) cost: f32,
    /// An estimate of what the rest costs.
    rest: f32,
    /// The node before it, and the link from there. A start has none.
    pub(crate) before: Option<(usize, L)>,
}

/// A way to go on from a place.
#[derive(Debug)]
pub(crate) struct Step<K, P, L> {
    /// Places with the same key are one.
    pub(crate) key: K,
    pub(crate) place: P,
    pub(crate) link: L,
    /// What all of the way costs, from the start to the new place. This is never less than up to the node before it.
    pub(crate) cost: f32,
    /// An estimate of what the rest costs.
    pub(crate) rest: f32,
}

/// The places that a search has seen, and those among them from which it can go on.
#[derive(Debug)]
pub(crate) struct Open<K, P, L> {
    nodes: Vec<Node<P, L>>,
    by_key: HashMap<K, usize>,
    queue: Queue,
    /// Places with this estimate or a greater one come last, together with the starts.
    most: f32,
}

/// What a search found.
#[derive(Debug)]
pub(crate) struct Found<P, L> {
    /// The places on the way. There is at least one.
    pub(crate) places: Vec<P>,
    /// The links between them.
    pub(crate) links: Vec<L>,
    /// Whether the last place is a goal. Otherwise it is the one with the least estimate for the rest.
    pub(crate) is_complete: bool,
}

impl<K: Eq + Hash, P: Copy, L: Copy> Open<K, P, L> {
    pub(crate) fn new(most: f32) -> Self {
        Self { nodes: Vec::new(), by_key: HashMap::new(), queue: Queue::default(), most }
    }

    /// Adds a place to begin at, unless it is there already.
    pub(crate) fn start(&mut self, key: K, place: P, rest: f32) {
        if let Entry::Vacant(entry) = self.by_key.entry(key) {
            entry.insert(self.nodes.len());
            self.queue.push_late(self.nodes.len(), rest);
            self.nodes.push(Node { place, cost: 0.0, rest, before: None });
        }
    }

    /// Finds a way to a goal. `steps` adds the ways to go on from a node, which gets all nodes to look at those before
    /// it. Gives nothing if there is no start.
    pub(crate) fn find(
        mut self,
        is_goal: impl Fn(&P) -> bool,
        mut steps: impl FnMut(&[Node<P, L>], usize, &mut Vec<Step<K, P, L>>),
    ) -> Option<Found<P, L>> {
        let mut current = self.queue.pop()?;
        let mut best = current;
        let (mut next, mut better) = (Vec::new(), Vec::new());
        loop {
            if is_goal(&self.nodes[current].place) {
                return Some(self.way_to(current, true));
            }
            steps(&self.nodes, current, &mut next);
            better.extend(next.drain(..).filter_map(|step| self.improve(step)));
            for (node, link) in better.drain(..) {
                self.follow(node, current, link);
                if self.nodes[node].rest < self.nodes[best].rest {
                    best = node;
                }
            }
            match self.queue.pop() {
                Some(node) => current = node,
                None => return Some(self.way_to(best, false)),
            }
        }
    }

    /// Notes what a place costs, and takes it out of the queue, unless a way to it is known that is as cheap.
    fn improve(&mut self, Step { key, place, link, cost, rest }: Step<K, P, L>) -> Option<(usize, L)> {
        let node = match self.by_key.entry(key) {
            Entry::Occupied(entry) => {
                let node = *entry.get();
                // Never if one of them is not a number, as the search would not end.
                let is_better = cost < self.nodes[node].cost;
                if !is_better {
                    return None;
                }
                self.queue.remove(node);
                self.nodes[node].cost = cost;
                node
            }
            Entry::Vacant(entry) => {
                self.nodes.push(Node { place, cost, rest, before: None });
                *entry.insert(self.nodes.len() - 1)
            }
        };
        Some((node, link))
    }

    /// Lets a node follow another one.
    fn follow(&mut self, node: usize, before: usize, link: L) {
        self.nodes[node].before = Some((before, link));
        let estimate = self.nodes[node].rest + self.nodes[node].cost;
        if estimate >= self.most {
            self.queue.push_late(node, estimate);
        } else {
            self.queue.push(node, estimate);
        }
    }

    fn way_to(&self, last: usize, is_complete: bool) -> Found<P, L> {
        let mut node = &self.nodes[last];
        let (mut places, mut links) = (vec![node.place], Vec::new());
        while let Some((before, link)) = node.before {
            node = &self.nodes[before];
            places.push(node.place);
            links.push(link);
        }
        places.reverse();
        links.reverse();
        Found { places, links, is_complete }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Finds a way through a graph without estimates. Each link has its start, its end and its cost.
    fn find(links: &[(u8, u8, f32)], goal: u8) -> (Vec<u8>, bool) {
        let mut open = Open::new(f32::INFINITY);
        open.start(0, 0, 9.0);
        let found = open.find(
            |&place| place == goal,
            |nodes, current, steps| {
                let Node { place, cost, .. } = nodes[current];
                let from_here = links.iter().filter(|link| link.0 == place);
                steps.extend(from_here.map(|&(_, end, price)| {
                    let rest = f32::from(goal.abs_diff(end)) * 0.01;
                    Step { key: end, place: end, link: (), cost: cost + price, rest }
                }));
            },
        );
        let found = found.unwrap();
        assert_eq!(found.links.len() + 1, found.places.len());
        (found.places, found.is_complete)
    }

    #[test]
    fn the_cheapest_way_counts() {
        let links = [(0, 1, 1.0), (1, 2, 1.0), (0, 2, 3.0), (2, 3, 1.0), (1, 3, 5.0), (3, 0, 1.0)];
        assert_eq!(find(&links, 3), (vec![0, 1, 2, 3], true));
        assert_eq!(find(&links, 0), (vec![0], true));
        // Without a way, it goes as close as it can.
        assert_eq!(find(&links, 7), (vec![0, 1, 2, 3], false));
    }

    #[test]
    fn nothing_is_found_without_a_start() {
        assert!(Open::<u8, u8, ()>::new(1.0).find(|_| true, |_, _, _| {}).is_none());
    }
}
