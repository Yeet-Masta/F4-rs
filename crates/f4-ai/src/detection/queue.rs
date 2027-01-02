//! Which pair is looked at next.

use f4_world::time::{Clock, TimeStamp};

use super::KnowledgeKey;

/// How soon somebody needs to know.
///
/// For whoever asks, it says how old the answer may be. For whoever listens, it says how long after one look the next
/// one comes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    /// Every two seconds.
    VeryLow,
    /// Every second and a half.
    Low,
    /// Every second.
    Normal,
    /// Twice a second.
    High,
    /// Four times a second.
    Critical,
}

impl Priority {
    /// Seconds after a look at which the next one is due.
    pub fn interval(self) -> f32 {
        match self {
            Self::VeryLow => 2.0,
            Self::Low => 1.5,
            Self::Normal => 1.0,
            Self::High => 0.5,
            Self::Critical => 0.25,
        }
    }

    /// Seconds after a look at which its result is too old to be used.
    pub fn longest(self) -> f32 {
        match self {
            Self::VeryLow => 4.0,
            Self::Low => 3.0,
            Self::Normal => 2.0,
            Self::High | Self::Critical => 1.0,
        }
    }
}

/// Pairs that wait for a look, as a heap: the children of place `n` are at `2n + 1` and `2n + 2`.
///
/// The standard library has such a heap, but pairs that are due at the same time come out of it in another order than
/// in the original. Many are, as all requests of a frame have one time.
#[derive(Clone, Debug, Default)]
pub(super) struct Queue {
    waiting: Vec<(TimeStamp, KnowledgeKey)>,
}

impl Queue {
    /// The next pair, and when it is due.
    pub(super) fn first(&self) -> Option<(TimeStamp, KnowledgeKey)> {
        self.waiting.first().copied()
    }

    /// Adds a pair that does not wait yet.
    pub(super) fn add(&mut self, due: TimeStamp, key: KnowledgeKey) {
        self.waiting.push((due, key));
        self.move_up(self.waiting.len() - 1);
    }

    /// Lets a pair that waits already come sooner.
    pub(super) fn hurry(&mut self, due: TimeStamp, key: KnowledgeKey) {
        if let Some(place) = self.waiting.iter().position(|&(_, other)| other == key) {
            self.waiting[place].0 = due;
            self.move_up(place);
        }
    }

    /// Takes the first pair out.
    pub(super) fn pop(&mut self) -> Option<KnowledgeKey> {
        if self.waiting.is_empty() {
            return None;
        }
        let (_, key) = self.waiting.swap_remove(0);
        self.move_down();
        Some(key)
    }

    fn move_up(&mut self, mut place: usize) {
        while place > 0 {
            let parent = (place - 1) / 2;
            if !is_later(self.waiting[parent].0, self.waiting[place].0) {
                break;
            }
            self.waiting.swap(parent, place);
            place = parent;
        }
    }

    /// Moves the first pair down until nothing below it is due sooner, or at the same time.
    fn move_down(&mut self) {
        let mut place = 0;
        while place < self.waiting.len() / 2 {
            let left = 2 * place + 1;
            let right = left + 1;
            let is_right_sooner = self.waiting.get(right).is_some_and(|&(due, _)| is_later(self.waiting[left].0, due));
            let child = if is_right_sooner { right } else { left };
            if is_later(self.waiting[child].0, self.waiting[place].0) {
                break;
            }
            self.waiting.swap(child, place);
            place = child;
        }
    }
}

/// How many seconds are left until `due`. Negative if it is over.
pub(super) fn wait(due: TimeStamp, clock: Clock) -> f32 {
    -due.elapsed(clock)
}

/// Whether the first is after the second.
pub(super) fn is_later(first: TimeStamp, second: TimeStamp) -> bool {
    first != second && first.later(second) == first
}
