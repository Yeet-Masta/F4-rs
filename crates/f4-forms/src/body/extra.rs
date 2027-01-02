//! Changes of the parts of a body.

use super::{BodyPart, BodyParts};

impl BodyParts {
    /// Gives the body a part, in place of the one of the same [kind](super::BodyPartNumbers::kind). Nothing happens if
    /// there is no such kind.
    pub fn set_part(&mut self, part: BodyPart) {
        if part.numbers.kind > Self::LAST_KIND {
            return;
        }
        match self.parts.iter_mut().find(|old| old.numbers.kind == part.numbers.kind) {
            Some(old) => *old = part,
            None => self.parts.push(part),
        }
    }
}
