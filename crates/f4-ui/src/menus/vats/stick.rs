//! What sticks do in the menu: one step for each push.

/// A stick, by what it does here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stick {
    /// Goes to another part, `ChangePart`.
    Part,
    /// Goes to another target, `Look`.
    Target,
}

/// A stick as it was in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Push {
    /// Which one.
    pub stick: Stick,
    /// How far it is to the right and up, up to 1.
    pub position: [f32; 2],
    /// How long the frame took, whatever time in the world does.
    pub seconds: f32,
}

/// What is left of a stick after it has done something: it does nothing more until it was in the middle again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Pushed {
    position: [f32; 2],
    held: f32,
    has_acted: bool,
}

impl Pushed {
    /// Takes over where the stick is. Near the middle counts as in the middle.
    pub fn take(&mut self, push: &Push, dead_zone: f32) {
        let [right, up] = push.position;
        if right * right + up * up >= dead_zone * dead_zone {
            self.position = if self.has_acted { [0.0; 2] } else { push.position };
            self.held += push.seconds;
        } else {
            *self = Self::default();
        }
    }

    /// The direction, if it can do something.
    pub fn direction(&self) -> Option<[f32; 2]> {
        (self.position != [0.0; 2]).then_some(self.position)
    }

    /// For how many seconds it is not in the middle any more.
    pub fn held(&self) -> f32 {
        self.held
    }

    /// Notes whether it has done something.
    pub fn set_acted(&mut self, has_acted: bool) {
        self.has_acted = has_acted;
    }
}

#[cfg(test)]
mod tests {
    use super::{Push, Pushed, Stick};

    fn push(position: [f32; 2]) -> Push {
        Push { stick: Stick::Part, position, seconds: 0.25 }
    }

    #[test]
    fn a_stick_has_to_go_back_before_it_acts_again() {
        let mut stick = Pushed::default();
        stick.take(&push([0.3, 0.3]), 0.5);
        assert_eq!((stick.direction(), stick.held()), (None, 0.0));
        stick.take(&push([0.3, 0.4]), 0.5);
        assert_eq!((stick.direction(), stick.held()), (Some([0.3, 0.4]), 0.25));
        stick.set_acted(true);
        // It is where it was until the next frame.
        assert_eq!(stick.direction(), Some([0.3, 0.4]));
        stick.take(&push([1.0, 0.0]), 0.5);
        assert_eq!((stick.direction(), stick.held()), (None, 0.5));
        stick.take(&push([0.0, 0.0]), 0.5);
        stick.take(&push([1.0, 0.0]), 0.5);
        assert_eq!((stick.direction(), stick.held()), (Some([1.0, 0.0]), 0.25));
    }
}
