//! Bodies that rest, in groups that wake together.

use crate::BodyKey;

/// A group of bodies that came to rest together. Its number is used again when it has woken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IslandKey(usize);

/// Bodies that rest.
///
/// Islands that touch are connected, and wake together. Waking has two parts: something
/// [marks](Islands::mark) islands at any time, and their bodies are [woken](super::Engine::wake_marked) together, before
/// the next step or as soon as something needs them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Islands {
    islands: Vec<Option<Island>>,
    /// Numbers that can be used again, the last one first.
    free: Vec<IslandKey>,
    marked: Vec<IslandKey>,
}

/// A group of bodies that rest together.
#[derive(Clone, Debug, PartialEq)]
struct Island {
    bodies: Vec<BodyKey>,
    /// The first of those that are connected.
    first: IslandKey,
    /// The next one of them.
    next: Option<IslandKey>,
    is_marked: bool,
}

impl Islands {
    /// Adds an island without bodies.
    pub fn add(&mut self) -> IslandKey {
        let key = self.free.pop().unwrap_or(IslandKey(self.islands.len()));
        let island = Island { bodies: Vec::new(), first: key, next: None, is_marked: false };
        if key.0 == self.islands.len() {
            self.islands.push(Some(island));
        } else {
            self.islands[key.0] = Some(island);
        }
        key
    }

    /// Adds bodies to an island.
    pub fn join(&mut self, key: IslandKey, bodies: &[BodyKey]) {
        if let Some(island) = self.get_mut(key) {
            island.bodies.extend(bodies);
        }
    }

    fn get(&self, key: IslandKey) -> Option<&Island> {
        self.islands.get(key.0)?.as_ref()
    }

    fn get_mut(&mut self, key: IslandKey) -> Option<&mut Island> {
        self.islands.get_mut(key.0)?.as_mut()
    }

    /// The first of the islands that one is connected with.
    pub fn first(&self, key: IslandKey) -> IslandKey {
        self.get(key).map_or(key, |island| island.first)
    }

    /// An island and those after it that it is connected with.
    fn from(&self, key: IslandKey) -> impl Iterator<Item = IslandKey> {
        std::iter::successors(Some(key), |key| self.get(*key)?.next)
    }

    /// Lets two islands wake together from now on.
    pub fn connect(&mut self, one: IslandKey, other: IslandKey) {
        let [one, other] = [self.first(one), self.first(other)];
        if one == other {
            return;
        }
        let is_marked = [one, other].iter().any(|key| self.is_marked(*key));
        let last = self.from(one).last().unwrap_or(one);
        let others: Vec<_> = self.from(other).collect();
        if let Some(last) = self.get_mut(last) {
            last.next = Some(other);
        }
        for key in others {
            if let Some(island) = self.get_mut(key) {
                island.first = one;
            }
        }
        if is_marked {
            self.mark(one);
        }
    }

    /// Whether an island is about to wake.
    pub fn is_marked(&self, key: IslandKey) -> bool {
        self.get(key).is_some_and(|island| island.is_marked)
    }

    /// Says that an island has to wake, with all that it is connected with.
    pub fn mark(&mut self, key: IslandKey) {
        for key in self.from(self.first(key)).collect::<Vec<_>>() {
            if let Some(island) = self.get_mut(key).filter(|island| !island.is_marked) {
                island.is_marked = true;
                self.marked.push(key);
            }
        }
    }

    /// Takes all marked islands away, and returns the bodies of each in the order in which they were marked.
    pub fn take_marked(&mut self) -> Vec<Vec<BodyKey>> {
        let marked = std::mem::take(&mut self.marked);
        let bodies =
            marked.iter().map(|key| self.islands[key.0].take().map(|island| island.bodies).unwrap_or_default());
        let bodies = bodies.collect();
        self.free.extend(marked);
        bodies
    }

    /// All bodies that were added to islands which still rest, in an order that is the same in each run. Some may not be
    /// in the world any more.
    pub fn bodies(&self) -> impl Iterator<Item = BodyKey> {
        self.islands.iter().flatten().flat_map(|island| &island.bodies).copied()
    }
}

#[cfg(test)]
mod tests {
    use slotmap::SlotMap;

    use super::*;

    #[test]
    fn connected_islands_wake_together() {
        let mut keys = SlotMap::<BodyKey, ()>::with_key();
        let bodies: [BodyKey; 4] = std::array::from_fn(|_| keys.insert(()));
        let mut islands = Islands::default();
        let added = bodies.map(|body| {
            let island = islands.add();
            islands.join(island, &[body]);
            island
        });
        islands.connect(added[1], added[0]);
        islands.connect(added[3], added[0]);
        islands.connect(added[0], added[1]);
        assert_eq!(added.map(|key| islands.first(key)), [added[3], added[3], added[2], added[3]]);
        islands.mark(added[0]);
        islands.mark(added[1]);
        assert_eq!(added.map(|key| islands.is_marked(key)), [true, true, false, true]);
        assert_eq!(islands.take_marked(), [[bodies[3]], [bodies[1]], [bodies[0]]]);
        assert_eq!(islands.bodies().collect::<Vec<_>>(), [bodies[2]]);
        // Numbers are used again.
        assert_eq!(
            [islands.add(), islands.add(), islands.add(), islands.add()],
            [added[0], added[1], added[3], IslandKey(4)]
        );
    }

    #[test]
    fn what_is_connected_with_a_marked_island_wakes_too() {
        let mut islands = Islands::default();
        let [one, other] = [islands.add(), islands.add()];
        islands.mark(other);
        islands.connect(one, other);
        assert!(islands.is_marked(one));
    }
}
