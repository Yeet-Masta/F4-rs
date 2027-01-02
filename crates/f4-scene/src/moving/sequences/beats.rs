//! Texts that mark the same moment in two sequences, such as `m:left foot`. With them, one can go on where the other is.

use f4_formats::nif::object::TextKey;

use super::{Sequence, State, Step};

/// What the text of a beat starts with.
const TAG: &str = "m:";

fn is_beat(text: &TextKey) -> bool {
    text.text.get(..TAG.len()).is_some_and(|start| start.eq_ignore_ascii_case(TAG))
}

impl Sequence {
    /// Whether both have beats, and the same ones.
    pub fn can_join(&self, other: &Self) -> bool {
        let beats = |of: &Self| of.texts.iter().any(is_beat);
        // Here the original looks at upper and lower case, unlike later. Names do not, so there is nothing to compare.
        let has_all = |of: &Self, others: &Self| {
            let is_there = |beat: &TextKey| others.texts.iter().any(|text| text.text == beat.text);
            of.texts.iter().filter(|text| is_beat(text)).all(is_there)
        };
        beats(self) && beats(other) && has_all(self, other) && has_all(other, self)
    }

    /// The time in this sequence that belongs to a time of another one: as far between the same two beats. Nothing if
    /// they have no such beats.
    pub(in crate::moving) fn at_beat_of(&self, other: &Self, time: f32) -> Option<f32> {
        let time = other.within(other.passed_at(time));
        let beats = || other.texts.iter().filter(|text| is_beat(text));
        let before = beats().rfind(|beat| time > beat.time);
        let after = beats().find(|beat| time <= beat.time);
        // Before the first beat, it is after the last one of the round before. After the last one, it is the other way.
        let starts_again = after.is_none();
        let round = other.end - other.start;
        let (before, from) = match before {
            Some(before) => (before, before.time),
            None => beats().next_back().map(|last| (last, other.start - other.end + last.time))?,
        };
        let (after, to) = match after {
            Some(after) => (after, after.time),
            None => beats().next().map(|first| (first, round + first.time))?,
        };
        let place = |beat: &TextKey| self.texts.iter().position(|text| text.text == beat.text);
        let (low, high) = (place(before)?, place(after)?);
        if from == to {
            // The last beat of a round is the first one of the next. The original divides 0 by 0 then.
            return Some(self.texts[high].time);
        }
        let part = (time - from) / (to - from);
        let (mut from, mut to) = (self.texts[low].time, self.texts[high].time);
        let round = self.end - self.start;
        if low == high && !starts_again {
            from -= round;
        } else if low == high || from > to {
            to += round;
        }
        let time = from + (to - from) * part;
        Some(match time {
            _ if time < self.start => time + round,
            _ if time > self.end => time - round,
            _ => time,
        })
    }

    /// Lets it give way to another one from the next look on, at the beat that it has come to by then.
    pub(in crate::moving) fn join(&mut self) {
        self.state = State::Joining;
    }

    /// Lets it go on at a time of its own.
    pub(in crate::moving) fn go_on_at(&mut self, time: f32, now: f32) {
        self.offset = Some(time / self.frequency - now);
    }

    /// The time that it gets from the one that it keeps to.
    pub(in crate::moving) fn led_by(&self, leader: &Self, step: &Step) -> Option<f32> {
        Some(self.at_beat_of(leader, leader.time_at(step.now))? / self.frequency)
    }

    /// Whether it has been looked at for this step already.
    pub(in crate::moving) fn is_at(&self, step: &Step) -> bool {
        self.last == Some(self.time_at(step.now))
    }

    /// Whether something stands in for its time.
    pub(in crate::moving) fn is_held(&self) -> bool {
        self.held.is_some()
    }

    /// Gives way from now on.
    pub(in crate::moving) fn give_way(&mut self) {
        self.state = State::GivingWay;
    }

    /// Lets the time of the world count from the next look on.
    pub(in crate::moving) fn ensure_offset(&mut self, now: f32) {
        self.offset.get_or_insert(-now);
    }
}
