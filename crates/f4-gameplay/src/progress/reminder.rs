//! Reminds the player of points that are not used.

use f4_core::settings::settings;

settings! {
    /// How long the game waits until it says again that the player can take a perk.
    pub struct ReminderPause {
        /// In milliseconds.
        milliseconds: i32 = Game("iLevelUpReminder", 300_000),
    }
}

/// Counts the time until the player is reminded that they can take a perk.
///
/// It starts when the screen first says so, and stops when the player opens the chart.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reminder {
    /// Seconds that are left, if it runs.
    left: Option<f32>,
}

impl Reminder {
    /// Starts to count, or begins again.
    pub fn start(&mut self, pause: &ReminderPause) {
        // The original takes a negative number for a very large one.
        self.left = Some(pause.milliseconds.cast_unsigned() as f32 * 0.001);
    }

    /// Stops it.
    pub fn stop(&mut self) {
        self.left = None;
    }

    /// Lets time pass, in real seconds and not in those of the game. Says whether the player is reminded now.
    pub fn advance(&mut self, seconds: f32, pause: &ReminderPause) -> bool {
        let Some(left) = self.left else { return false };
        let left = left - seconds;
        if left > 0.0 {
            self.left = Some(left);
            return false;
        }
        self.start(pause);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{Reminder, ReminderPause};

    #[test]
    fn it_reminds_again_and_again_until_it_is_stopped() {
        let pause = ReminderPause { milliseconds: 2500 };
        let mut reminder = Reminder::default();
        assert!(!reminder.advance(10.0, &pause));
        reminder.start(&pause);
        let seconds = [1.0, 1.0, 0.5, 2.0, 9.0];
        assert_eq!(seconds.map(|seconds| reminder.advance(seconds, &pause)), [false, false, true, false, true]);
        reminder.stop();
        assert!(!reminder.advance(10.0, &pause));
    }
}
