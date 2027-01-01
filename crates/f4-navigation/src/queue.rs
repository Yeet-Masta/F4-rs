//! The open ends of a search.

use std::{
    cmp::{Ordering, Reverse},
    collections::BinaryHeap,
};

/// Hands out nodes, the one with the least estimate first. Among equal ones, the last that came is the first to go.
///
/// The original sorts them into twenty buckets by their estimate. That only makes it faster: the order is the same.
#[derive(Debug, Default)]
pub(crate) struct Queue {
    heap: BinaryHeap<Entry>,
    /// The entry of each node that counts. Older ones are still in the heap.
    current: Vec<Option<u32>>,
    next: u32,
}

#[derive(Debug)]
struct Entry {
    estimate: f32,
    number: u32,
    node: usize,
}

impl Entry {
    fn rank(&self) -> (Reverse<Estimate>, u32) {
        (Reverse(Estimate(self.estimate)), self.number)
    }
}

#[derive(PartialEq)]
struct Estimate(f32);

impl Eq for Estimate {}

impl Ord for Estimate {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

impl PartialOrd for Estimate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Entry {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Entry {}

impl Ord for Entry {
    fn cmp(&self, other: &Self) -> Ordering {
        self.rank().cmp(&other.rank())
    }
}

impl PartialOrd for Entry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Queue {
    /// Adds a node. If it is there already, it gets another place.
    pub(crate) fn push(&mut self, node: usize, estimate: f32) {
        if self.current.len() <= node {
            self.current.resize(node + 1, None);
        }
        self.current[node] = Some(self.next);
        self.heap.push(Entry { estimate, number: self.next, node });
        self.next += 1;
    }

    /// Takes a node out, if it is there.
    pub(crate) fn remove(&mut self, node: usize) {
        if let Some(entry) = self.current.get_mut(node) {
            *entry = None;
        }
    }

    pub(crate) fn pop(&mut self) -> Option<usize> {
        while let Some(Entry { node, number, .. }) = self.heap.pop() {
            if self.current[node] == Some(number) {
                self.current[node] = None;
                return Some(node);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hands_out_the_least_first_and_the_last_of_equals() {
        let mut queue = Queue::default();
        for (node, estimate) in [3.0, 1.0, 2.0, 1.0, 0.5].into_iter().enumerate() {
            queue.push(node, estimate);
        }
        queue.push(4, 2.5);
        queue.remove(2);
        queue.remove(17);
        let order: Vec<_> = std::iter::from_fn(|| queue.pop()).collect();
        assert_eq!(order, [3, 1, 4, 0]);
    }
}
