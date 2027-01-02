//! What all effects share that stick to somebody.

/// How long an effect has been there, and how long it stays. Times are in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clock {
    /// How long it has been there.
    pub age: f32,
    /// How long it stays. Without it, as long as its lead.
    pub lifetime: Option<f32>,
    /// Whether what caused it is over.
    pub is_over: bool,
}

impl Clock {
    /// Starts at an age.
    pub fn new(age: f32, lifetime: Option<f32>) -> Self {
        Self { age, lifetime, is_over: false }
    }

    /// Lets time go on.
    pub fn go_on(&mut self, seconds: f32) {
        self.age += seconds;
    }

    /// Whether its time is over.
    pub fn is_late(&self) -> bool {
        self.lifetime.is_some_and(|lifetime| lifetime < self.age)
    }
}

/// What there is of somebody that an effect is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// They are not in the world any more.
    Gone,
    /// They are disabled or deleted.
    Off {
        /// Whether there is still a model, or else what the lead of the effect hangs on.
        has_model: bool,
    },
    /// They are there.
    There {
        /// As above.
        has_model: bool,
    },
}

impl Target {
    /// Whether an effect can hang on it.
    pub(super) fn can_hold(self) -> bool {
        matches!(self, Self::Off { has_model: true } | Self::There { has_model: true })
    }

    /// Whether an effect can go on.
    pub(super) fn is_there(self) -> bool {
        self == Self::There { has_model: true }
    }
}
