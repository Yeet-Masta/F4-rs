//! What comes of it when the player tries to persuade somebody.

use std::collections::{HashMap, HashSet};

use f4_core::random::Random;
use f4_forms::{
    Forms, Link,
    answer::Answer,
    dialogue::Topic,
    quest::Quest,
    scene::{ActionKind, Scene},
};

use crate::dialogue::{Date, Memory};

/// Lines with which the player tried to persuade people.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Persuading {
    /// Whether they worked. What is not here can be tried.
    results: HashMap<Link<Answer>, bool>,
    /// When lines were tried that can be tried again on another day.
    again: HashMap<Link<Answer>, Date>,
    /// The line that the player has tried last, unless they said something else since.
    tried: Option<Link<Answer>>,
    /// Whether there is nothing to get for it any more.
    is_rewarded: bool,
    /// What comes of everything, if a command of the console wants that.
    pub always: Option<bool>,
}

/// What can be tried again after a day, instead of once.
const REPEATABLE: std::ops::RangeInclusive<u32> = 5..=7;

impl Persuading {
    /// All lines that the player has tried, and whether they worked.
    pub(super) fn results(&self) -> impl Iterator<Item = (Link<Answer>, bool)> {
        self.results.iter().map(|(&answer, &has_worked)| (answer, has_worked))
    }

    /// Puts other results in the place of all.
    pub(super) fn set_results(&mut self, results: impl Iterator<Item = (Link<Answer>, bool)>) {
        self.results = results.collect();
    }

    /// Whether a line worked, if the player has tried it.
    pub fn result(&self, answer: Link<Answer>) -> Option<bool> {
        self.results.get(&answer).copied()
    }

    /// Whether any line of a topic worked. The first failure counts more than what comes behind it.
    pub fn result_of_topic(&self, forms: &Forms, topic: Link<Topic>) -> Option<bool> {
        let answers = forms.get(topic).map_or(&[][..], |topic| &topic.data.answers);
        let mut result = None;
        for &answer in answers {
            if result == Some(false) {
                break;
            }
            result = self.result(answer).or(result);
        }
        result
    }

    /// Notes what came of a line.
    pub fn set_result(&mut self, forms: &Forms, answer: Link<Answer>, has_worked: bool, now: Date) {
        if forms.get(answer).is_some_and(|answer| REPEATABLE.contains(&answer.data.challenge)) {
            self.again.insert(answer, now);
        }
        self.results.insert(answer, has_worked);
    }

    /// Whether the player has just failed to persuade somebody.
    pub fn has_failed(&self) -> bool {
        self.tried.and_then(|answer| self.result(answer)) == Some(false)
    }

    /// Whether there is a reward for what has just worked.
    pub fn has_reward(&self) -> bool {
        !self.is_rewarded && self.tried.and_then(|answer| self.result(answer)) == Some(true)
    }

    /// Takes the reward for what has just worked, if there is one. It is the line that the experience depends on.
    pub fn take_reward(&mut self) -> Option<Link<Answer>> {
        let answer = self.tried.filter(|_| self.has_reward())?;
        self.is_rewarded = true;
        Some(answer)
    }

    /// Lets the player say a line, which decides what comes of it. `chance` is in percent.
    pub fn attempt(
        &mut self,
        forms: &Forms,
        answer: Link<Answer>,
        chance: impl FnOnce() -> f32,
        now: Date,
        dice: &mut Random,
    ) {
        if forms.get(answer).is_none_or(|answer| answer.data.challenge == 0) {
            (self.tried, self.is_rewarded) = (None, false);
            return;
        }
        self.tried = Some(answer);
        self.is_rewarded = self.result(answer).is_some();
        if !self.is_rewarded {
            // The chance is never below zero.
            let has_worked = self.always.unwrap_or_else(|| {
                let chance = chance() as u32;
                dice.index_between(0, u32::MAX) % 100 < chance
            });
            self.set_result(forms, answer, has_worked, now);
        }
    }

    /// Lets the player try again what a day has passed for, and what was forgotten in another way.
    pub fn wake(&mut self, memory: &mut Memory, now: Date) {
        let results = &mut self.results;
        self.again.retain(|answer, &mut tried| {
            let waits = results.contains_key(answer) && !tried.is_over_after(1.0, now);
            if !waits {
                results.remove(answer);
                memory.forget_heard(*answer);
            }
            waits
        });
    }

    /// Lets the player try everything again that they can choose in the scenes of a quest.
    pub fn forget_quest(&mut self, forms: &Forms, memory: &mut Memory, quest: Link<Quest>) {
        for scene in forms.scenes.iter().filter(|scene| scene.data.quest == Some(quest)) {
            self.forget_scene(forms, memory, &scene.data);
        }
    }

    fn forget_scene(&mut self, forms: &Forms, memory: &mut Memory, scene: &Scene) {
        let choices = scene.actions.iter().filter_map(|action| match &action.kind {
            ActionKind::PlayerChoice { player, .. } => Some(player.lines),
            _ => None,
        });
        let topics: HashSet<_> = choices.flatten().filter_map(|line| line.topic).collect();
        for topic in topics.into_iter().filter_map(|topic| forms.get(topic)) {
            for answer in &topic.data.answers {
                self.results.remove(answer);
                memory.forget_heard(*answer);
            }
        }
    }
}
