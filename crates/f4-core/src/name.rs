//! Names that are compared often: editor IDs, bones, animation events, script variables.

use std::{
    collections::HashMap,
    fmt,
    hash::{Hash, Hasher},
    ops::Deref,
    ptr,
    sync::{LazyLock, PoisonError, RwLock},
};

/// A name for which upper and lower case are the same.
///
/// Copying and comparing names costs as much as copying and comparing a pointer, as equal names
/// share one text. That text has the spelling that was used first:
///
/// ```
/// use f4_core::name::Name;
///
/// assert_eq!(Name::new("WeaponFire"), Name::new("weaponfire"));
/// assert_eq!(&*Name::new("weaponfire"), "WeaponFire");
/// ```
///
/// Only the letters A to Z have two cases here. The text is never freed, so do not make names of
/// text without limit, such as what a player types.
#[derive(Clone, Copy)]
pub struct Name(&'static str);

/// All names that there are.
static NAMES: LazyLock<RwLock<HashMap<AnyCase<'static>, Name>>> = LazyLock::new(RwLock::default);

impl Name {
    /// The name that is spelled like `text`, in any case.
    pub fn new(text: &str) -> Self {
        // A panic cannot leave the set half changed, so a poisoned lock is still good.
        if let Some(name) = NAMES.read().unwrap_or_else(PoisonError::into_inner).get(&AnyCase(text)) {
            return *name;
        }
        let mut names = NAMES.write().unwrap_or_else(PoisonError::into_inner);
        // Another thread may have added it between the two locks.
        if let Some(name) = names.get(&AnyCase(text)) {
            return *name;
        }
        let text = Box::leak(Box::from(text));
        names.insert(AnyCase(text), Self(text));
        Self(text)
    }

    /// All names that were made until now, by the alphabet. This is for finding out what fills the memory, and takes a
    /// while.
    pub fn all() -> Vec<Self> {
        let mut names: Vec<_> = NAMES.read().unwrap_or_else(PoisonError::into_inner).values().copied().collect();
        names.sort_unstable_by_key(|name| name.0);
        names
    }
}

impl PartialEq for Name {
    fn eq(&self, other: &Self) -> bool {
        ptr::eq(self.0, other.0)
    }
}

impl Eq for Name {}

impl Hash for Name {
    fn hash<H: Hasher>(&self, state: &mut H) {
        ptr::hash(self.0, state);
    }
}

impl Deref for Name {
    type Target = str;

    fn deref(&self) -> &str {
        self.0
    }
}

impl fmt::Debug for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.0, f)
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.0, f)
    }
}

/// Text that is equal to the same text in another case.
struct AnyCase<'a>(&'a str);

impl PartialEq for AnyCase<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.0.eq_ignore_ascii_case(other.0)
    }
}

impl Eq for AnyCase<'_> {}

impl Hash for AnyCase<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for letter in self.0.bytes() {
            state.write_u8(letter.to_ascii_lowercase());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::Name;

    #[test]
    fn threads_get_the_same_name() {
        let names: Vec<Name> = thread::scope(|scope| {
            let threads: Vec<_> = (0..8).map(|_| scope.spawn(|| Name::new("made by eight threads"))).collect();
            threads.into_iter().map(|thread| thread.join().unwrap()).collect()
        });
        assert!(names.iter().all(|&name| name == Name::new("MADE by eight threads")));
    }

    #[test]
    fn all_names_are_known_once() {
        let made = ["ListedB", "listedA", "LISTEDB"].map(Name::new);
        let listed: Vec<_> = Name::all().into_iter().filter(|name| made.contains(name)).collect();
        assert_eq!(listed, [made[0], made[1]]);
    }

    #[test]
    fn different_names_differ() {
        assert_ne!(Name::new(""), Name::new("a"));
        assert_ne!(Name::new("\u{e0}"), Name::new("\u{c0}"));
    }
}
