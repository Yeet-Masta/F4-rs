//! A hash table with the order of the original's.
//!
//! If a grid has too little power, the order in which things get it decides who stays without. The original takes them
//! in the order of its hash tables, so that has to be the same: a settlement would look different otherwise.

use std::{iter, mem};

use f4_core::crc::crc32;
use f4_forms::FormId;

/// What a [`Table`] finds things by.
pub trait Key: Copy + Eq {
    /// Decides where in the table it is.
    fn checksum(self) -> u32;
}

impl Key for FormId {
    fn checksum(self) -> u32 {
        crc32(0, self.0.to_le_bytes())
    }
}

/// Things with keys, in an order that depends on the keys and on what came and went before.
///
/// Things whose checksums lead to the same place form a chain. The first is at that place, the others where there was
/// room.
#[derive(Clone, Debug)]
pub struct Table<K, V> {
    /// As many as a power of two, or none.
    slots: Vec<Option<Slot<K, V>>>,
    count: usize,
    /// Where the last free place was found. The search goes down from there.
    last_free: usize,
}

#[derive(Clone, Debug)]
struct Slot<K, V> {
    key: K,
    value: V,
    /// Where the chain goes on.
    next: Option<usize>,
}

impl<K, V> Default for Table<K, V> {
    fn default() -> Self {
        Self { slots: Vec::new(), count: 0, last_free: 0 }
    }
}

impl<K: Key, V> Table<K, V> {
    /// How many things there are.
    pub fn len(&self) -> usize {
        self.count
    }

    /// Whether there is nothing.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// All things in their order.
    pub fn iter(&self) -> impl Iterator<Item = (K, &V)> {
        self.slots.iter().flatten().map(|slot| (slot.key, &slot.value))
    }

    /// Takes the table apart.
    pub fn into_things(self) -> impl Iterator<Item = (K, V)> {
        self.slots.into_iter().flatten().map(|slot| (slot.key, slot.value))
    }

    /// The thing with this key.
    pub fn get(&self, key: K) -> Option<&V> {
        self.find(key).and_then(|place| self.slots[place].as_ref()).map(|slot| &slot.value)
    }

    /// The thing with this key, to change it.
    pub fn get_mut(&mut self, key: K) -> Option<&mut V> {
        self.find(key).and_then(|place| self.slots[place].as_mut()).map(|slot| &mut slot.value)
    }

    /// Adds a thing, or replaces the one with this key.
    pub fn insert(&mut self, key: K, value: V) {
        match self.get_mut(key) {
            Some(old) => *old = value,
            None => self.add(key, value),
        }
    }

    /// Takes out the thing with this key.
    pub fn remove(&mut self, key: K) -> Option<V> {
        self.take(self.find(key)?).map(|(_, value)| value)
    }

    /// Takes out all things that `wanted` chooses by their keys, in the order in which the original does.
    pub fn extract(&mut self, mut wanted: impl FnMut(K) -> bool) -> Vec<(K, V)> {
        let mut taken = Vec::new();
        let mut place = 0;
        while let Some(slot) = self.slots.get(place) {
            let Some(slot) = slot.as_ref().filter(|slot| wanted(slot.key)) else {
                place += 1;
                continue;
            };
            // The next one of the chain moves here. It is looked at now, unless that has happened already.
            let has_new = slot.next.is_some_and(|next| next > place);
            taken.extend(self.take(place));
            place += usize::from(!has_new);
        }
        taken
    }

    /// The place where things with this key begin. There have to be places.
    fn home(&self, key: K) -> usize {
        key.checksum() as usize & (self.slots.len() - 1)
    }

    /// The places of the chain that a key belongs to.
    fn chain(&self, key: K) -> impl Iterator<Item = usize> {
        let first = (!self.slots.is_empty()).then(|| self.home(key));
        iter::successors(first, |&place| self.slots[place].as_ref()?.next)
    }

    fn find(&self, key: K) -> Option<usize> {
        self.chain(key).find(|&place| self.slots[place].as_ref().is_some_and(|slot| slot.key == key))
    }

    /// Adds a thing whose key is not there yet.
    fn add(&mut self, key: K, value: V) {
        let new = Slot { key, value, next: None };
        if self.slots.is_empty() {
            self.grow();
        }
        let home = self.home(key);
        let Some(resident) = self.slots[home].as_ref().map(|slot| slot.key) else {
            self.slots[home] = Some(new);
            self.count += 1;
            return;
        };
        let Some(free) = self.take_free_place() else {
            self.grow();
            return self.add(key, new.value);
        };
        self.count += 1;
        if self.home(resident) == home {
            // It comes second in the chain.
            if let Some(first) = &mut self.slots[home] {
                let next = first.next.replace(free);
                self.slots[free] = Some(Slot { next, ..new });
            }
        } else {
            // What is there belongs to another chain, and has to make room.
            let before = self.chain(resident).find(|&place| self.next(place) == Some(home));
            if let Some(slot) = before.and_then(|place| self.slots[place].as_mut()) {
                slot.next = Some(free);
            }
            self.slots[free] = self.slots[home].replace(new);
        }
    }

    fn next(&self, place: usize) -> Option<usize> {
        self.slots[place].as_ref()?.next
    }

    /// Looks for a free place, downwards and around the end.
    fn take_free_place(&mut self) -> Option<usize> {
        if self.count == self.slots.len() {
            return None;
        }
        loop {
            self.last_free = self.last_free.wrapping_sub(1) & (self.slots.len() - 1);
            if self.slots[self.last_free].is_none() {
                return Some(self.last_free);
            }
        }
    }

    /// Makes twice as much room. Everything gets a new place.
    fn grow(&mut self) {
        const SMALLEST: usize = 8;
        let size = if self.slots.is_empty() { SMALLEST } else { self.slots.len() * 2 };
        let old = mem::replace(&mut self.slots, iter::repeat_with(|| None).take(size).collect());
        self.count = 0;
        self.last_free = size;
        for slot in old.into_iter().flatten() {
            self.add(slot.key, slot.value);
        }
    }

    /// Takes out what is at this place. The next one of its chain moves there.
    fn take(&mut self, place: usize) -> Option<(K, V)> {
        let key = self.slots[place].as_ref()?.key;
        let before = self.chain(key).find(|&before| self.next(before) == Some(place));
        let slot = self.slots[place].take()?;
        self.count -= 1;
        if let Some(next) = slot.next {
            self.slots[place] = self.slots[next].take();
        } else if let Some(before) = before.and_then(|place| self.slots[place].as_mut()) {
            before.next = None;
        }
        Some((slot.key, slot.value))
    }
}

#[cfg(test)]
mod tests {
    use f4_core::random::Random;
    use f4_forms::FormId;

    use super::{Key, Table};

    /// A key that is its own checksum.
    impl Key for u32 {
        fn checksum(self) -> u32 {
            self
        }
    }

    fn keys(table: &Table<u32, ()>) -> Vec<u32> {
        table.iter().map(|(key, ())| key).collect()
    }

    fn table(keys: impl IntoIterator<Item = u32>) -> Table<u32, ()> {
        let mut table = Table::default();
        keys.into_iter().for_each(|key| table.insert(key, ()));
        table
    }

    #[test]
    fn things_that_want_the_same_place_go_to_the_end() {
        assert_eq!(keys(&table([1, 9, 17])), [1, 17, 9]);
    }

    #[test]
    fn a_stranger_makes_room() {
        // 9 went to the place of 7.
        assert_eq!(keys(&table([1, 9, 7])), [1, 9, 7]);
        assert_eq!(table([1, 9, 7]).slots[6].as_ref().map(|slot| slot.key), Some(9));
    }

    #[test]
    fn the_next_one_moves_up() {
        let mut table = table([1, 9, 17]);
        assert!(table.remove(1).is_some());
        assert_eq!(table.slots[1].as_ref().map(|slot| slot.key), Some(17));
        assert!(table.remove(9).is_some() && table.remove(1).is_none());
        assert_eq!(keys(&table), [17]);
    }

    #[test]
    fn everything_is_found_whatever_came_and_went() {
        let mut random = Random::new(1);
        let mut table = Table::default();
        let mut expected = std::collections::BTreeMap::new();
        for step in 0..5_000 {
            let key = FormId(random.below(300));
            if random.below(3) == 0 {
                assert_eq!(table.remove(key), expected.remove(&key));
            } else {
                table.insert(key, step);
                expected.insert(key, step);
            }
            if random.below(500) == 0 {
                let mut taken = table.extract(|key| key.0 % 3 == 0);
                taken.sort();
                assert_eq!(taken, expected.extract_if(.., |key, _| key.0 % 3 == 0).collect::<Vec<_>>());
            }
            assert_eq!(table.len(), expected.len());
        }
        let mut all: Vec<_> = table.iter().map(|(key, &step)| (key, step)).collect();
        all.sort();
        assert_eq!(all, expected.into_iter().collect::<Vec<_>>());
    }
}
