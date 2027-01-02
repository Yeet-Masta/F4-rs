//! What triggers say about a step.

use crate::{BodyKey, Event};

/// What comes into triggers and goes out of them in a step.
///
/// A body can touch a trigger with several pieces, and the same piece can be found and lost again within a step. So
/// what is said about a piece is counted, and only what is left at the end is told.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Touches {
    touches: Vec<Touch>,
}

/// What was said about a piece of a body and a piece of a trigger.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Touch {
    trigger: BodyKey,
    body: BodyKey,
    /// The pieces of the shapes of both.
    pieces: [u32; 2],
    /// How often it came in more than it went out.
    count: i32,
}

impl Touches {
    /// Says that a piece of a body came into a piece of a trigger.
    pub fn enter(&mut self, trigger: BodyKey, body: BodyKey, pieces: [u32; 2]) {
        self.count(Touch { trigger, body, pieces, count: 1 });
    }

    /// Says that it went out.
    pub fn leave(&mut self, trigger: BodyKey, body: BodyKey, pieces: [u32; 2]) {
        self.count(Touch { trigger, body, pieces, count: -1 });
    }

    fn count(&mut self, new: Touch) {
        let is_same =
            |known: &&mut Touch| (known.trigger, known.body, known.pieces) == (new.trigger, new.body, new.pieces);
        match self.touches.iter_mut().find(is_same) {
            Some(known) => known.count += new.count,
            None => self.touches.push(new),
        }
    }

    /// Adds what is left to the events of the step, in the order in which each was first heard of.
    pub fn tell(&mut self, events: &mut Vec<Event>) {
        events.extend(self.touches.drain(..).filter_map(|Touch { trigger, body, count, .. }| match count {
            1.. => Some(Event::Entered { trigger, body }),
            0 => None,
            ..0 => Some(Event::Left { trigger, body }),
        }));
    }
}

#[cfg(test)]
mod tests {
    use slotmap::SlotMap;

    use super::*;

    #[test]
    fn only_what_is_left_of_a_step_is_told() {
        let mut keys = SlotMap::<BodyKey, ()>::with_key();
        let [trigger, body, other] = std::array::from_fn(|_| keys.insert(()));
        let mut touches = Touches::default();
        touches.enter(trigger, body, [0, 0]);
        touches.leave(trigger, other, [0, 0]);
        touches.leave(trigger, body, [0, 0]);
        touches.enter(trigger, body, [0, 1]);
        let mut events = Vec::new();
        touches.tell(&mut events);
        assert_eq!(events, [Event::Left { trigger, body: other }, Event::Entered { trigger, body }]);
        touches.tell(&mut events);
        assert_eq!(events.len(), 2);
    }
}
