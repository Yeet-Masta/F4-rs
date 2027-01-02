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

/// Whether this is what happened last.
pub fn was(what: &str) -> bool {
    EVENTS.with_borrow(|events| events.last().is_some_and(|event| event.what == what))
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
///
/// Who turns slowly walks on a circle with a radius of up to 34,000 units, and who has to be somewhere in an instant on one
/// of 100,000. Places on it come from the difference of two such numbers, of which the last bit is 0.008 units, after
/// several steps that are not in the same order. Nothing else here is off by that much. Angles never are, so this is only
/// for what is larger than they can be.
pub fn is_close(ours: f32, theirs: f32) -> bool {
    let size = ours.abs().max(theirs.abs());
    let tolerance = if size > std::f32::consts::TAU { 0.05 } else { 1e-3 };
    ours == theirs || (ours - theirs).abs() <= tolerance + size * 2e-6
}

/// Whether two events are the same.
fn is_same(ours: &Event, theirs: &Event) -> bool {
    ours.what == theirs.what
        && ours.numbers.len() == theirs.numbers.len()
        && ours.numbers.iter().zip(&theirs.numbers).all(|(&ours, &theirs)| is_close(ours, theirs))
}

/// Compares what happened on both sides.
pub fn compare(ours: &[Event], theirs: &[Event], context: &str) {
    let same = ours.iter().zip(theirs).take_while(|(ours, theirs)| is_same(ours, theirs)).count();
    let names = |events: &[Event]| events.iter().map(|event| event.what.clone()).collect::<Vec<_>>().join(", ");
    assert!(
        same == ours.len() && same == theirs.len(),
        "{context}\n ours: {:?}\n theirs: {:?}\n all of ours: {}\n all of theirs: {}",
        ours.get(same),
        theirs.get(same),
        names(ours),
        names(theirs)
    );
}
