//! Scripts that stand still until something in the game has ended.

use std::{collections::HashMap, hash::Hash, mem};

use f4_core::name::Name;
use f4_forms::FormId;

use crate::{Event, Handle, Related, Request, StackId, Waiting};

/// Scripts that wait for the end of a walk, a sound, a quest's beginning or a stage of a quest. All get a `bool`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Waits {
    /// By the number of the walk.
    walks: HashMap<u32, StackId>,
    /// By the number of the sound.
    sounds: HashMap<u32, Vec<StackId>>,
    /// By the number of the event that the story manager has to look at.
    stories: HashMap<u32, Vec<StackId>>,
    /// By quest.
    quests: HashMap<FormId, Vec<QuestWait>>,
    /// By quest and the number of the stage.
    stages: HashMap<(FormId, u16), StageWait>,
}

/// A script that waits until a quest runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct QuestWait {
    stack: StackId,
    /// The stage that the quest gets then. The script waits for that too.
    stage: Option<u16>,
}

/// Scripts that wait until everything in a stage is done.
#[derive(Clone, Debug, Default, PartialEq)]
struct StageWait {
    stacks: Vec<StackId>,
    /// The parts of the stage, and whether each is done.
    parts: Vec<(u8, bool)>,
    /// How many are not done.
    left: usize,
}

/// What became of a quest that was asked to begin, or to stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuestOutcome {
    /// It runs.
    Started,
    /// It has stopped.
    Stopped,
    /// It cannot begin.
    Failed,
}

/// What is told when a quest stops, before anybody who [waited](Waits::end_quest_wait) for it goes on: the scripts of the
/// quest first, and then those of its aliases. `related` gives those who are told of all that happens to a thing.
///
/// After that, all that these scripts have asked for [ends](super::Registrations::forget).
pub fn quest_shutdown(quest: Handle, aliases: &[Handle], related: impl Fn(Handle) -> Vec<Related>) -> Vec<Event> {
    let tell = |target, name| Event { also: related(target), ..Event::new(target, Name::new(name), Vec::new()) };
    let of_aliases = aliases.iter().map(|&alias| tell(alias, "OnAliasShutdown"));
    std::iter::once(tell(quest, "OnQuestShutdown")).chain(of_aliases).collect()
}

impl Waits {
    /// Lets a script wait until an actor has come to the end of a walk, or cannot get there.
    ///
    /// If another one already waits for the same walk, that one never goes on, as in the original.
    pub fn wait_for_walk(&mut self, waiting: Waiting<bool>, walk: u32) {
        self.walks.insert(walk, waiting.stack());
    }

    /// Ends a walk.
    pub fn end_walk(&mut self, walk: u32, has_arrived: bool, requests: &mut Vec<Request>) {
        requests.extend(self.walks.remove(&walk).map(|stack| Waiting::new(stack).done(has_arrived)));
    }

    /// Lets a script wait until a sound is over.
    pub fn wait_for_sound(&mut self, waiting: Waiting<bool>, sound: u32) {
        self.sounds.entry(sound).or_default().push(waiting.stack());
    }

    /// Ends a sound. `was_played` is `false` if something went wrong.
    pub fn end_sound(&mut self, sound: u32, was_played: bool, requests: &mut Vec<Request>) {
        end_all(&mut self.sounds, sound, was_played, requests);
    }

    /// Lets a script wait until the story manager has looked at an event.
    pub fn wait_for_story(&mut self, waiting: Waiting<bool>, event: u32) {
        self.stories.entry(event).or_default().push(waiting.stack());
    }

    /// Says that the story manager has looked at an event, and whether a quest began.
    pub fn end_story(&mut self, event: u32, has_begun_quest: bool, requests: &mut Vec<Request>) {
        end_all(&mut self.stories, event, has_begun_quest, requests);
    }

    /// Lets a script wait until a quest runs. With a `stage`, the quest gets that one then, and the script waits until
    /// everything in the stage is done.
    pub fn wait_for_quest(&mut self, waiting: Waiting<bool>, quest: FormId, stage: Option<u16>) {
        self.quests.entry(quest).or_default().push(QuestWait { stack: waiting.stack(), stage });
    }

    /// Says what became of a quest. Those who waited for it go on, in the order in which they began to wait.
    ///
    /// Who wants a stage waits for it from then on, as with [`wait_for_stage`](Self::wait_for_stage), and `set_stage` has
    /// to set it. It gets `self` and the requests back, as parts of the stage can be done at once, and gives whether there
    /// is such a stage. If not, the script gets `false`.
    pub fn end_quest_wait(
        &mut self,
        quest: FormId,
        outcome: QuestOutcome,
        parts: impl Fn(u16) -> Vec<u8>,
        mut set_stage: impl FnMut(&mut Self, u16, &mut Vec<Request>) -> bool,
        requests: &mut Vec<Request>,
    ) {
        for QuestWait { stack, stage } in self.quests.remove(&quest).unwrap_or_default() {
            let waiting = Waiting::new(stack);
            let result = match (outcome, stage) {
                (QuestOutcome::Started, Some(stage)) => {
                    self.wait_for_stage(waiting, quest, stage, &parts(stage));
                    if set_stage(self, stage, requests) {
                        continue;
                    }
                    self.stop_waiting_for_stage(waiting, quest, stage);
                    false
                }
                (QuestOutcome::Started, None) | (QuestOutcome::Stopped, _) => true,
                (QuestOutcome::Failed, _) => false,
            };
            requests.push(waiting.done(result));
        }
    }

    /// Lets a script wait until everything in a stage of a quest is done. `parts` are the numbers of what is in it, and
    /// only matter if nobody waits for the stage yet.
    pub fn wait_for_stage(&mut self, waiting: Waiting<bool>, quest: FormId, stage: u16, parts: &[u8]) {
        let wait = self.stages.entry((quest, stage)).or_insert_with(|| {
            let mut wait = StageWait { left: parts.len(), ..StageWait::default() };
            for &part in parts {
                // Two parts with the same number are both counted, but only one can be done. So that stage never ends.
                if !wait.parts.contains(&(part, false)) {
                    wait.parts.push((part, false));
                }
            }
            wait
        });
        wait.stacks.push(waiting.stack());
    }

    /// Takes back [`wait_for_stage`](Self::wait_for_stage). The script does not go on by this.
    pub fn stop_waiting_for_stage(&mut self, waiting: Waiting<bool>, quest: FormId, stage: u16) {
        let Some(wait) = self.stages.get_mut(&(quest, stage)) else { return };
        if let Some(place) = wait.stacks.iter().position(|&stack| stack == waiting.stack()) {
            wait.stacks.remove(place);
        }
        if wait.stacks.is_empty() {
            self.stages.remove(&(quest, stage));
        }
    }

    /// Says that a part of a stage is done. After the last one, those go on who waited for the stage.
    pub fn end_stage_part(&mut self, quest: FormId, stage: u16, part: u8, requests: &mut Vec<Request>) {
        let Some(wait) = self.stages.get_mut(&(quest, stage)) else { return };
        if let Some((_, is_done)) = wait.parts.iter_mut().find(|(other, is_done)| *other == part && !is_done) {
            *is_done = true;
            wait.left = wait.left.saturating_sub(1);
        }
        if wait.left == 0 {
            requests.extend(mem::take(&mut wait.stacks).into_iter().map(|stack| Waiting::new(stack).done(true)));
            self.stages.remove(&(quest, stage));
        }
    }
}

/// Lets all go on who waited for something.
fn end_all<K: Hash + Eq>(waits: &mut HashMap<K, Vec<StackId>>, key: K, result: bool, requests: &mut Vec<Request>) {
    let stacks = waits.remove(&key).unwrap_or_default();
    requests.extend(stacks.into_iter().map(|stack| Waiting::new(stack).done(result)));
}
