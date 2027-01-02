//! What scripts asked for and the game does later in the frame, when nobody is in the middle of something.
//!
//! A function such as `ObjectReference.MoveTo` only notes down what it has to do, and the script waits. The
//! [frame](super::frame) then does it at one of two [places](Line). What does not fit into the time that there is, is
//! done in a later frame.

use std::{collections::VecDeque, error::Error, fmt, mem};

use f4_script::{StackId, Value};

/// When in a frame something is done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// Before all else. Only spells that scripts cast are here. Nothing of it happens while a menu stops the game.
    Casts,
    /// After that. Everything else is here: what moves, appears, disappears, or changes an inventory.
    Changes,
}

/// Something that a script asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct PutOff<D> {
    /// The script that asked. Saves have it, also if the script does not wait.
    pub stack: StackId,
    /// What it asked for.
    pub deed: D,
}

/// What came out of something that was put off.
#[derive(Clone, Debug, PartialEq)]
pub enum Done {
    /// It is not over yet, as if a model still has to be loaded. It is tried again in the next frame.
    NotYet,
    /// It is over, and the script goes on with this.
    Answer(Value),
    /// It is over, and no script waits for it.
    Unnoticed,
}

/// There is no room for more. The function of the game then has to say that it could not begin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Full;

impl fmt::Display for Full {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("too much is put off already")
    }
}

impl Error for Full {}

/// All that is put off, of any kind `D`.
#[derive(Clone, Debug, PartialEq)]
pub struct Later<D> {
    casts: Waiting<D>,
    changes: Waiting<D>,
}

/// What is put off for one place in the frame.
///
/// There are two queues, and each frame swaps them. So what is put off meanwhile waits for the next frame. If a frame does
/// not get through its queue, the rest of it waits until the other one had its turn, and what comes in the meantime is
/// added behind that rest.
#[derive(Clone, Debug, PartialEq)]
struct Waiting<D> {
    /// What this frame does.
    current: VecDeque<PutOff<D>>,
    /// Where everything new goes.
    next: VecDeque<PutOff<D>>,
}

impl<D> Default for Waiting<D> {
    fn default() -> Self {
        Self { current: VecDeque::new(), next: VecDeque::new() }
    }
}

// Derived ones would need `D` to have the same trait.
impl<D> Default for Later<D> {
    fn default() -> Self {
        Self { casts: Waiting::default(), changes: Waiting::default() }
    }
}

impl<D> Later<D> {
    /// Notes down what a script asked for.
    ///
    /// # Errors
    ///
    /// If too much is put off already.
    pub fn put_off(&mut self, line: Line, stack: StackId, deed: D) -> Result<(), Full> {
        /// As much fits into each queue of the original.
        const ROOM: usize = 512;

        let queue = &mut self.line(line).next;
        if queue.len() >= ROOM {
            return Err(Full);
        }
        queue.push_back(PutOff { stack, deed });
        Ok(())
    }

    /// Forgets everything. The scripts that wait for it wait forever, so they have to go too.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// All that is put off for a place, in the two parts and the order that saves have: what would be done in the frame
    /// after the next one, and then what the next one does.
    pub fn parts(&self, line: Line) -> [impl Iterator<Item = &PutOff<D>>; 2] {
        let Waiting { current, next } = match line {
            Line::Casts => &self.casts,
            Line::Changes => &self.changes,
        };
        [current.iter(), next.iter()]
    }

    /// Takes over what a save has, in the two [parts](Self::parts).
    pub fn restore(&mut self, line: Line, [current, next]: [Vec<PutOff<D>>; 2]) {
        *self.line(line) = Waiting { current: current.into(), next: next.into() };
    }

    /// Begins with what was put off since the last time.
    pub(super) fn begin(&mut self, line: Line) {
        let Waiting { current, next } = self.line(line);
        mem::swap(current, next);
    }

    /// What is done next.
    pub(super) fn pop(&mut self, line: Line) -> Option<PutOff<D>> {
        self.line(line).current.pop_front()
    }

    /// Tries something again in the next frame.
    pub(super) fn put_back(&mut self, line: Line, put_off: PutOff<D>) {
        self.line(line).next.push_back(put_off);
    }

    fn line(&mut self, line: Line) -> &mut Waiting<D> {
        match line {
            Line::Casts => &mut self.casts,
            Line::Changes => &mut self.changes,
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_script::StackId;

    use super::{Full, Later, Line};

    #[test]
    fn what_is_left_over_comes_after_what_is_new() {
        let mut later = Later::default();
        let put_off = |later: &mut Later<char>, deed| later.put_off(Line::Changes, StackId(0), deed).unwrap();
        let pop = |later: &mut Later<char>| later.pop(Line::Changes).map(|one| one.deed);
        "abc".chars().for_each(|deed| put_off(&mut later, deed));
        assert_eq!(pop(&mut later), None, "nothing is done in the frame in which it is put off");

        later.begin(Line::Changes);
        assert_eq!(pop(&mut later), Some('a'));
        put_off(&mut later, 'd');
        later.begin(Line::Changes);
        put_off(&mut later, 'e');
        assert_eq!([pop(&mut later), pop(&mut later)], [Some('d'), None]);
        later.begin(Line::Changes);
        assert_eq!([(); 4].map(|()| pop(&mut later)), [Some('b'), Some('c'), Some('e'), None]);
    }

    #[test]
    fn there_is_room_for_512() {
        let mut later = Later::default();
        let refused = (0..520).filter(|&number| later.put_off(Line::Casts, StackId(number), ()) == Err(Full)).count();
        assert_eq!(refused, 8);
        assert_eq!(later.put_off(Line::Changes, StackId(0), ()), Ok(()), "each place has its own");
    }

    #[test]
    fn both_parts_come_back() {
        let mut later = Later::default();
        for (number, deed) in (0..).zip(["move", "lock"]) {
            later.put_off(Line::Changes, StackId(number), deed).unwrap();
            if number == 0 {
                later.begin(Line::Changes);
            }
        }
        let parts = later.parts(Line::Changes).map(|part| part.cloned().collect::<Vec<_>>());
        assert_eq!([parts[0][0].deed, parts[1][0].deed], ["move", "lock"]);
        let mut loaded = Later::default();
        loaded.restore(Line::Changes, parts);
        assert_eq!(loaded, later);
    }
}
