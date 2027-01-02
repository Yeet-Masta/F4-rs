//! Whether one sees the weapons of somebody.

/// Why one does not see the weapons that somebody has. As long as there is any reason, they stay hidden.
///
/// Saves have it as one byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hidden(u8);

/// A reason to hide the weapons of somebody.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Something hides them for a while, such as the Pip-Boy. It counts how often, so that each has to end it again.
    Passing,
    /// An animation says so, until it says the opposite or the weapon is drawn.
    Animation,
    /// They are put away.
    PutAway,
}

impl Default for Hidden {
    /// Somebody new, whose weapons are put away.
    fn default() -> Self {
        Self(Self::PUT_AWAY)
    }
}

impl Hidden {
    const ANIMATION: u8 = 1;
    const PUT_AWAY: u8 = 2;
    /// The bits above this count the reasons that pass.
    const COUNT_SHIFT: u32 = 2;
    const FLAGS: u8 = (1 << Self::COUNT_SHIFT) - 1;

    /// What a save has.
    pub fn from_saved(saved: u8) -> Self {
        Self(saved)
    }

    /// What a save gets.
    pub fn saved(self) -> u8 {
        self.0
    }

    /// Whether there is any reason.
    pub fn is_hidden(self) -> bool {
        self.0 != 0
    }

    /// Adds a reason. Returns whether that hides what one saw before.
    pub fn hide(&mut self, reason: Reason) -> bool {
        let was_hidden = self.is_hidden();
        match reason {
            Reason::Passing => self.count(|count| count.wrapping_add(1)),
            Reason::Animation => self.0 |= Self::ANIMATION,
            Reason::PutAway => self.0 |= Self::PUT_AWAY,
        }
        !was_hidden && self.is_hidden()
    }

    /// Takes a reason away. Returns whether one sees the weapons again because of that.
    pub fn show(&mut self, reason: Reason) -> bool {
        let was_hidden = self.is_hidden();
        match reason {
            Reason::Passing => self.count(|count| count.saturating_sub(1)),
            Reason::Animation => self.0 &= !Self::ANIMATION,
            Reason::PutAway => self.0 &= !Self::PUT_AWAY,
        }
        was_hidden && !self.is_hidden()
    }

    /// Changes how many reasons pass. Only as many count as there are bits for.
    fn count(&mut self, change: impl FnOnce(u8) -> u8) {
        self.0 = change(self.0 >> Self::COUNT_SHIFT) << Self::COUNT_SHIFT | self.0 & Self::FLAGS;
    }
}
