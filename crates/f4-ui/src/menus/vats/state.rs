//! What the menu does at the moment.

use super::Settings;

/// What the menu does at the moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum State {
    /// It waits a moment, so that the menu that it replaces can go.
    Waiting,
    /// The player lowers the weapon from their eye.
    Lowering,
    /// Time gets slow.
    Entering,
    /// The camera shows the target, and the player chooses a part of it.
    Choosing,
    /// The player looks around, and the target is whoever is in the middle of the picture.
    Looking,
    /// The attacks are shown.
    Showing,
    /// Time gets as fast as before.
    Leaving,
    /// The same after the attacks, at once.
    Ending,
    /// Nothing is left to do, and the menu can close.
    #[default]
    Over,
}

impl State {
    /// What comes next by itself, after some time.
    pub fn next(self) -> Option<Self> {
        Some(match self {
            Self::Waiting => Self::Lowering,
            Self::Lowering => Self::Entering,
            Self::Entering => Self::Choosing,
            Self::Leaving | Self::Ending => Self::Over,
            Self::Choosing | Self::Looking | Self::Showing | Self::Over => return None,
        })
    }

    /// How long it takes until then, in seconds.
    fn length(self, settings: &Settings) -> f32 {
        match self {
            Self::Waiting => settings.wait,
            Self::Lowering => settings.lowering,
            Self::Entering => settings.entering,
            Self::Leaving => settings.leaving,
            Self::Choosing | Self::Looking | Self::Showing | Self::Ending | Self::Over => 0.0,
        }
    }

    /// How fast time goes meanwhile, if it is another speed than before.
    fn time_factor(self, settings: &Settings) -> Option<f32> {
        match self {
            Self::Entering => Some(settings.time_entering),
            Self::Choosing | Self::Looking => Some(settings.time_choosing),
            Self::Over => Some(settings.time_after),
            Self::Waiting | Self::Lowering | Self::Showing | Self::Leaving | Self::Ending => None,
        }
    }

    /// Whether the player chooses now.
    pub fn is_choosing(self) -> bool {
        matches!(self, Self::Choosing | Self::Looking)
    }

    /// Whether the menu closes, or is about to.
    pub fn is_ending(self) -> bool {
        matches!(self, Self::Leaving | Self::Ending | Self::Over)
    }
}

/// How far the way to the next state is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Change {
    length: f32,
    over: f32,
    /// How fast time goes at the beginning and at the end.
    time_factors: [f32; 2],
}

impl Change {
    /// Begins with a state, when time goes as fast as `time_factor` says.
    pub fn new(state: State, settings: &Settings, time_factor: f32) -> Self {
        let end = state.next().and_then(|next| next.time_factor(settings)).unwrap_or(time_factor);
        Self { length: state.length(settings), over: 0.0, time_factors: [time_factor, end] }
    }

    /// How long all of it takes, in seconds.
    pub fn length(&self) -> f32 {
        self.length
    }

    /// Lets time go on, and says how fast it goes now. Nothing if the settings do not want that to change.
    pub fn go_on(&mut self, seconds: f32) -> Option<f32> {
        self.over = (self.over + seconds).min(self.length);
        let [start, end] = self.time_factors;
        if end < 0.0 {
            return None;
        }
        if self.length <= 0.0 {
            return Some(end);
        }
        let part = self.over / self.length;
        let smooth = (3.0 - part * 2.0) * (part * part);
        Some((smooth * (end - start) + start).max(0.0))
    }

    /// Whether it is over.
    pub fn is_over(&self) -> bool {
        self.over >= self.length
    }
}

#[cfg(test)]
mod tests {
    use super::{Change, State};
    use crate::menus::vats::Settings;

    #[test]
    fn time_changes_smoothly() {
        let settings = Settings { entering: 2.0, time_choosing: 0.25, ..Settings::default() };
        let mut change = Change::new(State::Entering, &settings, 1.25);
        // 3 / 16 - 2 / 64 = 5 / 32 of the way after a quarter of the time.
        assert_eq!(change.go_on(0.5), Some(1.25 - 5.0 / 32.0));
        assert_eq!(change.go_on(0.5), Some(0.75));
        assert!(!change.is_over());
        assert_eq!(change.go_on(7.0), Some(0.25));
        assert!(change.is_over());
    }

    #[test]
    fn states_follow_each_other() {
        let mut state = State::Waiting;
        while let Some(next) = state.next() {
            state = next;
        }
        assert_eq!(state, State::Choosing);
        assert_eq!(State::Ending.next(), Some(State::Over));
    }
}
