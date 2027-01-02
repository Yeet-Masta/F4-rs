//! The open ends of a search.

use std::{
    cmp::{Ordering, Reverse},
    collections::BinaryHeap,
};

/// Hands out nodes, the one with the least estimate first. Among equal ones, the last that came is the first to go.
///
/// The original sorts them into twenty buckets by their estimate. Only the last of these changes the order: what is in
/// there is [late](Self::push_late), and has to wait for all others.
#[derive(Debug, Default)]
pub struct Queue {
    heap: BinaryHeap<Entry>,
    /// The entry of each node that counts. Older ones are still in the heap.
    current: Vec<Option<u32>>,
    next: u32,
}

#[derive(Debug)]
struct Entry {
    is_late: bool,
    estimate: f32,
    number: u32,
    node: usize,
}

impl Entry {
    fn rank(&self) -> (Reverse<(bool, Estimate)>, u32) {
        (Reverse((self.is_late, Estimate(self.estimate))), self.number)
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
    pub fn push(&mut self, node: usize, estimate: f32) {
        self.add(node, estimate, false);
    }

    /// Takes a node out, if it is there.
    pub fn remove(&mut self, node: usize) {
        if let Some(entry) = self.current.get_mut(node) {
            *entry = None;
        }
    }

    /// Adds a node that comes after all that are not late.
    pub(crate) fn push_late(&mut self, node: usize, estimate: f32) {
        self.add(node, estimate, true);
    }

    fn add(&mut self, node: usize, estimate: f32, is_late: bool) {
        if self.current.len() <= node {
            self.current.resize(node + 1, None);
        }
        self.current[node] = Some(self.next);
        self.heap.push(Entry { is_late, estimate, number: self.next, node });
        self.next += 1;
    }

    /// Takes the next node.
    pub fn pop(&mut self) -> Option<usize> {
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
        queue.push_late(5, 0.1);
        queue.push_late(6, 0.0);
        queue.push(7, 0.1);
        queue.remove(7);
        let order: Vec<_> = std::iter::from_fn(|| queue.pop()).collect();
        assert_eq!(order, [3, 1, 2, 4, 0, 6, 5]);
    }
}
