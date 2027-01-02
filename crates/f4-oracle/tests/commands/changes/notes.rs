//! What a command does and prints, noted in the same words for both sides.

use std::{cell::RefCell, sync::LazyLock};

use f4_forms::{FormId, Link};
use f4_gameplay::commands::people::Deed;
use f4_world::{ActorKey, Reference, ReferenceKey, References};

use crate::facts;

/// What one side did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notes {
    pub deeds: Vec<Deed>,
    pub lines: Vec<String>,
}

thread_local! {
    static NOTES: RefCell<Notes> = RefCell::default();
}

/// What was noted since the last time, and forgets it.
pub fn take() -> Notes {
    NOTES.take()
}

pub fn note(deed: Deed) {
    NOTES.with_borrow_mut(|notes| notes.deeds.push(deed));
}

pub fn print(line: String) {
    NOTES.with_borrow_mut(|notes| notes.lines.push(line));
}

/// How many deeds were done so far. What can change because of them depends on it, in the same way for both sides.
pub fn done() -> u32 {
    NOTES.with_borrow(|notes| notes.deeds.len() as u32)
}

/// Whether the last deed worked.
pub fn works() -> bool {
    const KEY: usize = 0x501;
    facts::whether(KEY, done(), 0)
}

/// Keys for everybody and everything in the made-up world.
pub static WORLD: LazyLock<References> = LazyLock::new(|| {
    let mut references = References::default();
    for number in facts::references() {
        let id = FormId(number);
        references.add(if facts::is_actor(number) { Reference::actor(id) } else { Reference::object(id) }).unwrap();
    }
    references
});

pub fn thing(number: u32) -> ReferenceKey {
    WORLD.key(FormId(number)).unwrap_or_else(|| panic!("{number:#x} is not in the world"))
}

pub fn actor(number: u32) -> ActorKey {
    WORLD.actor(thing(number)).unwrap_or_else(|| panic!("{number:#x} is no actor"))
}

/// For nothing, which has the number 0.
pub fn some<T>(number: u32, find: impl FnOnce(u32) -> T) -> Option<T> {
    (number != 0).then(|| find(number))
}

pub fn link<T>(number: u32) -> Link<T> {
    Link::new(FormId(number))
}

/// The name that everything has in lines.
pub fn name(number: u32) -> String {
    format!("n{number:x}")
}
