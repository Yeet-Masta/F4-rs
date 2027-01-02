//! Queues in the order of the original, which is not always the one in which things came.

use std::collections::VecDeque;

/// Whoever comes first is served first, as long as there is room. Who comes when it is full has to wait until the queue
/// is empty, and then the last one is served first.
///
/// Scripts can see that order, so it stays.
#[derive(Debug)]
pub(super) struct Queue<T> {
    line: VecDeque<T>,
    room: usize,
    overflow: Vec<T>,
}

impl<T> Queue<T> {
    pub fn new(room: usize) -> Self {
        Self { line: VecDeque::new(), room, overflow: Vec::new() }
    }

    pub fn push(&mut self, item: T) {
        if self.line.len() < self.room {
            self.line.push_back(item);
        } else {
            self.overflow.push(item);
        }
    }

    pub fn pop(&mut self) -> Option<T> {
        self.line.pop_front().or_else(|| self.overflow.pop())
    }

    /// As [`pop`](Self::pop), but fair to those who came when it was full.
    pub fn pop_fairly(&mut self) -> Option<T> {
        self.line.pop_front().or_else(|| (!self.overflow.is_empty()).then(|| self.overflow.remove(0)))
    }

    /// Lets who is first in the line come when it was full.
    pub fn send_to_end(&mut self) {
        self.overflow.extend(self.line.pop_front());
    }

    /// Takes those out who came when it was full, if they are wanted. The last one takes the place of each.
    pub fn take_late(&mut self, is_wanted: impl Fn(&T) -> bool) -> Vec<T> {
        let mut taken = Vec::new();
        while let Some(place) = self.overflow.iter().position(&is_wanted) {
            taken.push(self.overflow.swap_remove(place));
        }
        taken
    }

    pub fn len(&self) -> usize {
        self.line.len() + self.overflow.len()
    }

    /// Whether somebody is there who did not come when it was full.
    pub fn has_line(&self) -> bool {
        !self.line.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.line.iter().chain(&self.overflow)
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.line.iter_mut().chain(&mut self.overflow)
    }
}

#[cfg(test)]
mod tests {
    use super::Queue;

    #[test]
    fn those_who_come_too_late_are_served_in_reverse() {
        let fill = || {
            let mut queue = Queue::new(2);
            (1..=5).for_each(|number| queue.push(number));
            queue
        };
        let mut queue = fill();
        assert_eq!((queue.len(), queue.pop()), (5, Some(1)));
        // There is room again.
        queue.push(6);
        assert_eq!(std::iter::from_fn(|| queue.pop()).collect::<Vec<_>>(), [2, 6, 5, 4, 3]);

        let mut queue = fill();
        assert_eq!(std::iter::from_fn(|| queue.pop_fairly()).collect::<Vec<_>>(), [1, 2, 3, 4, 5]);
    }
}
