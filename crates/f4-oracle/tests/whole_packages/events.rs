//! What people do in the made-up world, in its order, on both sides.

use std::cell::RefCell;

use f4_ai::packages::{
    places::Area,
    tree::whole::{Deed, Journey},
};

/// Something that somebody did.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Deed(Deed),
    /// They asked for a way: this one, or this one again. The last number is that of the way, or 0 if it was refused.
    Go(Box<Journey>, u32),
    /// The same for one that begins where they are after so many seconds.
    GoSoon(Box<Journey>, f32, u32),
    /// They look for a way while they are still on another one.
    LooksFor(Box<Journey>, u32),
    /// They take another way with so many points, which joins the one before at a place.
    ChangesTo(Box<Journey>, u32, Option<f32>, u32),
    /// Something with an answer, with its numbers.
    Did(&'static str, Vec<f32>),
    /// A guard warns somebody, as they came near to a thing: whether only some are suspected, and the areas.
    Warns(Option<usize>, Option<usize>, bool, Box<[Option<Area>; 4]>),
    /// The step with this number begins, or ends.
    Begins(u32),
    Ends(u32),
}

thread_local! {
    static THEIRS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
}

/// Notes what somebody does in the game.
pub fn note(event: Event) {
    THEIRS.with_borrow_mut(|events| events.push(event));
}

pub fn deed(deed: Deed) {
    note(Event::Deed(deed));
}

pub fn did(what: &'static str, numbers: &[f32]) {
    note(Event::Did(what, numbers.to_vec()));
}

/// Everything that happened in the game since the last time.
pub fn take() -> Vec<Event> {
    THEIRS.take()
}

/// Whether this is what happened last in the game.
pub fn was(deed: &Deed) -> bool {
    THEIRS.with_borrow(|events| matches!(events.last(), Some(Event::Deed(last)) if last == deed))
}

/// Whether two numbers are the same but for the last digits.
pub fn is_close(ours: f32, theirs: f32) -> bool {
    ours == theirs || (ours - theirs).abs() <= 1e-3 + ours.abs().max(theirs.abs()) * 2e-6
}

/// Whether two texts are the same but for the last digits of their numbers.
fn is_same(ours: &str, theirs: &str) -> bool {
    let parts = |text: &str| -> Vec<String> {
        let is_number = |letter: char| letter.is_ascii_digit() || matches!(letter, '.' | '-');
        let mut parts: Vec<String> = Vec::new();
        let mut was_number = None;
        for letter in text.chars() {
            if was_number != Some(is_number(letter)) {
                parts.push(String::new());
                was_number = Some(is_number(letter));
            }
            parts.last_mut().unwrap().push(letter);
        }
        parts
    };
    let (ours, theirs) = (parts(ours), parts(theirs));
    ours.len() == theirs.len()
        && ours.iter().zip(&theirs).all(|(ours, theirs)| {
            ours == theirs
                || match (ours.parse::<f32>(), theirs.parse::<f32>()) {
                    (Ok(ours), Ok(theirs)) => is_close(ours, theirs),
                    _ => false,
                }
        })
}

/// Compares what happened on both sides.
pub fn compare(ours: &[Event], theirs: &[Event], context: &dyn Fn() -> String) {
    let pairs = ours.iter().zip(theirs);
    let same =
        pairs.take_while(|(ours, theirs)| ours == theirs || is_same(&format!("{ours:?}"), &format!("{theirs:?}")));
    let same = same.count();
    if same == ours.len() && same == theirs.len() {
        return;
    }
    let texts = |events: &[Event]| events.iter().map(|event| format!("  {event:?}")).collect::<Vec<_>>().join("\n");
    panic!("{}\n {same} are the same\n ours:\n{}\n theirs:\n{}\n", context(), texts(ours), texts(theirs),);
}
