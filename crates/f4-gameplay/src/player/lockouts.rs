//! Terminals that locked the player out after too many wrong passwords.

use f4_core::settings::settings;
use f4_world::{
    ReferenceKey,
    calendar::{Calendar, DAY},
};

settings! {
    /// How long a terminal stays locked.
    pub struct LockoutTime {
        /// In seconds outside of the game.
        seconds: i32 = Ini("iTerminalLockoutTime:Gameplay", 10),
    }
}

/// A terminal that the player cannot try again for a while.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lockout {
    /// The terminal.
    pub terminal: ReferenceKey,
    /// Until when, in hours since the game began.
    pub until: f32,
}

/// All terminals that locked the player out, in that order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lockouts(pub Vec<Lockout>);

impl Lockouts {
    /// Locks the player out of a terminal. `perks` changes for how many seconds.
    pub fn lock(
        &mut self,
        terminal: ReferenceKey,
        time: &LockoutTime,
        calendar: &Calendar,
        perks: impl FnOnce(f32) -> f32,
    ) {
        /// An hour for each 3600 seconds, as the original rounds it.
        const HOURS_PER_SECOND: f32 = 0.000_278;

        let seconds = perks((time.seconds as f32).max(0.0));
        let hours = calendar.time_scale * seconds * HOURS_PER_SECOND;
        self.0.push(Lockout { terminal, until: hours_passed(calendar) + hours });
    }

    /// Whether the player is locked out of a terminal. Forgets those whose time is over.
    ///
    /// Only the first ones are looked at for that. So a shorter time has to wait for a longer one before it.
    pub fn is_locked(&mut self, terminal: ReferenceKey, calendar: &Calendar) -> bool {
        let now = hours_passed(calendar);
        let over = self.0.iter().take_while(|lockout| now > lockout.until).count();
        let was_released = self.0.drain(..over).any(|lockout| lockout.terminal == terminal);
        !was_released && self.0.iter().any(|lockout| lockout.terminal == terminal)
    }
}

fn hours_passed(calendar: &Calendar) -> f32 {
    calendar.days_passed * DAY
}
