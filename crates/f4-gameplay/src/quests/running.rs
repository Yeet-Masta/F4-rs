//! Which quests go on, which begin and end, and what happens in the meantime.

use std::collections::{BTreeMap, VecDeque};

use f4_forms::{FormId, Forms};

use super::{
    Quests, Request, State, Surroundings,
    event::{Event, EventKind, Told},
    flags::{QuestFlags, StageFlags},
};

/// Quests on their way from one state to another, and events that wait.
#[derive(Clone, Debug, Default)]
pub(super) struct Running {
    /// Whether the quests have begun that start with the game.
    pub has_begun: bool,
    /// The quests that go on, those of the highest priority first.
    going: Vec<FormId>,
    starting: Vec<FormId>,
    stopping: Vec<FormId>,
    /// Quests that have ended but are still talked about.
    talked_about: Vec<FormId>,
    /// The entries of stages whose scripts are not done yet, as the stage and the entry.
    entries: BTreeMap<FormId, Vec<(u16, u8)>>,
    /// Events since the last update, and the number of the last one.
    told: Vec<(u32, Event)>,
    last_number: u32,
    /// Events that are dealt with now, and those after them.
    urgent: VecDeque<(u32, Event)>,
    waiting: VecDeque<(u32, Event)>,
}

/// What became of the wish that a quest begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Start {
    /// It cannot, as it has run before and runs only once.
    Refused,
    /// It will if its aliases can be filled. [`Request::Started`] or [`Request::CouldNotStart`] tells.
    Tried,
    /// Its aliases are being loaded.
    Begins,
    /// It goes on already.
    GoesOn,
}

impl Running {
    /// Waits for the script of an entry.
    pub fn wait_for(&mut self, quest: FormId, stage: u16, entry: u8) {
        self.entries.entry(quest).or_default().push((stage, entry));
    }

    /// Whether a quest goes on, begins or ends.
    pub fn is_started(&self, quest: FormId) -> bool {
        [&self.going, &self.starting, &self.stopping].iter().any(|quests| quests.contains(&quest))
    }
}

/// Removes what `is_over` says so of. The last one takes its place, as in the original.
fn remove_if(quests: &mut Vec<FormId>, mut is_over: impl FnMut(FormId) -> bool) {
    let mut place = 0;
    while let Some(&quest) = quests.get(place) {
        if is_over(quest) {
            quests.swap_remove(place);
        } else {
            place += 1;
        }
    }
}

impl Quests {
    /// The quests that go on, those of the highest priority first. Dialogue and scenes look at them in this order.
    pub fn running(&self) -> &[FormId] {
        &self.running.going
    }

    /// Lets all quests begin that start with the game. Those whose aliases cannot be filled do not go on.
    pub fn start_all(&mut self, with: &mut Surroundings<'_>) {
        if self.running.has_begun {
            return;
        }
        for quest in with.forms.quests.iter().map(|quest| quest.id) {
            if !self.get(quest).is_some_and(|state| state.flags.contains(QuestFlags::STARTS_ENABLED)) {
                continue;
            }
            if self.fill_aliases(quest, None, with) {
                self.begin(quest);
            } else if let Some(state) = self.states.get_mut(&quest) {
                state.flags.remove(QuestFlags::ENABLED);
            }
        }
        self.running.has_begun = true;
    }

    /// Wants a quest to begin. It is tried when its turn comes among the events.
    pub fn start(&mut self, quest: FormId) -> Start {
        let Some(state) = self.get(quest) else { return Start::Refused };
        if let Some(already) = state.start_if_enabled() {
            return already;
        }
        if !state.can_start() {
            return Start::Refused;
        }
        if let Some(event) = Event::quest_start(quest) {
            self.tell(event);
        }
        Start::Tried
    }

    /// Lets a quest begin at once.
    pub fn start_now(&mut self, quest: FormId, with: &mut Surroundings<'_>) -> Start {
        let Some(state) = self.get(quest) else { return Start::Refused };
        if let Some(already) = state.start_if_enabled() {
            return already;
        }
        if !state.can_start() || !self.fill_aliases(quest, None, with) {
            return Start::Refused;
        }
        self.begin(quest);
        Start::Begins
    }

    /// Lets a quest whose aliases are filled begin.
    fn begin(&mut self, quest: FormId) {
        self.reset(quest);
        let Some(state) = self.states.get_mut(&quest) else { return };
        (state.has_run, state.is_loading) = (true, true);
        state.flags.insert(QuestFlags::ENABLED);
        self.requests.push(Request::Load(quest));
        self.running.starting.push(quest);
    }

    /// Lets a quest end. The next [update](Self::update) brings it to its last stages.
    pub fn stop(&mut self, quest: FormId) {
        if let Some(state) = self.states.get_mut(&quest) {
            state.flags.remove(QuestFlags::ENABLED);
        }
    }

    /// Tells the story that something happened, and gives the event a number.
    pub fn tell(&mut self, event: Event) -> u32 {
        self.running.last_number += 1;
        self.running.told.push((self.running.last_number, event));
        self.running.last_number
    }

    /// The script of an entry is done. Quests that begin or end wait for it.
    pub fn entry_done(&mut self, quest: FormId, stage: u16, entry: u8) {
        let Some(waiting) = self.running.entries.get_mut(&quest) else { return };
        if let Some(place) = waiting.iter().position(|&waiting| waiting == (stage, entry)) {
            waiting.remove(place);
        }
        if waiting.is_empty() {
            self.running.entries.remove(&quest);
        }
    }

    /// Looks for quests that fit to what happened, as long as there is time for another event, then does what quests
    /// wait for that begin or end. The original does this once in each frame.
    pub fn update(&mut self, mut has_time: impl FnMut() -> bool, with: &mut Surroundings<'_>) {
        for (number, event) in std::mem::take(&mut self.running.told) {
            let queue = if event.kind.is_urgent { &mut self.running.urgent } else { &mut self.running.waiting };
            queue.push_back((number, event));
        }
        while has_time() {
            let next = self.running.urgent.pop_front().or_else(|| self.running.waiting.pop_front());
            let Some((number, event)) = next else { break };
            let began = self.deal_with(number, &event, with);
            self.requests.push(Request::EventDone { event: number, began });
        }
        self.update_running(with);
    }

    /// Lets quests begin that fit to an event, and says whether any does.
    fn deal_with(&mut self, number: u32, event: &Event, with: &mut Surroundings<'_>) -> bool {
        let found = match event.told.first() {
            Some(&Told::Form(quest)) if event.kind.letters == EventKind::QUEST_START => {
                let quest = quest.filter(|&quest| self.get(quest).is_some());
                let (can_begin, cannot): (Vec<_>, Vec<_>) =
                    quest.into_iter().partition(|&quest| self.fill_aliases(quest, None, with));
                self.requests.extend(cannot.into_iter().map(Request::CouldNotStart));
                can_begin
            }
            _ => self.find_quests(number, event, with),
        };
        let mut began = false;
        for quest in found {
            if !self.running.is_started(quest) {
                self.begin(quest);
                began = true;
            }
        }
        began
    }

    fn update_running(&mut self, with: &mut Surroundings<'_>) {
        let mut has_changed = false;

        let mut going = std::mem::take(&mut self.running.going);
        remove_if(&mut going, |quest| {
            let is_over = !self.get(quest).is_some_and(State::is_enabled);
            if is_over {
                self.begin_end(quest, with);
                has_changed = true;
            }
            is_over
        });
        self.running.going = going;

        let mut talked_about = std::mem::take(&mut self.running.talked_about);
        remove_if(&mut talked_about, |quest| {
            let is_enabled = self.get(quest).is_some_and(State::is_enabled);
            if with.world.is_talked_about(quest) {
                return is_enabled;
            }
            if !is_enabled {
                self.clear_aliases(quest, with);
            }
            true
        });
        self.running.talked_about = talked_about;

        let mut stopping = std::mem::take(&mut self.running.stopping);
        remove_if(&mut stopping, |quest| {
            let is_ready = !self.running.entries.contains_key(&quest);
            if is_ready {
                self.end(quest, with);
            }
            is_ready
        });
        // None was added in the meantime, as only quests that go on or begin can be stopped.
        self.running.stopping.splice(0..0, stopping);

        let mut starting = std::mem::take(&mut self.running.starting);
        remove_if(&mut starting, |quest| {
            let Some(state) = self.get(quest) else { return true };
            if !state.is_enabled() {
                self.begin_end(quest, with);
                return true;
            }
            if !state.is_loading && !state.waits_for_stage() {
                self.requests.push(Request::Initialized(quest));
                self.set_waiting(quest, true);
                self.enter_stages(quest, StageFlags::START, with);
            }
            let waits = self.get(quest).is_some_and(State::waits_for_stage);
            if !waits || self.running.entries.contains_key(&quest) {
                return false;
            }
            self.set_waiting(quest, false);
            self.running.going.push(quest);
            self.requests.push(Request::Started(quest));
            has_changed = true;
            true
        });
        // Quests can begin because of the first stage of another one.
        self.running.starting.splice(0..0, starting);

        if has_changed {
            sort(&mut self.running.going, with.forms);
        }
    }

    fn set_waiting(&mut self, quest: FormId, waits: bool) {
        if let Some(state) = self.states.get_mut(&quest) {
            state.flags.set(QuestFlags::WAITS_FOR_STAGE, waits);
        }
    }

    /// Brings a quest to its last stages.
    fn begin_end(&mut self, quest: FormId, with: &mut Surroundings<'_>) {
        self.set_waiting(quest, true);
        self.enter_stages(quest, StageFlags::END, with);
        self.running.stopping.push(quest);
    }

    /// Ends a quest whose last stages are done.
    fn end(&mut self, quest: FormId, with: &mut Surroundings<'_>) {
        self.set_waiting(quest, false);
        let Some(state) = self.states.get_mut(&quest) else { return };
        state.flags.remove(QuestFlags::ENABLED);
        self.requests.push(Request::Stopped(quest));
        if state.flags.contains(QuestFlags::KEEPS_TEXTS) {
            // The journal still shows them.
            state.flags.remove(QuestFlags::KEEPS_TEXTS);
        } else {
            state.texts.forget_current();
        }
        if with.world.is_talked_about(quest) {
            self.running.talked_about.push(quest);
        } else {
            self.clear_aliases(quest, with);
        }
    }
}

impl State {
    /// What [`Quests::start`] says about a quest that goes on already.
    fn start_if_enabled(&self) -> Option<Start> {
        let is_beginning = self.is_loading && !self.waits_for_stage();
        self.is_enabled().then_some(if is_beginning { Start::Begins } else { Start::GoesOn })
    }
}

/// Puts quests with a higher priority first, and of the same priority those with the higher number.
fn sort(quests: &mut [FormId], forms: &Forms) {
    let priority = |quest| forms.quests.get(quest).map_or(0, |quest| quest.data.priority);
    quests.sort_by_key(|&quest| std::cmp::Reverse((priority(quest), quest)));
}
