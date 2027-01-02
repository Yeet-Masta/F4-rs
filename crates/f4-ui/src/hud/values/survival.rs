//! Telling the player that the game is not in survival mode any more.

use f4_core::settings::settings;

settings! {
    /// When the player is told.
    pub struct Delay {
        /// After so many frames, so that the box does not open below the loading screen.
        frames: i32 = Ini("iSurvivalBumpDownMessageDelayCount:Interface", 5),
    }
}

/// Waits until the player can be told that the difficulty is a lower one than survival now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LoweredDifficulty {
    frames_left: i32,
}

impl LoweredDifficulty {
    /// What the box says.
    pub const TEXT: &str = "$SurvivalBumpDownMessage";

    /// The difficulty is lower now.
    pub fn announce(&mut self, delay: &Delay) {
        self.frames_left = delay.frames;
    }

    /// Lets a frame pass in which the game runs, and says whether the box opens now. Frames in which the loading screen is
    /// open do not count.
    pub fn is_due(&mut self, is_loading: bool) -> bool {
        if is_loading || self.frames_left <= 0 {
            return false;
        }
        self.frames_left -= 1;
        self.frames_left == 0
    }
}

#[cfg(test)]
mod tests {
    use super::{Delay, LoweredDifficulty};

    #[test]
    fn the_box_opens_once_after_some_frames() {
        let mut lowered = LoweredDifficulty::default();
        assert!(!lowered.is_due(false));
        lowered.announce(&Delay { frames: 2 });
        let due = [false, true, false, false].map(|is_loading| lowered.is_due(is_loading));
        assert_eq!(due, [false, false, true, false]);
    }
}
