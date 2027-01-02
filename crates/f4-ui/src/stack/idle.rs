//! Whether the player does nothing for a while, so that the camera may go its own way.

/// Watches for how long the player did nothing. Times are in milliseconds since any moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Idle {
    /// When the player did something last. Nothing happens before the first time.
    last: Option<u64>,
    is_idle: bool,
    /// How many menus are open in which doing nothing is not idle.
    blocked_by: u8,
    /// Whether nobody watched in the last frame.
    was_off: bool,
}

/// What the player did in a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    /// Nobody watches, as a video runs or the player may not look around.
    Off,
    /// Nothing that counts.
    Nothing,
    /// Something that has a meaning in the game. With a gamepad connected, only that counts and not the keyboard.
    Something,
}

impl Idle {
    /// Whether the player does nothing.
    pub fn is_idle(&self) -> bool {
        self.is_idle
    }

    /// Learns that a menu opened or closed.
    pub fn menu_toggled(&mut self, menu: &str, is_open: bool, now: u64) {
        if !["LoadingMenu", "Console", "MainMenu"].iter().any(|name| menu.eq_ignore_ascii_case(name)) {
            return;
        }
        if is_open {
            self.blocked_by = self.blocked_by.wrapping_add(1);
        } else {
            self.blocked_by = self.blocked_by.saturating_sub(1);
            self.last = Some(now);
        }
    }

    /// Starts to count again, unless the player is idle already.
    pub fn restart(&mut self, now: u64) {
        if !self.is_idle {
            self.last = Some(now);
        }
    }

    /// Lets a frame pass. Returns whether the player is idle, if that is different now.
    ///
    /// `seconds` is the setting `fSecsBeforeIdle:General`.
    pub fn follow(&mut self, activity: Activity, now: u64, seconds: f32) -> Option<bool> {
        const MILLISECONDS: f32 = 1000.0;

        if activity == Activity::Off || self.blocked_by > 0 {
            self.was_off = true;
            return None;
        }
        if self.was_off {
            self.restart(now);
            self.was_off = false;
        }
        let was_idle = self.is_idle;
        if activity == Activity::Something {
            self.last = Some(now);
            self.is_idle = false;
        }
        let is_over = |last| now.wrapping_sub(last) as f32 > seconds * MILLISECONDS;
        self.is_idle = self.is_idle || self.last.is_some_and(is_over);
        (self.is_idle != was_idle).then_some(self.is_idle)
    }
}

#[cfg(test)]
mod tests {
    use super::{Activity, Idle};

    #[test]
    fn nothing_for_long_enough_is_idle_until_something_happens() {
        let mut idle = Idle::default();
        assert_eq!(idle.follow(Activity::Nothing, 9_000, 2.0), None);
        assert_eq!(idle.follow(Activity::Something, 10_000, 2.0), None);
        assert_eq!(idle.follow(Activity::Nothing, 12_000, 2.0), None);
        assert_eq!(idle.follow(Activity::Nothing, 12_001, 2.0), Some(true));
        assert_eq!(idle.follow(Activity::Something, 12_002, 2.0), Some(false));
        // The time in the console does not count.
        idle.menu_toggled("Console", true, 12_003);
        assert_eq!(idle.follow(Activity::Nothing, 20_000, 2.0), None);
        idle.menu_toggled("Console", false, 20_001);
        assert_eq!(idle.follow(Activity::Nothing, 22_001, 2.0), None);
        assert!(!idle.is_idle());
    }
}
