//! Values that one part of the game knows and others show.
//!
//! Who knows a value keeps it in a [`Fact`] and changes it whenever it likes. Who shows it has a [`Watch`], and asks in
//! its own turn whether there is [news](Watch::news). So neither needs to know the other, there can be any number of
//! both, and somebody who comes late still learns what the value is.
//!
//! The original has a type of event for each of these values, some 130 of them. Here each is a type of its own, and
//! [`Knows`] says where to find its fact.

pub mod saving;
pub mod survival;

use std::marker::PhantomData;

/// A value that others show, if it is known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fact<T> {
    value: Option<T>,
    /// How often it was told. Who has seen it less often has missed something.
    times_told: u64,
}

impl<T> Default for Fact<T> {
    fn default() -> Self {
        Self { value: None, times_told: 1 }
    }
}

impl<T> Fact<T> {
    /// The value, if it is known now.
    pub fn get(&self) -> Option<&T> {
        self.value.as_ref()
    }

    /// Tells everybody the value, also if it is the same as before.
    pub fn tell(&mut self, value: T) {
        self.value = Some(value);
        self.times_told += 1;
    }

    /// Tells everybody the value if it is another one than before, and says whether it is.
    pub fn update(&mut self, value: T) -> bool
    where
        T: PartialEq,
    {
        let is_new = self.value.as_ref() != Some(&value);
        if is_new {
            self.tell(value);
        }
        is_new
    }

    /// Tells everybody that the value is not known, also if it was not before.
    pub fn clear(&mut self) {
        self.value = None;
        self.times_told += 1;
    }

    /// Tells everybody that the value is not known any more, if it was.
    pub fn forget(&mut self) {
        if self.value.is_some() {
            self.clear();
        }
    }
}

/// Somebody who has to know when a [`Fact`] was told.
#[derive(Debug)]
pub struct Watch<T> {
    times_seen: u64,
    fact: PhantomData<fn() -> T>,
}

/// By hand, as `T` need not have one.
impl<T> Default for Watch<T> {
    fn default() -> Self {
        Self { times_seen: 0, fact: PhantomData }
    }
}

impl<T> Watch<T> {
    /// What was told since this was last asked: the value, or that there is none. What came in between is skipped.
    ///
    /// The first time there is always an answer. It has to be the same fact each time.
    pub fn news<'a>(&mut self, fact: &'a Fact<T>) -> Option<Option<&'a T>> {
        let is_news = self.times_seen != fact.times_told;
        self.times_seen = fact.times_told;
        is_news.then(|| fact.get())
    }
}

/// Somebody who has the [`Fact`] about a `T`.
pub trait Knows<T> {
    /// The fact.
    fn fact(&self) -> &Fact<T>;
}

#[cfg(test)]
mod tests {
    use super::{Fact, Watch};

    #[test]
    fn who_comes_late_learns_the_value() {
        let (mut fact, mut early, mut late) = (Fact::default(), Watch::default(), Watch::default());
        assert_eq!(early.news(&fact), Some(None));
        assert_eq!(early.news(&fact), None);
        fact.tell(3);
        assert_eq!(early.news(&fact), Some(Some(&3)));
        assert_eq!(late.news(&fact), Some(Some(&3)));
        assert_eq!((early.news(&fact), late.news(&fact)), (None, None));
    }

    #[test]
    fn only_some_ways_to_tell_look_at_what_was_known() {
        let (mut fact, mut watch) = (Fact::default(), Watch::default());
        assert!(fact.update(1));
        assert_eq!(watch.news(&fact), Some(Some(&1)));
        assert!(!fact.update(1));
        assert_eq!(watch.news(&fact), None);
        fact.tell(1);
        assert_eq!(watch.news(&fact), Some(Some(&1)));

        fact.forget();
        assert_eq!(watch.news(&fact), Some(None));
        fact.forget();
        assert_eq!(watch.news(&fact), None);
        fact.clear();
        assert_eq!(watch.news(&fact), Some(None));
    }
}
