//! The names of events and variables, and the numbers that stand for them while a graph runs.

use std::collections::HashMap;

use f4_core::name::Name;

/// An event by its number among those of a character.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct EventId(pub u32);

/// An event by its number among those of a [`Family`](super::family::Family). Graphs that are added count their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct LocalEvent(pub u32);

/// A variable by its number among those of a [`Family`](super::family::Family).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct LocalVariable(pub u32);

/// Names with their numbers.
///
/// Files tell names with other capitals apart, so that `readyState` and `ReadyState` have two numbers. Whoever asks by
/// name from outside gets the last one, as in the original.
#[derive(Clone, Debug, Default)]
pub(super) struct Names {
    names: Vec<Box<str>>,
    exact: HashMap<Box<str>, u32>,
    any_case: HashMap<Name, u32>,
}

impl Names {
    /// The number of a name of a file, which is a new one if the name is.
    pub fn add(&mut self, name: &str) -> u32 {
        if let Some(&number) = self.exact.get(name) {
            return number;
        }
        let number = self.names.len() as u32; // files cannot have that many
        self.names.push(name.into());
        self.exact.insert(name.into(), number);
        self.any_case.insert(Name::new(name), number);
        number
    }

    /// The number of a name that is spelled exactly like this.
    pub fn exactly(&self, name: &str) -> Option<u32> {
        self.exact.get(name).copied()
    }

    /// The number of a name in any case.
    pub fn find(&self, name: &str) -> Option<u32> {
        self.any_case.get(&Name::new(name)).copied()
    }

    pub fn name(&self, number: u32) -> Option<&str> {
        self.names.get(number as usize).map(|name| &**name)
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.names.iter().map(|name| &**name)
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_spelling_answers_from_outside() {
        let mut names = Names::default();
        assert_eq!([names.add("readyState"), names.add("other"), names.add("ReadyState")], [0, 1, 2]);
        assert_eq!(names.add("readyState"), 0);
        assert_eq!(names.find("READYSTATE"), Some(2));
        assert_eq!(names.exactly("readyState"), Some(0));
        assert_eq!(names.exactly("READYSTATE"), None);
        assert_eq!(names.name(1), Some("other"));
        assert_eq!(names.len(), 3);
    }
}
