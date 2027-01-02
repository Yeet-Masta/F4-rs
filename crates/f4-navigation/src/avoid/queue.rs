//! Questions that take long to answer, of which only a few are answered in each frame.

use std::collections::VecDeque;

use f4_core::settings::settings;

settings! {
    /// How much is answered in a frame.
    pub struct QueueSettings {
        /// For how many people to look for [edges](super::edges).
        surveys: i32 = Ini("iMaxObstacleBuildPerFrame:Pathfinding", 1),
        /// For how many people to look for what is [in the way](super::clearance).
        probes: i32 = Ini("iMaxAvoidBoxCheckPerFrame:Pathfinding", 2),
    }
}

/// Questions of several people, in the order in which they asked. Each has one at most.
#[derive(Clone, Debug)]
pub struct Queue<K, Q> {
    waiting: VecDeque<(K, Q)>,
}

impl<K, Q> Default for Queue<K, Q> {
    fn default() -> Self {
        Self { waiting: VecDeque::new() }
    }
}

impl<K: PartialEq, Q> Queue<K, Q> {
    /// Adds a question, unless the same person waits for an answer already. Says whether it did.
    pub fn ask(&mut self, who: K, question: Q) -> bool {
        let is_new = self.waiting.iter().all(|(other, _)| *other != who);
        if is_new {
            self.waiting.push_back((who, question));
        }
        is_new
    }

    /// Forgets the question of somebody. Says whether there was one.
    pub fn forget(&mut self, who: &K) -> bool {
        let place = self.waiting.iter().position(|(other, _)| other == who);
        place.and_then(|place| self.waiting.remove(place)).is_some()
    }

    /// Takes the questions for this frame, as many as the setting `most` says. A negative number is no limit.
    pub fn take(&mut self, most: i32) -> impl Iterator<Item = (K, Q)> {
        let count = usize::try_from(most).unwrap_or(usize::MAX).min(self.waiting.len());
        self.waiting.drain(..count)
    }

    /// Takes all questions, such as when the meshes go away.
    pub fn take_all(&mut self) -> impl Iterator<Item = (K, Q)> {
        self.waiting.drain(..)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_asks_first_is_answered_first() {
        let mut queue = Queue::default();
        assert!(queue.ask('a', 1) && queue.ask('b', 2) && queue.ask('c', 3) && !queue.ask('a', 4));
        assert!(queue.forget(&'b') && !queue.forget(&'b'));
        assert_eq!(queue.take(1).collect::<Vec<_>>(), [('a', 1)]);
        assert!(queue.ask('a', 5));
        assert_eq!(queue.take(-1).collect::<Vec<_>>(), [('c', 3), ('a', 5)]);
        assert_eq!(queue.take_all().count(), 0);
    }
}
