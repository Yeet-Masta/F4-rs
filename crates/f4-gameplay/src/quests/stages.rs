//! Stages: what happens when a quest gets on.

use f4_forms::{FormId, quest::Quest};

use super::{
    Quests, Request, State, Surroundings,
    flags::{EntryFlags, QuestFlags, StageFlags},
    request::Notice,
    state::{ObjectiveState, stage_place},
    world::Asked,
};

/// The [`kind`](Quest::kind) of quests that are listed together with small tasks. Nobody is told that they begin.
pub(super) const MISCELLANEOUS: u8 = 6;

impl Quests {
    /// Brings a quest to a stage, and says whether something happens there. Nothing does if it is there already, unless
    /// it can repeat stages, or if it does not go on.
    pub fn set_stage(&mut self, quest: FormId, stage: u16, with: &mut Surroundings<'_>) -> bool {
        let Some(record) = with.forms.quests.get(quest) else { return false };
        let Some(place) = stage_place(&record.data, stage) else { return false };
        if !self.get(quest).is_some_and(State::is_enabled) {
            return false;
        }
        let happens = self.enter_stage(quest, place, with);
        self.requests.push(Request::StageChanged(quest));
        happens
    }

    /// Brings a quest to all stages with this flag.
    pub(super) fn enter_stages(&mut self, quest: FormId, flag: StageFlags, with: &mut Surroundings<'_>) {
        let Some(record) = with.forms.quests.get(quest) else { return };
        for (place, stage) in record.data.stages.iter().enumerate() {
            if StageFlags::from_bits_retain(stage.flags).contains(flag) {
                self.enter_stage(quest, place, with);
            }
        }
    }

    fn enter_stage(&mut self, quest: FormId, place: usize, with: &mut Surroundings<'_>) -> bool {
        let Some((state, record)) = self.both(quest, with.forms) else { return false };
        let stage = &record.data.stages[place];
        let flags = StageFlags::from_bits_retain(stage.flags);
        let is_new = !std::mem::replace(&mut state.done[place], true);
        let happens = is_new || state.flags.contains(QuestFlags::REPEATS_STAGES);
        if happens {
            if flags.contains(StageFlags::KEEPS_TEXTS) {
                state.flags.insert(QuestFlags::KEEPS_TEXTS);
            }
            for entry in 0..stage.entries.len() {
                // The number of an entry has one byte.
                let entry = entry as u8;
                if flags.intersects(StageFlags::START | StageFlags::END) {
                    self.running.wait_for(quest, stage.number, entry);
                }
                self.resolve_entry(quest, place, entry, with);
            }
        }
        if let Some(state) = self.states.get_mut(&quest) {
            // Scripts may have brought it further.
            state.stage = state.stage.max(stage.number);
        }
        happens && !stage.entries.is_empty()
    }

    fn resolve_entry(&mut self, quest: FormId, stage_place: usize, number: u8, with: &mut Surroundings<'_>) {
        let Some((state, record)) = self.both(quest, with.forms) else { return };
        let stage = &record.data.stages[stage_place];
        let Some(entry) = stage.entries.get(usize::from(number)) else { return };
        let asked = Asked { quest: Some((quest, state)), event: state.event(), ..Asked::PLAYER };
        if !with.world.holds(&entry.conditions, &asked) {
            self.entry_done(quest, stage.number, number);
            return;
        }
        let flags = EntryFlags::from_bits_retain(entry.flags);
        if flags.contains(EntryFlags::COMPLETES) {
            self.complete(quest, &record.data);
            self.journal.forget_targets(quest);
        }
        if flags.contains(EntryFlags::FAILS) {
            self.fail(quest, &record.data);
            self.journal.forget_targets(quest);
        }
        if entry.text.is_some() {
            let repeats = self.get(quest).is_some_and(|state| state.flags.contains(QuestFlags::REPEATS_STAGES));
            let is_new = self.journal.add_entry(quest, stage.number, number, repeats);
            if let Some(next) = entry.next_quest
                && is_new
                && flags.contains(EntryFlags::COMPLETES)
            {
                self.start(next.id);
            }
            if let Some(text) = self.states.get_mut(&quest).and_then(|state| state.texts.current_mut()) {
                text.entry = (stage.number, number);
            }
        }
        self.requests.push(Request::Entry { quest, stage: stage.number, entry: number });
    }

    /// Marks a quest as finished. Also if it was already, the original tells that it is.
    fn complete(&mut self, quest: FormId, record: &Quest) {
        if let Some(state) = self.states.get_mut(&quest)
            && !state.flags.contains(QuestFlags::COMPLETED)
        {
            state.flags.insert(QuestFlags::COMPLETED);
            let is_announced = state.flags.contains(QuestFlags::ANNOUNCED);
            self.requests.push(Request::Completed(quest));
            self.requests.push(Request::Reward { quest, experience: record.experience.map(|global| global.id) });
            if is_announced {
                self.requests.push(Request::Show { notice: Notice::Completed, quest });
            }
            self.stop_following(quest, record);
        }
        self.requests.push(Request::StatusChanged(quest));
    }

    /// Marks a quest as failed, unless it is finished.
    fn fail(&mut self, quest: FormId, record: &Quest) {
        let Some(state) = self.states.get_mut(&quest) else { return };
        if state.flags.intersects(QuestFlags::COMPLETED | QuestFlags::FAILED) {
            return;
        }
        // In the original, a failed quest is finished too.
        state.flags.insert(QuestFlags::COMPLETED | QuestFlags::FAILED);
        if state.flags.contains(QuestFlags::ANNOUNCED) {
            self.requests.push(Request::Show { notice: Notice::Failed, quest });
        }
        self.stop_following(quest, record);
        self.requests.push(Request::StatusChanged(quest));
    }

    fn stop_following(&mut self, quest: FormId, record: &Quest) {
        if record.kind != MISCELLANEOUS
            && let Some(state) = self.states.get_mut(&quest)
        {
            state.flags.remove(QuestFlags::ACTIVE);
            self.requests.push(Request::ActiveChanged(quest));
        }
    }

    /// Lets the player finish a quest, as scripts can.
    pub fn complete_quest(&mut self, quest: FormId, with: &Surroundings<'_>) {
        if let Some(record) = with.forms.quests.get(quest) {
            self.complete(quest, &record.data);
        }
    }

    /// Lets the player follow a quest, or no longer: whether its markers are shown.
    pub fn set_active(&mut self, quest: FormId, is_active: bool) {
        if let Some(state) = self.states.get_mut(&quest) {
            state.flags.set(QuestFlags::ACTIVE, is_active);
            self.requests.push(Request::ActiveChanged(quest));
        }
    }

    /// Lets a quest be as if it had never been anywhere.
    pub fn reset(&mut self, quest: FormId) {
        let Some(state) = self.states.get_mut(&quest) else { return };
        state.done.fill(false);
        state.stage = 0;
        state.objectives.fill(ObjectiveState::Dormant);
        state.flags.remove(QuestFlags::COMPLETED | QuestFlags::FAILED | QuestFlags::ANNOUNCED);
        self.requests.extend([Request::ForgetLines(quest), Request::StatusChanged(quest)]);
    }
}
