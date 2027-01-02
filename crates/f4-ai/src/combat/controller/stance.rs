//! How a fighter stands, and what they have to do to stand otherwise.

/// How somebody stands in a fight. The numbers are those of saves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Stance {
    /// Nobody wants anything. Then it is as `Normal`.
    #[default]
    Any = 0,
    /// Upright.
    Normal = 1,
    /// Crouched.
    Crouched = 2,
    /// Behind cover.
    Cover = 3,
    /// Upright, with an animation for somebody who waits.
    Idle = 4,
    /// Behind cover, with such an animation.
    CoverIdle = 5,
}

impl Stance {
    /// The stance with a number in saves.
    pub(super) fn from_number(number: u32) -> Self {
        match number {
            1 => Self::Normal,
            2 => Self::Crouched,
            3 => Self::Cover,
            4 => Self::Idle,
            5 => Self::CoverIdle,
            _ => Self::Any,
        }
    }
}

/// Something that a fighter does to stand otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StanceStep {
    /// They end the animation for somebody who waits.
    StopIdle,
    /// They come out of cover.
    LeaveCover,
    /// They crouch, or stand up again.
    ToggleCrouch,
}

/// How a fighter stands, and how they want to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stances {
    /// How they stand.
    pub current: Stance,
    /// How they want to stand. It stays so until it worked.
    pub wanted: Stance,
    /// Whether they are changing it at this moment.
    is_changing: bool,
}

impl Stances {
    /// Stands in one way, and wants nothing else.
    pub(super) fn new(stance: Stance) -> Self {
        Self::from_saved(stance, Stance::Normal)
    }

    pub(super) fn from_saved(current: Stance, wanted: Stance) -> Self {
        Self { current, wanted, is_changing: false }
    }

    /// Whether the fighter wants to stand otherwise.
    pub(super) fn has_wish(&self) -> bool {
        self.wanted != Stance::Any && self.wanted != self.current
    }

    /// Stands in another way at once, without an animation.
    pub fn force(&mut self, stance: Stance) {
        (self.current, self.wanted) = (stance, stance);
    }

    /// Wants nothing any more.
    pub fn clear(&mut self) {
        self.wanted = Stance::Any;
    }

    /// Begins to change, unless that is going on already, as when coming out of cover asks for it again.
    pub(super) fn begin(&mut self) -> bool {
        !std::mem::replace(&mut self.is_changing, true)
    }

    /// Ends the change. It counts if the last step worked.
    pub(super) fn finish(&mut self, has_worked: bool) {
        if has_worked {
            self.current = self.wanted;
        }
        self.is_changing = false;
    }

    /// Whether the animation for somebody who waits has to end first.
    pub(super) fn is_idle(&self) -> bool {
        matches!(self.current, Stance::Idle | Stance::CoverIdle)
    }

    /// Whether the fighter is behind cover.
    pub fn is_in_cover(&self) -> bool {
        matches!(self.current, Stance::Cover | Stance::CoverIdle)
    }

    /// Whether the fighter has to crouch or to stand up. `is_crouching` is what the body does.
    ///
    /// Who stood crouched and still does so stands up first, whatever they want.
    pub(super) fn needs_toggle(&self, is_crouching: bool) -> bool {
        if is_crouching { self.current == Stance::Crouched } else { self.wanted == Stance::Crouched }
    }
}

#[cfg(test)]
mod tests {
    use super::{Stance, Stances};

    #[test]
    fn who_crouches_stands_up_first() {
        let needs = |current, wanted| {
            let stances = Stances::from_saved(current, wanted);
            [false, true].map(|is_crouching| stances.needs_toggle(is_crouching))
        };
        assert_eq!(needs(Stance::Crouched, Stance::Normal), [false, true]);
        assert_eq!(needs(Stance::Normal, Stance::Crouched), [true, false]);
        assert_eq!(needs(Stance::Crouched, Stance::Crouched), [true, true]);
        assert_eq!(needs(Stance::Cover, Stance::Normal), [false, false]);
    }
}
