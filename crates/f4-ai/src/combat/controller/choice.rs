//! One of several things that want to have a say.

/// Several things of which one counts: the one with the highest rank.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice<K> {
    /// All of them, in the order in which they came.
    all: Vec<K>,
    best: Option<K>,
}

impl<K> Default for Choice<K> {
    fn default() -> Self {
        Self { all: Vec::new(), best: None }
    }
}

impl<K: Copy + PartialEq> Choice<K> {
    pub(super) fn from_saved(all: Vec<K>, best: Option<K>) -> Self {
        Self { all, best }
    }

    /// All of them.
    pub fn all(&self) -> &[K] {
        &self.all
    }

    /// The one that counts, if any does.
    pub fn best(&self) -> Option<K> {
        self.best
    }

    /// Adds one, which counts after the next [`choose`](Self::choose) at the earliest.
    pub fn add(&mut self, key: K) {
        self.all.push(key);
    }

    /// Takes one away. Says whether it was the one that counted, and then none does until the next
    /// [`choose`](Self::choose). For a view or an area that has to follow at once.
    pub fn remove(&mut self, key: K) -> bool {
        if let Some(index) = self.all.iter().position(|&other| other == key) {
            self.all.remove(index);
        }
        let was_best = self.best == Some(key);
        if was_best {
            self.best = None;
        }
        was_best
    }

    /// Chooses the one with the highest rank, and of equal ones the first. Ranks of 0 and `None` do not count. Says
    /// whether it is another one than before.
    pub fn choose(&mut self, rank: impl FnMut(K) -> Option<u32>) -> bool {
        let best = highest(&self.all, rank);
        let is_changed = self.best != best;
        self.best = best;
        is_changed
    }

    /// Puts them in the order of their ranks, the highest first, and takes the first one that gives an answer.
    ///
    /// Equal ones do not keep their order: it is the same as in the original, whose way of sorting decides it.
    pub fn first_with<T>(&mut self, rank: impl Fn(K) -> u32, mut answer: impl FnMut(K) -> Option<T>) -> Option<T> {
        sort(&mut self.all, &rank);
        self.best = None;
        let (best, answer) = self.all.iter().find_map(|&key| Some((key, answer(key)?)))?;
        self.best = Some(best);
        Some(answer)
    }
}

/// The first of those with the highest rank above 0.
pub(super) fn highest<K: Copy>(all: &[K], mut rank: impl FnMut(K) -> Option<u32>) -> Option<K> {
    let mut best = None;
    for &key in all {
        let rank = rank(key).unwrap_or(0);
        if rank > best.map_or(0, |(_, rank)| rank) {
            best = Some((key, rank));
        }
    }
    best.map(|(key, _)| key)
}

/// Sorts from the highest to the lowest rank, with the first one of each part as its middle.
fn sort<K: Copy>(keys: &mut [K], rank: &impl Fn(K) -> u32) {
    let Some(last) = keys.len().checked_sub(1).filter(|&last| last > 0) else { return };
    let pivot = rank(keys[0]);
    let (mut left, mut right) = (0, last);
    while left < right {
        while left < right && rank(keys[right]) < pivot {
            right -= 1;
        }
        while left < right && rank(keys[left]) >= pivot {
            left += 1;
        }
        keys.swap(left, right);
    }
    keys.swap(0, right);
    let (higher, lower) = keys.split_at_mut(right);
    sort(higher, rank);
    sort(&mut lower[1..], rank);
}

#[cfg(test)]
mod tests {
    use super::Choice;

    #[test]
    fn the_first_of_the_highest_counts() {
        let mut choice = Choice::default();
        ['a', 'b', 'c', 'd'].into_iter().for_each(|key| choice.add(key));
        let rank = |key| match key {
            'a' => Some(0),
            'b' | 'c' => Some(2),
            _ => None,
        };
        assert!(choice.choose(rank));
        assert_eq!(choice.best(), Some('b'));
        assert!(!choice.choose(rank));
        assert!(!choice.remove('a') && choice.remove('b'));
        assert_eq!((choice.best(), choice.all()), (None, ['c', 'd'].as_slice()));
    }

    #[test]
    fn the_highest_with_an_answer_is_taken() {
        let mut choice = Choice::default();
        [1, 3, 2].into_iter().for_each(|key| choice.add(key));
        let answer = choice.first_with(|key| key, |key| (key < 3).then_some(key * 10));
        assert_eq!((answer, choice.best(), choice.all()), (Some(20), Some(2), [3, 2, 1].as_slice()));
    }
}
