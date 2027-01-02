//! What happens in a test: what is asked of the world and what people do, in its order, on both sides.

use std::cell::{Cell, RefCell};

use f4_core::random::Random;

/// Something that was asked or done, with its numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub what: String,
    pub numbers: Vec<f32>,
}

thread_local! {
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
    static SEED: Cell<u32> = const { Cell::new(0) };
}

/// Forgets all events. Answers follow from the seed from now on.
pub fn begin(seed: u32) {
    EVENTS.take();
    SEED.set(seed);
}

/// Gives all events since the beginning, or since the last time.
pub fn take() -> Vec<Event> {
    EVENTS.take()
}

pub fn did(what: impl Into<String>, numbers: impl IntoIterator<Item = f32>) {
    let event = Event { what: what.into(), numbers: numbers.into_iter().collect() };
    EVENTS.with_borrow_mut(|events| events.push(event));
}

/// Notes a question, and gives the choices for its answer. They follow from the seed, and from what was asked before.
pub fn asked(what: &str, numbers: impl IntoIterator<Item = f32>) -> Random {
    did(what, numbers);
    let count = EVENTS.with_borrow(|events| events.iter().filter(|event| event.what == what).count()) as u32;
    let letters = what.bytes().fold(7_u32, |sum, letter| sum.wrapping_mul(31).wrapping_add(letter.into()));
    let mut random = Random::new(SEED.get().wrapping_mul(7919) ^ letters.wrapping_add(count.wrapping_mul(104_729)));
    random.number();
    random
}

/// Whether two numbers are the same, but for what is lost on different ways to the same sum.
pub fn is_close(ours: f32, theirs: f32) -> bool {
    ours == theirs || (ours - theirs).abs() <= 1e-3 + ours.abs().max(theirs.abs()) * 2e-6
}

/// Compares what happened on both sides.
pub fn compare(ours: &[Event], theirs: &[Event], context: &str) {
    let same = ours.len() == theirs.len()
        && ours.iter().zip(theirs).all(|(ours, theirs)| {
            ours.what == theirs.what
                && ours.numbers.len() == theirs.numbers.len()
                && ours.numbers.iter().zip(&theirs.numbers).all(|(&ours, &theirs)| is_close(ours, theirs))
        });
    assert!(same, "{context}\n ours: {ours:?}\n theirs: {theirs:?}");
}
