//! Who wants to know whether a path was found.

use std::collections::BTreeMap;

/// Those who wait for the answers to requests for paths. `K` tells one request from another.
#[derive(Clone, Debug)]
pub struct Listeners<K> {
    waiting: BTreeMap<K, Vec<u32>>,
    next: u32,
}

/// An answer for somebody who waited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answer {
    /// The number that they got.
    pub listener: u32,
    /// Whether there is a path.
    pub is_found: bool,
}

impl<K> Default for Listeners<K> {
    fn default() -> Self {
        Self { waiting: BTreeMap::new(), next: 0 }
    }
}

impl<K: Ord> Listeners<K> {
    /// Waits for the answer to a request. Gives the number with which it will come.
    pub fn add(&mut self, request: K) -> u32 {
        let number = self.next;
        self.next = self.next.wrapping_add(1);
        self.waiting.entry(request).or_default().push(number);
        number
    }

    /// The answers for all who wait for a request, in the order in which they came. Nobody waits for it after that.
    pub fn answer(&mut self, request: &K, is_found: bool) -> Vec<Answer> {
        let waiting = self.waiting.remove(request).unwrap_or_default();
        waiting.into_iter().map(|listener| Answer { listener, is_found }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_gets_an_answer_once() {
        let mut listeners = Listeners::default();
        assert_eq!([listeners.add("a"), listeners.add("b"), listeners.add("a")], [0, 1, 2]);
        let answers = listeners.answer(&"a", true);
        assert_eq!(answers, [0, 2].map(|listener| Answer { listener, is_found: true }));
        assert_eq!(listeners.answer(&"a", false), []);
    }
}
