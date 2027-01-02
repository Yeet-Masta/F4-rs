//! How closely the game looks at somebody, and what that means for them.
//!
//! Everybody who thinks gets one of four kinds of [`Attention`], by [where they are](Whereabouts): all of it in the
//! cells around the player, and nearly none far away. [`Levels`] has who gets which, in its [`Lists`], and
//!
//! - lets them [take turns](Levels::take_turns). Those close by think in every frame, and others after some seconds, as
//!   far as there is time;
//! - [finds out anew](Levels::change_waiting) how closely to look at those for whom somebody asked for it;
//! - [changes it](Levels::change): what somebody had only while they were close is given up or made anew, and others
//!   hear of it in [`Deed`]s.
//!
//! What it has to know of people comes from [`People`], who also do what it asks for.

mod change;
mod deeds;
#[cfg(test)]
mod tests;
mod turns;
mod whereabouts;

pub use self::{
    change::Change,
    deeds::{Body, Deed, Errand, Interrupting, Mover, Package, Parts, People, Person, Rest},
    turns::{FrameTimes, LookAway, Resting, Turn},
    whereabouts::{CellNow, SkyRange, Whereabouts},
};

use f4_save::actor::{Attention, LastThought};
use f4_world::{ActorKey, calendar::Calendar};
use slotmap::SecondaryMap;

use crate::lists::Lists;

/// The time, as far as thinking depends on it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Now {
    /// The hour of the day.
    pub hour: f32,
    /// The day, packed as in [`LastThought::day`].
    pub day: u32,
    /// How many times faster the calendar goes than play.
    pub time_scale: f32,
    /// Whole hours since the game began.
    pub hours_passed: u32,
}

impl Now {
    /// The time of a calendar.
    pub fn new(calendar: &Calendar) -> Self {
        // A script can set the calendar to any number. The original has 16 bits for the month and 8 for the day.
        let [year, month, day] = [calendar.year, calendar.month, calendar.day].map(|number| number as i64);
        let (year, month, day) = (year as u32, u32::from(month as u16), i32::from(day as i8) as u32);
        let day = (year << 4 | month) << 9 | day;
        Self { hour: calendar.hour, day, time_scale: calendar.time_scale, hours_passed: calendar.whole_hours_passed() }
    }
}

/// What is kept of somebody who thinks.
#[derive(Clone, Debug, PartialEq)]
pub struct Mind {
    /// How closely the game looks at them.
    pub attention: Attention,
    /// When they thought last.
    pub last: LastThought,
    /// How many hours they have made up for since then, by thinking about a longer time than had passed.
    pub made_up_hours: f32,
    /// Whether somebody whom they follow lets them think, and not the lists.
    pub is_led: bool,
}

impl Mind {
    /// The hour of somebody who has not thought yet.
    pub const NEVER: f32 = -1.0;

    fn new() -> Self {
        Self {
            attention: Attention::Low,
            last: LastThought { hour: Self::NEVER, day: 0 },
            made_up_hours: 0.0,
            is_led: false,
        }
    }

    /// Notes that somebody has thought just now.
    fn note_thought(&mut self, now: &Now) {
        self.last = LastThought { hour: now.hour, day: now.day };
        self.made_up_hours = 0.0;
    }

    /// How many seconds of play ago somebody thought last. It counts at most one midnight.
    pub fn seconds_since_thought(&self, now: &Now) -> f32 {
        const DAY: f32 = 24.0;
        const HOUR: f32 = 3600.0;
        let hour = if now.hour < self.last.hour { now.hour + DAY } else { now.hour };
        HOUR / now.time_scale * (hour - self.last.hour)
    }

    /// The day, the month and the year in which somebody thought last, as [`Calendar`] counts them.
    pub fn last_date(&self) -> [u32; 3] {
        let day = self.last.day;
        [day & 0x1ff, day >> 9 & 0xf, day >> 13 & 0x3fff]
    }

    /// Lets it count as if somebody had thought last an hour before now, so that it is their turn at once.
    ///
    /// The day stays as it was, and so does [`made_up_hours`](Self::made_up_hours) but for what this changes.
    fn hurry(&mut self, now: &Now) {
        let hour = now.hour - 1.0;
        self.made_up_hours += hour - self.last.hour;
        self.last.hour = hour;
    }

    /// As [`hurry`](Self::hurry), and nothing is made up for.
    fn hurry_anew(&mut self, now: &Now) {
        self.last.hour = now.hour - 1.0;
        self.made_up_hours = 0.0;
    }
}

/// How closely the game looks at everybody.
#[derive(Clone, Debug, Default)]
pub struct Levels {
    lists: Lists,
    minds: SecondaryMap<ActorKey, Mind>,
    /// Who was found in a list that is not theirs. It is remembered also if they stop thinking and begin again.
    misplaced: SecondaryMap<ActorKey, ()>,
    places: turns::Places,
}

impl Levels {
    /// Who is in which list.
    pub fn lists(&self) -> &Lists {
        &self.lists
    }

    /// What is kept of somebody, if they think.
    pub fn mind(&self, actor: ActorKey) -> Option<&Mind> {
        self.minds.get(actor)
    }

    /// Notes that somebody has thought just now, if they think. Turns do that themselves.
    pub fn note_thought(&mut self, actor: ActorKey, now: &Now) {
        if let Some(mind) = self.minds.get_mut(actor) {
            mind.note_thought(now);
        }
    }

    /// Lets somebody be [led](Mind::is_led) by whom they follow, or not any more.
    pub fn set_led(&mut self, actor: ActorKey, is_led: bool) {
        if let Some(mind) = self.minds.get_mut(actor) {
            mind.is_led = is_led;
        }
    }

    /// How closely the game looks at somebody, if they think.
    pub fn attention(&self, actor: ActorKey) -> Option<Attention> {
        self.mind(actor).map(|mind| mind.attention)
    }

    /// Lets somebody think from now on, with the least attention.
    pub fn begin(&mut self, actor: ActorKey) {
        if !self.minds.contains_key(actor) {
            self.minds.insert(actor, Mind::new());
            self.lists.add(actor, Attention::Low);
        }
    }

    /// Nobody has to find out any more how closely the game looks at somebody, as it was just changed.
    pub fn stop_waiting(&mut self, actor: ActorKey) {
        self.lists.stop_waiting(actor);
    }

    /// Somebody does not think any more, or is gone.
    pub fn end(&mut self, actor: ActorKey) {
        if let Some(mind) = self.minds.remove(actor) {
            self.lists.remove(actor, mind.attention);
        }
        self.misplaced.remove(actor);
        self.lists.stop_waiting(actor);
    }

    /// Takes everybody out of the four lists who is not there any more.
    pub fn forget_missing(&mut self, exists: impl FnMut(ActorKey) -> bool) {
        self.lists.forget_missing(exists);
    }

    /// Asks for finding out anew how closely the game looks at somebody, if they think. They do not think until
    /// [that](Self::change_waiting) has happened.
    pub fn ask_for_change(&mut self, actor: ActorKey) {
        if self.minds.contains_key(actor) {
            self.lists.wait(actor);
        }
    }
}
