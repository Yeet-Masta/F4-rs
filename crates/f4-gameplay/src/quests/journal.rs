//! What the player knows of quests: objectives, entries and where markers lead.

use std::collections::BTreeMap;

use f4_forms::{FormId, quest::Quest};

use super::{
    Quests, Request, State, Surroundings,
    flags::{ObjectiveFlags, QuestFlags},
    request::Notice,
    stages::MISCELLANEOUS,
    state::{ObjectiveState, objective_place},
    world::Asked,
};

/// What the player knows of quests.
#[derive(Clone, Debug, Default)]
pub struct Journal {
    objectives: Vec<ShownObjective>,
    entries: Vec<Entry>,
    /// The targets of each quest whose markers lead somewhere.
    targets: BTreeMap<FormId, Vec<TargetPlace>>,
    /// How long it can become.
    pub limits: JournalLimits,
}

/// An objective in the journal. It stays there with its text if the quest begins anew.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShownObjective {
    /// The quest.
    pub quest: FormId,
    /// The number of the objective.
    pub objective: u16,
    /// Which [texts](super::text::Texts) of the quest belong to it.
    pub instance: u32,
    /// What became of it.
    pub state: ObjectiveState,
}

/// An entry in the journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The quest.
    pub quest: FormId,
    /// The number of the stage.
    pub stage: u16,
    /// Which of its entries.
    pub number: u8,
}

/// A target of an objective, by their places in the record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetPlace {
    /// The objective.
    pub objective: usize,
    /// The target of it.
    pub target: usize,
}

/// How long the journal is.
#[derive(Clone, Copy, Debug)]
pub struct JournalLimits {
    /// `iMaxQuestObjectives`: if there are more, those of the quest that came first vanish.
    pub most_objectives: u32,
}

impl Default for JournalLimits {
    fn default() -> Self {
        Self { most_objectives: 3000 }
    }
}

impl Journal {
    /// The objectives, in the order in which they are shown.
    pub fn objectives(&self) -> &[ShownObjective] {
        &self.objectives
    }

    /// The entries, the newest first.
    pub fn entries(&self) -> impl Iterator<Item = Entry> {
        self.entries.iter().rev().copied()
    }

    /// The targets of a quest whose markers lead somewhere.
    pub fn targets(&self, quest: FormId) -> &[TargetPlace] {
        self.targets.get(&quest).map_or(&[], Vec::as_slice)
    }

    /// Writes an entry down and says whether it did, as the same is not there twice unless the quest can `repeat` stages.
    pub(super) fn add_entry(&mut self, quest: FormId, stage: u16, number: u8, repeats: bool) -> bool {
        let entry = Entry { quest, stage, number };
        let is_new = repeats || !self.entries.contains(&entry);
        if is_new {
            self.entries.push(entry);
        }
        is_new
    }

    pub(super) fn forget_targets(&mut self, quest: FormId) {
        self.targets.remove(&quest);
    }

    fn has(&self, quest: FormId, objective: u16, instance: u32) -> bool {
        self.place(quest, objective, instance).is_some()
    }

    fn place(&self, quest: FormId, objective: u16, instance: u32) -> Option<usize> {
        let is_it =
            |shown: &ShownObjective| (shown.quest, shown.objective, shown.instance) == (quest, objective, instance);
        self.objectives.iter().position(is_it)
    }

    /// Puts a new objective behind the ones before it that it belongs together with, or before the first one after it.
    fn insert(&mut self, new: ShownObjective, block: &[u16]) {
        let mut place = self.objectives.len();
        for (index, shown) in self.objectives.iter().enumerate() {
            if shown.quest != new.quest || shown.instance != new.instance || !block.contains(&shown.objective) {
                continue;
            }
            if new.objective > shown.objective {
                place = index + 1;
            } else {
                place = index;
                break;
            }
        }
        self.objectives.insert(place, new);
    }

    fn shorten(&mut self) {
        if self.objectives.len() > self.limits.most_objectives as usize
            && let Some(first) = self.objectives.first().map(|shown| shown.quest)
        {
            let last = self.objectives.iter().position(|shown| shown.quest != first);
            self.objectives.drain(..last.unwrap_or(self.objectives.len()));
        }
    }
}

/// The places of an objective and of those of which it is enough to do one together with it.
fn block(quest: &Quest, place: usize) -> std::ops::Range<usize> {
    let belongs_to_previous = |place: usize| {
        ObjectiveFlags::from_bits_retain(quest.objectives[place].flags).contains(ObjectiveFlags::OR_PREVIOUS)
    };
    let end = (place + 1..quest.objectives.len()).find(|&next| !belongs_to_previous(next));
    let start = (1..=place).rev().find(|&place| !belongs_to_previous(place));
    start.unwrap_or(0)..end.unwrap_or(quest.objectives.len())
}

impl Quests {
    /// Changes what became of an objective. Nothing happens if the quest does not go on.
    ///
    /// If it is over, so are all of which it is enough to do one, as far as the player knows of them just as of this one.
    pub fn set_objective(&mut self, quest: FormId, objective: u16, to: ObjectiveState, with: &Surroundings<'_>) {
        let Some(record) = with.forms.quests.get(quest).map(|quest| &quest.data) else { return };
        let Some(place) = objective_place(record, objective) else { return };
        let Some(state) = self.states.get_mut(&quest) else { return };
        if !state.flags.intersects(QuestFlags::ENABLED | QuestFlags::WAITS_FOR_STAGE) {
            return;
        }
        let from = state.objectives[place];
        if to == ObjectiveState::Displayed {
            self.announce(quest, record, with);
            self.requests.push(Request::Show { notice: Notice::Objective(objective), quest });
        } else if to.is_over() {
            for other in block(record, place).filter(|&other| other != place) {
                let Some(state) = self.states.get_mut(&quest) else { return };
                if state.objectives[other].is_displayed() == to.is_displayed() {
                    state.objectives[other] = to;
                    self.show_objective(quest, record, other, with);
                }
            }
        }
        let Some(state) = self.states.get_mut(&quest) else { return };
        let can_be_told = !state.flags.contains(QuestFlags::COMPLETED) || record.kind == MISCELLANEOUS;
        if from == ObjectiveState::Displayed && can_be_told {
            let notice = match to {
                ObjectiveState::CompletedDisplayed => Some(Notice::ObjectiveCompleted(objective)),
                ObjectiveState::FailedDisplayed => Some(Notice::ObjectiveFailed(objective)),
                _ => None,
            };
            self.requests.extend(notice.map(|notice| Request::Show { notice, quest }));
        }
        self.requests.push(Request::ObjectiveChanged { quest, objective, from, to });
        state.objectives[place] = to;
        self.show_objective(quest, record, place, with);
    }

    fn objective_state(&self, quest: FormId, objective: u16, with: &Surroundings<'_>) -> ObjectiveState {
        let state = self.get(quest).zip(with.forms.quests.get(quest));
        state.and_then(|(state, record)| state.objective(&record.data, objective)).unwrap_or_default()
    }

    /// Marks all objectives of a quest as done.
    pub fn complete_objectives(&mut self, quest: FormId, with: &Surroundings<'_>) {
        for objective in with.forms.quests.get(quest).iter().flat_map(|quest| &quest.data.objectives) {
            let state = self.objective_state(quest, objective.number, with);
            self.set_objective(quest, objective.number, state.completed(), with);
        }
    }

    /// Marks all objectives of a quest as failed that are not done.
    pub fn fail_objectives(&mut self, quest: FormId, with: &Surroundings<'_>) {
        for objective in with.forms.quests.get(quest).iter().flat_map(|quest| &quest.data.objectives) {
            let state = self.objective_state(quest, objective.number, with);
            if !matches!(state, ObjectiveState::Completed | ObjectiveState::CompletedDisplayed) {
                self.set_objective(quest, objective.number, state.failed(), with);
            }
        }
    }

    /// Tells the player that a quest began, with its first objective. If the player follows no other one, they follow it.
    fn announce(&mut self, quest: FormId, record: &Quest, with: &Surroundings<'_>) {
        let Some(state) = self.states.get_mut(&quest).filter(|state| !state.flags.contains(QuestFlags::ANNOUNCED))
        else {
            return;
        };
        if record.kind != MISCELLANEOUS {
            state.flags.insert(QuestFlags::ANNOUNCED);
            self.requests.push(Request::Announced(quest));
            self.requests.push(Request::Show { notice: Notice::Started, quest });
        }
        if !self.follows_any(with) {
            self.set_active(quest, true);
        }
    }

    /// Whether the player follows a quest that still has something to do.
    fn follows_any(&self, with: &Surroundings<'_>) -> bool {
        self.journal.objectives.iter().any(|shown| {
            let is_active = self.get(shown.quest).is_some_and(|state| state.flags.contains(QuestFlags::ACTIVE));
            let record = with.forms.quests.get(shown.quest);
            let is_small = record.is_some_and(|quest| quest.data.kind == MISCELLANEOUS);
            is_active && (!is_small || shown.state == ObjectiveState::Displayed)
        })
    }

    /// Writes into the journal what became of an objective.
    fn show_objective(&mut self, quest: FormId, record: &Quest, place: usize, with: &Surroundings<'_>) {
        let Some(state) = self.states.get_mut(&quest) else { return };
        let objective = record.objectives[place].number;
        let instance = state.texts.instance();
        let now = state.objectives[place];
        if let Some(shown) = self.journal.place(quest, objective, instance) {
            self.journal.objectives[shown].state = now;
            return;
        }
        state.flags.insert(QuestFlags::KEEPS_TEXTS);
        let block: Vec<_> = record.objectives[block(record, place)].iter().map(|other| other.number).collect();
        self.journal.insert(ShownObjective { quest, objective, instance, state: now }, &block);
        self.journal.shorten();
        if now == ObjectiveState::Displayed {
            self.update_targets_of(quest, record, place, with);
        }
    }

    /// Looks again to what the markers of a quest lead.
    pub fn update_targets(&mut self, quest: FormId, with: &Surroundings<'_>) {
        let Some(record) = with.forms.quests.get(quest).map(|quest| &quest.data) else { return };
        let Some(state) = self.get(quest) else { return };
        if state.flags.contains(QuestFlags::COMPLETED) {
            self.journal.forget_targets(quest);
            return;
        }
        let instance = state.texts.instance();
        for (place, objective) in record.objectives.iter().enumerate() {
            if self.journal.has(quest, objective.number, instance) {
                self.update_targets_of(quest, record, place, with);
            }
        }
    }

    fn update_targets_of(&mut self, quest: FormId, record: &Quest, objective: usize, with: &Surroundings<'_>) {
        let Some(state) = self.states.get_mut(&quest) else { return };
        let listed = self.journal.targets.entry(quest).or_default();
        for target in 0..record.objectives[objective].targets.len() {
            let is_displayed = state.objectives[objective] == ObjectiveState::Displayed;
            if is_displayed {
                state.update_target(quest, record, [objective, target], with);
            }
            let leads_somewhere = is_displayed && !state.targets[objective][target].is_empty();
            let found = listed.iter().position(|&place| place == TargetPlace { objective, target });
            match found {
                None if leads_somewhere => listed.push(TargetPlace { objective, target }),
                Some(found) if !leads_somewhere => {
                    listed.swap_remove(found);
                }
                _ => {}
            }
        }
        if listed.is_empty() {
            self.journal.targets.remove(&quest);
        }
    }
}

impl State {
    /// Looks again to what the markers of one target lead.
    fn update_target(&mut self, quest: FormId, record: &Quest, place: [usize; 2], with: &Surroundings<'_>) {
        let [objective, number] = place;
        let target = &record.objectives[objective].targets[number];
        let holds = |reference| {
            let asked =
                Asked { subject: Some(reference), quest: Some((quest, self)), event: self.event(), ..Asked::default() };
            with.world.status(reference).is_some() && with.world.holds(&target.conditions, &asked)
        };
        let wanted = self.references(record, target.alias);
        let mut leads_to = self.targets[objective][number].clone();
        let mut index = 0;
        while let Some(reference) = leads_to.get(index) {
            if wanted.contains(reference) && holds(*reference) {
                index += 1;
            } else {
                leads_to.swap_remove(index);
            }
        }
        for &reference in wanted {
            if !leads_to.contains(&reference) && holds(reference) {
                leads_to.push(reference);
            }
        }
        self.targets[objective][number] = leads_to;
    }
}
