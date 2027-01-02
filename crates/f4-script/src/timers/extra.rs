//! How long timers still run.

use super::{Moment, PARTS_OF_DAY, ScriptTimers, Timers};
use crate::registrations::Listener;

/// A timer that runs, as its script knows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RunningTimer {
    /// The number that the script gave it.
    pub number: u32,
    /// How long it still runs: seconds that are played, or hours in the world.
    pub left: f32,
}

impl Timers {
    /// The timers of a script that run while the game is played, in no order that means something.
    pub fn running(&self, listener: Listener, now: Moment) -> impl Iterator<Item = RunningTimer> {
        const SECONDS: f32 = 0.001;
        self.timers.running(listener, now.played, |left| left * SECONDS)
    }

    /// The timers of a script that run with the time of the world, in no order that means something.
    pub fn running_in_world(&self, listener: Listener, now: Moment) -> impl Iterator<Item = RunningTimer> {
        const DAYS: f32 = 1.0 / PARTS_OF_DAY;
        const HOURS_OF_DAY: f32 = 24.0;
        self.world_timers.running(listener, now.in_world(), |left| left * DAYS * HOURS_OF_DAY)
    }
}

impl ScriptTimers {
    fn running(&self, listener: Listener, now: u32, time: impl Fn(f32) -> f32) -> impl Iterator<Item = RunningTimer> {
        let timers = self.0.iter().filter(move |(_, timer)| timer.listener == listener);
        // A timer can be late, such as one of the world while the player sleeps. Nothing is left of it then.
        timers
            .map(move |(end, timer)| RunningTimer { number: timer.number, left: time(end.saturating_sub(now) as f32) })
    }
}
