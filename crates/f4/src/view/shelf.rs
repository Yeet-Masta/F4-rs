//! Things that many need, and that are made once.

use std::{
    collections::HashMap,
    hash::Hash,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
};

/// What was made, each for a key. Several threads can ask at once: the first one that needs something makes it, and the
/// others wait for that.
///
/// Whoever asks says for which visit it is. Visits have growing numbers, so what was last needed by an early one can be
/// [forgotten](Self::forget_before) at some time.
pub struct Shelf<K, T>(Mutex<HashMap<K, Place<T>>>);

struct Place<T> {
    value: Arc<OnceLock<T>>,
    last_visit: u64,
}

impl<K, T> Default for Shelf<K, T> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<K: Eq + Hash, T: Clone> Shelf<K, T> {
    /// What there is for a key. If nobody has asked for it yet, it is made now.
    pub fn get(&self, key: K, visit: u64, make: impl FnOnce() -> T) -> T {
        let value = {
            let mut places = self.places();
            let place = places.entry(key).or_insert_with(|| Place { value: Arc::default(), last_visit: visit });
            place.last_visit = place.last_visit.max(visit);
            place.value.clone()
        };
        // Others can look for other things meanwhile.
        value.get_or_init(make).clone()
    }

    /// Forgets what was not needed by this visit or a later one.
    pub fn forget_before(&self, visit: u64) {
        self.places().retain(|_, place| place.last_visit >= visit);
    }

    fn places(&self) -> MutexGuard<'_, HashMap<K, Place<T>>> {
        // Nothing is half done if somebody panics while they have the lock.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    #[test]
    fn things_are_made_once_until_they_are_forgotten() {
        let shelf = Shelf::default();
        let made = Mutex::new(Vec::new());
        let get = |key: &'static str, visit| {
            shelf.get(key, visit, || {
                made.lock().unwrap().push(key);
                (key != "broken").then_some(key.len())
            })
        };
        thread::scope(|scope| (0..8).for_each(|_| drop(scope.spawn(|| assert_eq!(get("wall", 1), Some(4))))));
        assert_eq!(
            [get("broken", 1), get("broken", 2), get("floor", 2), get("wall", 3)],
            [None, None, Some(5), Some(4)]
        );
        // An earlier visit that is late does not count against a later one.
        get("wall", 1);
        shelf.forget_before(3);
        get("wall", 4);
        get("floor", 4);
        assert_eq!(*made.lock().unwrap(), ["wall", "broken", "floor", "floor"]);
    }
}
