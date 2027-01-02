//! Which answer is given.

use f4_core::random::Random;
use f4_forms::{Form, Forms, Link, answer::Answer, dialogue::Topic, quest::Quest};

use super::{
    Circumstances, Memory, Occasion, Talk, Topics,
    flags::{self, IS_LAST_RANDOM, IS_RANDOM, IS_SAID_ONCE, NEEDS_ACTIVATION, REPEATS_FREELY},
    topics::quest_of,
};

/// Which quests are asked for something to say.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Quests<'a> {
    /// All that run, the one with the greatest priority first. Those that are about to sleep do not belong here.
    Running(&'a [Link<Quest>]),
    /// This one, as the speaker talks about nothing else.
    Only(Link<Quest>),
}

/// Picks answers.
///
/// The order in which conditions are asked and dice are thrown is that of the original.
#[derive(Debug)]
pub struct Chooser<'a, C> {
    /// What the plugins say.
    pub forms: &'a Forms,
    /// The topics of these.
    pub topics: &'a Topics,
    /// What was said so far.
    pub memory: &'a mut Memory,
    /// What chance depends on.
    pub dice: &'a mut Random,
    /// The rest of the game.
    pub circumstances: &'a mut C,
}

impl<C: Circumstances> Chooser<'_, C> {
    /// What somebody says about a topic.
    ///
    /// Answers are tried in their order. The first one that can be said is taken, unless it is one of several from
    /// which chance picks. Groups are treated like answers, and then something in them is chosen in the same way.
    pub fn answer(&mut self, topic: Link<Topic>, talk: Talk) -> Option<Link<Answer>> {
        self.answer_in(topic, None, talk)
    }

    /// What somebody says on an occasion. All quests that have the same to say about can be chosen from.
    pub fn answer_on(&mut self, occasion: Occasion, quests: Quests<'_>, talk: Talk) -> Option<Link<Answer>> {
        let mut candidates = Vec::new();
        match quests {
            Quests::Only(quest) => {
                self.collect_of_quest(quest, occasion, talk, &mut candidates);
            }
            Quests::Running(quests) => {
                // A quest that only has something for idle moments is not asked for a hello.
                let has_topics = |quest: &&Link<Quest>| self.topics.of_quest(**quest, occasion).next().is_some();
                let quests: Vec<_> = quests.iter().filter(has_topics).copied().collect();
                for quest in quests {
                    if self.collect_of_quest(quest, occasion, talk, &mut candidates) {
                        break;
                    }
                }
            }
        }
        let chosen = self.pick(candidates, talk)?;
        if self.topic_of(chosen).is_some_and(|topic| flags::says_all_first(&topic.data)) {
            self.memory.add_to_round(chosen);
        }
        Some(chosen)
    }

    /// Chooses an answer of a topic, or of one of its groups.
    fn choose(&mut self, topic: Link<Topic>, group: Option<Link<Answer>>, talk: Talk) -> Option<Link<Answer>> {
        let (forms, topics) = (self.forms, self.topics);
        let says_all_first = flags::says_all_first(&forms.get(topic)?.data);
        let limited_group = group.filter(|&group| self.says_all_first_in(group));
        let mut possible = Vec::new();
        let mut is_repeated = Vec::new();
        for &answer in topics.answers(topic, group) {
            let Some(form) = forms.get(answer) else { continue };
            if flags::has_reset(&form.data) && self.memory.is_resting(answer) {
                continue;
            }
            if limited_group.is_some_and(|group| self.memory.is_said_in_group(group, answer)) {
                is_repeated.push(answer);
                continue;
            }
            if !self.can_say(form, talk) {
                continue;
            }
            if form.data.flags & IS_RANDOM == 0 {
                // Those after the random ones are only for when none of them is possible.
                if possible.is_empty() {
                    possible.push(answer);
                }
                break;
            }
            if says_all_first && self.memory.is_of_this_round(answer) {
                is_repeated.push(answer);
            } else {
                possible.push(answer);
            }
            if form.data.flags & IS_LAST_RANDOM != 0 {
                break;
            }
        }
        // All was said, so it begins anew. In a group, the original does not ask again whether these are possible.
        if possible.is_empty() && (says_all_first || limited_group.is_some()) {
            self.memory.begin_round(&is_repeated);
            possible = is_repeated;
        }
        let chosen = match possible[..] {
            [] => return None,
            [only] => only,
            _ => possible[self.dice.index_between(0, possible.len() as u32) as usize],
        };
        if flags::is_group(forms.get(chosen)?.flags) { self.choose(topic, Some(chosen), talk) } else { Some(chosen) }
    }

    /// Adds what a quest has to say on an occasion, and tells whether no other quest is asked.
    fn collect_of_quest(
        &mut self,
        quest: Link<Quest>,
        occasion: Occasion,
        talk: Talk,
        candidates: &mut Vec<Link<Answer>>,
    ) -> bool {
        let (forms, topics) = (self.forms, self.topics);
        let adds_idle = forms.get(quest).is_some_and(|form| form.data.flags & flags::ADDS_IDLE_TO_HELLO != 0);
        if adds_idle && occasion == Occasion::HELLO {
            let both = topics.hello_and_idle(forms, quest);
            both.into_iter().flatten().any(|topic| self.collect_of_topic(quest, topic, talk, candidates))
        } else {
            topics.of_quest(quest, occasion).any(|topic| self.collect_of_topic(quest, topic, talk, candidates))
        }
    }

    fn collect_of_topic(
        &mut self,
        quest: Link<Quest>,
        topic: Link<Topic>,
        talk: Talk,
        candidates: &mut Vec<Link<Answer>>,
    ) -> bool {
        (self.is_player_speaking(talk) || self.quest_allows(quest, talk)) && self.collect(topic, None, talk, candidates)
    }

    /// Adds all that can be said about a topic, or that is in one of its groups, and tells whether that is enough.
    ///
    /// A group is added together with what is in it, if it is random itself. This is how the original does it.
    fn collect(
        &mut self,
        topic: Link<Topic>,
        group: Option<Link<Answer>>,
        talk: Talk,
        candidates: &mut Vec<Link<Answer>>,
    ) -> bool {
        let (forms, topics) = (self.forms, self.topics);
        let Some(topic_form) = forms.get(topic).filter(|form| !form.is_deleted()) else { return false };
        let says_all_first = flags::says_all_first(&topic_form.data);
        let is_rumor = Occasion::Known(topic_form.data.occasion) == Occasion::RUMOR;
        let limited_group = group.filter(|&group| self.says_all_first_in(group));
        let mut is_repeated = Vec::new();
        let mut is_enough = false;
        for &answer in topics.answers(topic, group) {
            let Some(form) = forms.get(answer) else { continue };
            let is_used_up = if flags::has_reset(&form.data) {
                self.memory.is_resting(answer)
            } else {
                is_rumor && self.memory.is_rumor(answer)
            };
            if is_used_up
                || limited_group.is_some_and(|group| self.memory.is_said_in_group(group, answer))
                || !self.can_say(form, talk)
                || flags::is_group(form.flags) && !self.collect_group(topic, answer, talk, candidates)
            {
                continue;
            }
            if says_all_first && self.memory.is_of_this_round(answer) {
                is_repeated.push(answer);
                continue;
            }
            let is_random = form.data.flags & IS_RANDOM != 0;
            let is_last = form.data.flags & IS_LAST_RANDOM != 0;
            if candidates.is_empty() || is_random || is_last {
                candidates.push(answer);
            }
            if !is_random || is_last {
                is_enough = true;
                break;
            }
        }
        if says_all_first && candidates.is_empty() {
            self.memory.begin_round(&is_repeated);
            candidates.append(&mut is_repeated);
        }
        is_enough
    }

    /// Adds what is in a group, and tells whether there was anything. If all of it was said, it begins anew.
    fn collect_group(
        &mut self,
        topic: Link<Topic>,
        group: Link<Answer>,
        talk: Talk,
        candidates: &mut Vec<Link<Answer>>,
    ) -> bool {
        let before = candidates.len();
        if self.collect(topic, Some(group), talk, candidates) || candidates.len() != before {
            return true;
        }
        if !self.says_all_first_in(group) {
            return false;
        }
        self.memory.forget_group(group);
        self.collect(topic, Some(group), talk, candidates) || candidates.len() != before
    }

    /// Lets chance pick one, and something in it if it is a group.
    fn pick(&mut self, mut candidates: Vec<Link<Answer>>, talk: Talk) -> Option<Link<Answer>> {
        while !candidates.is_empty() {
            let place = self.dice.index_between(0, candidates.len() as u32) as usize;
            let chosen = candidates[place];
            let form = self.forms.get(chosen)?;
            if !flags::is_group(form.flags) {
                return Some(chosen);
            }
            let topic = form.data.topic?;
            let mut answer = self.answer_in(topic, Some(chosen), talk);
            if answer.is_none() && self.says_all_first_in(chosen) {
                self.memory.forget_group(chosen);
                answer = self.answer_in(topic, Some(chosen), talk);
            }
            if answer.is_some() {
                return answer;
            }
            candidates.remove(place);
        }
        None
    }

    /// The same as [`answer`](Self::answer), also for a group of the topic.
    fn answer_in(&mut self, topic: Link<Topic>, group: Option<Link<Answer>>, talk: Talk) -> Option<Link<Answer>> {
        let form = self.forms.get(topic).filter(|form| !form.is_deleted())?;
        let quest = quest_of(&form.data).filter(|&quest| self.circumstances.is_running(quest))?;
        let is_possible = form.data.occasion == flags::SCENE || self.quest_allows(quest, talk);
        if is_possible { self.choose(topic, group, talk) } else { None }
    }

    /// Whether all that an answer needs is there.
    fn can_say(&mut self, answer: &Form<Answer>, talk: Talk) -> bool {
        let data = &answer.data;
        if answer.is_deleted() {
            return false;
        }
        if data.flags & IS_SAID_ONCE != 0 && self.memory.is_said(Link::new(answer.id)) {
            return false;
        }
        let needs_activation = data.flags & NEEDS_ACTIVATION != 0;
        if needs_activation && talk.speaker.is_some_and(|speaker| !self.circumstances.is_activated(speaker)) {
            return false;
        }
        let topic = data.topic.and_then(|topic| self.forms.get(topic));
        let quest = topic.and_then(|topic| quest_of(&topic.data));
        let asks_quest = topic.is_some_and(|topic| topic.data.occasion != flags::SCENE);
        if asks_quest && quest.is_some_and(|quest| !self.quest_allows(quest, talk)) {
            return false;
        }
        data.conditions.hold(|condition| self.circumstances.is_true(condition, talk, quest))
    }

    /// Whether the conditions hold that a quest has for all that is said about it.
    fn quest_allows(&mut self, quest: Link<Quest>, talk: Talk) -> bool {
        let Some(form) = self.forms.get(quest) else { return true };
        form.data.conditions.hold(|condition| self.circumstances.is_true(condition, talk, Some(quest)))
    }

    fn says_all_first_in(&self, group: Link<Answer>) -> bool {
        self.forms.get(group).is_some_and(|form| form.data.flags & REPEATS_FREELY == 0)
    }

    fn is_player_speaking(&self, talk: Talk) -> bool {
        talk.speaker.is_some() && talk.speaker == self.circumstances.player()
    }

    fn topic_of(&self, answer: Link<Answer>) -> Option<&Form<Topic>> {
        self.forms.get(self.forms.get(answer)?.data.topic?)
    }
}
