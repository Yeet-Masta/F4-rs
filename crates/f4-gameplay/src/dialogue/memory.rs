//! What was said.

use std::collections::{BTreeSet, HashMap, HashSet};

use f4_forms::{Forms, Link, answer::Answer, dialogue::Topic, global::Global};
use f4_save::form::LineChanges;

use super::flags::{self, IS_REFUSAL, IS_SAID_ONCE, IS_SAID_WITH_MEMBERS, REPEATS_FREELY};

/// A time in the game's calendar.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Date {
    /// The year.
    pub year: u32,
    /// The month.
    pub month: u32,
    /// The day of the month.
    pub day: u32,
    /// The hour of the day, from 0 to 24.
    pub hour: f32,
}

impl Date {
    /// Whether so many days are over since this date, by the strange rules of [`Memory::wake`].
    pub(crate) fn is_over_after(self, days: f32, now: Self) -> bool {
        const HOURS: f32 = 24.0;
        /// What the original takes for the last hour of a day.
        const LAST_HOUR: f32 = 23.0;

        let is_later_day = now.day > self.day || now.month > self.month || now.year > self.year;
        let hour = self.hour + days * HOURS;
        if hour > LAST_HOUR {
            is_later_day && now.hour >= hour - LAST_HOUR
        } else if is_later_day {
            now.hour <= hour || hour.is_nan()
        } else {
            now.hour >= hour
        }
    }
}

/// What was said so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Memory {
    /// Answers that were said, except for refusals.
    said: HashSet<Link<Answer>>,
    /// Answers of topics that say all before they repeat one, as long as the others are not said.
    this_round: HashSet<Link<Answer>>,
    /// Answers that the player has heard to their end.
    heard: HashSet<Link<Answer>>,
    /// What was said of each group that says all before it repeats something.
    of_group: HashMap<Link<Answer>, Vec<Link<Answer>>>,
    /// When answers were said that can be said again after a time.
    resting: HashMap<Link<Answer>, Date>,
    /// Rumors that the player heard.
    rumors: Vec<Link<Answer>>,
}

impl Memory {
    /// Whether an answer was said.
    pub fn is_said(&self, answer: Link<Answer>) -> bool {
        self.said.contains(&answer)
    }

    /// Whether the player has heard an answer to its end.
    pub fn is_heard(&self, answer: Link<Answer>) -> bool {
        self.heard.contains(&answer)
    }

    /// Whether an answer has to wait until it can be said again.
    pub fn is_resting(&self, answer: Link<Answer>) -> bool {
        self.resting.contains_key(&answer)
    }

    /// Lets an answer count as one that the player has not heard yet.
    pub fn forget_heard(&mut self, answer: Link<Answer>) {
        self.heard.remove(&answer);
    }

    /// Lets an answer be said again at once that had to wait.
    pub fn stop_resting(&mut self, answer: Link<Answer>) {
        self.resting.remove(&answer);
    }

    /// Remembers that an answer was said to its end.
    pub fn finish(&mut self, forms: &Forms, answer: Link<Answer>, now: Date) {
        self.heard.insert(answer);
        let mut next = Some(answer);
        // The original never ends if groups are in each other.
        let mut seen = Vec::new();
        while let Some((answer, form)) = next.take().and_then(|answer| Some((answer, forms.get(answer)?))) {
            let topic = form.data.topic.and_then(|topic| forms.get(topic));
            if topic.is_some_and(|topic| flags::says_all_first(&topic.data)) {
                self.this_round.insert(answer);
            }
            if form.data.flags & IS_REFUSAL == 0 {
                self.said.insert(answer);
            }
            if flags::has_reset(&form.data) {
                self.resting.insert(answer, now);
            }
            let Some(group) = form.data.group else { break };
            let Some(group_form) = forms.get(group) else { break };
            if group_form.data.flags & REPEATS_FREELY == 0 {
                let said = self.of_group.entry(group).or_default();
                if !said.contains(&answer) {
                    said.push(answer);
                }
            }
            seen.push(answer);
            if group_form.data.flags & IS_SAID_WITH_MEMBERS != 0 && !seen.contains(&group) {
                next = Some(group);
            }
        }
    }

    /// Lets answers be said again whose time is over. `globals` gives the values of variables.
    ///
    /// This is often too late, as the original adds the time to the hour at which the answer was said, and compares that
    /// with the hour of the day. An answer with more than about two days waits forever.
    pub fn wake(&mut self, forms: &Forms, now: Date, mut globals: impl FnMut(Link<Global>) -> f32) {
        self.resting.retain(|&answer, said| {
            forms.get(answer).is_some_and(|form| {
                let days = match form.data.reset_global {
                    Some(global) => globals(global),
                    None => f32::from(form.data.reset_time) * (1.0 / 65_535.0),
                };
                !said.is_over_after(days, now)
            })
        });
    }

    /// Remembers a rumor that the player heard.
    pub fn add_rumor(&mut self, answer: Link<Answer>) {
        self.rumors.push(answer);
    }

    /// Lets all rumors be told again.
    pub fn forget_rumors(&mut self) {
        self.rumors.clear();
    }

    /// Lets the answers of a topic be said again that are said once only. This happens to all topics of a quest that
    /// begins anew.
    pub fn forget_topic(&mut self, forms: &Forms, topic: Link<Topic>) {
        for answer in forms.get(topic).into_iter().flat_map(|topic| &topic.data.answers) {
            if forms.get(*answer).is_some_and(|form| form.data.flags & IS_SAID_ONCE != 0) {
                self.said.remove(answer);
            }
        }
    }

    /// What a save has of an answer. All else of it is in what a save has of the player.
    pub fn changes(&self, answer: Link<Answer>) -> LineChanges {
        let mut changes = LineChanges::empty();
        changes.set(LineChanges::SAID, self.is_said(answer));
        // The save calls it marked, as that is all that one sees in a file.
        changes.set(LineChanges::MARKED, self.is_heard(answer));
        changes
    }

    /// All answers that a save has to have, sorted by their numbers.
    pub fn changed(&self) -> Vec<(Link<Answer>, LineChanges)> {
        let answers: BTreeSet<_> = self.said.union(&self.heard).map(|answer| answer.id).collect();
        answers.into_iter().map(Link::new).map(|answer| (answer, self.changes(answer))).collect()
    }

    /// Takes over what a save has of an answer.
    pub fn load(&mut self, answer: Link<Answer>, changes: LineChanges) {
        if changes.contains(LineChanges::SAID) {
            self.said.insert(answer);
        }
        if changes.contains(LineChanges::MARKED) {
            self.heard.insert(answer);
        }
    }

    pub(super) fn is_rumor(&self, answer: Link<Answer>) -> bool {
        self.rumors.contains(&answer)
    }

    pub(super) fn is_of_this_round(&self, answer: Link<Answer>) -> bool {
        self.this_round.contains(&answer)
    }

    pub(super) fn add_to_round(&mut self, answer: Link<Answer>) {
        self.this_round.insert(answer);
    }

    pub(super) fn begin_round(&mut self, answers: &[Link<Answer>]) {
        for answer in answers {
            self.this_round.remove(answer);
        }
    }

    pub(super) fn is_said_in_group(&self, group: Link<Answer>, answer: Link<Answer>) -> bool {
        self.of_group.get(&group).is_some_and(|said| said.contains(&answer))
    }

    pub(super) fn forget_group(&mut self, group: Link<Answer>) {
        self.of_group.remove(&group);
    }
}
