//! Whole lives of quests: they begin with the game, or because of events, scripts and other quests, go through stages and
//! objectives, get other actors, and end.

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
};

use f4_core::random::Random;
use f4_forms::{
    FormId, Forms,
    alias::{Alias, AliasKind, Fill},
    quest::{Objective, Quest, Target},
    story::StoryNode,
};
use f4_gameplay::quests::{
    AliasId, Quests, Request, Start, Surroundings,
    describe::{NodeOutcome, QuestOutcome, StoryNote},
    event::{Event, EventKind, KINDS},
    flags::{ObjectiveFlags, QuestFlags},
};

use crate::{
    aliases::{make_event, make_world, same_filling, shown},
    facts::{Ours, Thing, facts, once_in, pick},
    made_up::{self, is_made_up},
    original::{self, Log, NEXT_CREATED, Object, Originals, call, object, originals, place, read, take_log},
};

/// Both sides, and what the test has to remember.
struct Both<'a> {
    originals: &'a Originals,
    forms: &'a Forms,
    ours: Quests,
    world: Ours,
    dice: Random,
    /// Quests whose references are being loaded, and entries whose scripts run.
    loading: Vec<FormId>,
    entries: Vec<(FormId, u16, u8)>,
    counts: BTreeMap<&'static str, u32>,
    /// How often the story said something, by its kind.
    notes: BTreeMap<u32, u32>,
    groups: Groups,
    waiting: Waiting,
}

/// The events since the last update.
#[derive(Clone, Copy, PartialEq)]
enum Waiting {
    Nothing,
    /// Only those that begin no quest of [`Groups::share_what_is_made`].
    Any,
    /// The start of one of these. The update comes next.
    One,
}

/// Something that may happen to quests.
#[derive(Clone, Copy)]
enum Step {
    /// The references of a quest are loaded.
    Load,
    /// The script of an entry is done.
    EntryDone,
    Event,
    Start,
    Stop,
    Stage,
    Objective,
    AllObjectives,
    /// A script changes what an alias stands for.
    Alias,
    /// The player follows a quest or no longer does, and looks where its markers lead.
    Targets,
    Time,
    Variable,
    Text,
    Update,
}

/// Quests that the test needs more often than others, or has to treat with care.
struct Groups {
    /// Those with stages and objectives. Most have neither.
    rich: BTreeSet<FormId>,
    /// Those with what few have: objectives of which one is enough, markers that lead to several references, or
    /// variables in texts.
    rare: BTreeSet<FormId>,
    /// Those with something that is made for them and that aliases of other quests can stand for, and these others.
    ///
    /// The game loses it if the other one begins before the first is loaded, and when the other one does not begin after
    /// all: each quest destroys the stand-in for it, as it also does for somebody who is not loaded.
    share_what_is_made: BTreeSet<FormId>,
    /// The kinds of events that these can begin with.
    events_of_these: BTreeSet<[u8; 4]>,
}

impl Groups {
    fn new(forms: &Forms) -> Self {
        let all = |is_in: &dyn Fn(&Quest) -> bool| {
            forms.quests.iter().filter(|quest| is_in(&quest.data)).map(|quest| quest.id).collect()
        };
        let mut share_what_is_made = BTreeSet::new();
        for quest in forms.quests.iter() {
            for alias in &quest.data.aliases {
                if let Fill::External { quest: Some(lender), alias } = alias.fill
                    && let Some(record) = forms.quests.get(lender.id)
                    && record.data.aliases.iter().any(|lent| can_be_made(&record.data, lent, alias))
                {
                    share_what_is_made.extend([quest.id, lender.id]);
                }
            }
        }
        let events_of_these = forms
            .story_quests
            .iter()
            .filter(|list| {
                list.data
                    .quests
                    .iter()
                    .flat_map(|quest| quest.quest)
                    .any(|quest| share_what_is_made.contains(&quest.id))
            })
            .filter_map(|list| event_above(&list.data.node, forms))
            .collect();
        Self {
            events_of_these,
            rich: all(&|quest| !quest.stages.is_empty() && !quest.objectives.is_empty()),
            rare: forms
                .quests
                .iter()
                .filter(|quest| is_rare(&quest.data) || is_made_up(quest.id, forms))
                .map(|quest| quest.id)
                .collect(),
            share_what_is_made,
        }
    }
}

/// The kind of event at the top of the story above a node.
fn event_above(node: &StoryNode, forms: &Forms) -> Option<[u8; 4]> {
    let parent = node.parent?.id;
    match forms.story_events.get(parent) {
        Some(event) => Some(event.data.event),
        None => event_above(&forms.story_branches.get(parent)?.data.node, forms),
    }
}

/// Whether this alias has the number, and something can be made for it, or for another one that is added to it.
fn can_be_made(quest: &Quest, alias: &Alias, number: u32) -> bool {
    let is_made = |alias: &Alias| matches!(alias.fill, Fill::Created { .. });
    let is_added = |other: &Alias| other.added_to == Some(number) && is_made(other);
    alias.number == number && (is_made(alias) || quest.aliases.iter().any(is_added))
}

/// What the port asks.
macro_rules! with {
    ($both:expr) => {
        Surroundings { forms: $both.forms, world: &mut $both.world, random: &mut $both.dice }
    };
}

/// The name of a request, to count them.
fn kind_of(request: &Request) -> &'static str {
    match request {
        Request::Load(_) => "load",
        Request::ForgetLines(_) => "forget lines",
        Request::Initialized(_) => "initialized",
        Request::Started(_) => "started",
        Request::Stopped(_) => "stopped",
        Request::CouldNotStart(_) => "could not start",
        Request::EventDone { began: true, .. } => "event with quest",
        Request::EventDone { began: false, .. } => "event without quest",
        Request::Entry { .. } => "entry",
        Request::StageChanged(_) => "stage",
        Request::Completed(_) => "completed",
        Request::Announced(_) => "announced",
        Request::StatusChanged(_) => "status",
        Request::ActiveChanged(_) => "active",
        Request::ObjectiveChanged { .. } => "objective",
        Request::Show { .. } => "show",
        Request::Reward { .. } => "reward",
        Request::Keep { .. } => "keep",
        Request::LetGo { .. } => "let go",
        Request::Role { .. } => "role",
        Request::SceneActorChanged(_) => "scene",
        Request::NamesChanged(_) => "names",
    }
}

impl Both<'_> {
    fn record(&self, quest: FormId) -> &Quest {
        &self.forms.quests.get(quest).unwrap().data
    }

    /// Compares what both wanted to happen, and remembers what takes time.
    fn same_requests(&mut self, what: &str, about: Option<FormId>) {
        let requests = std::mem::take(&mut self.ours.requests);
        let mut ours = Vec::new();
        for request in requests {
            *self.counts.entry(kind_of(&request)).or_default() += 1;
            match request {
                Request::Load(quest) => self.loading.push(quest),
                Request::Entry { quest, stage, entry } => self.entries.push((quest, stage, entry)),
                _ => {}
            }
            match request {
                // The game has no function of its own for these that one could listen to.
                Request::ForgetLines(_) | Request::SceneActorChanged(_) | Request::NamesChanged(_) => {}
                Request::Role { change: original::NOT_SEEN, .. } => {}
                Request::Reward { experience, .. } => {
                    let value = experience.map_or(0.0, |variable| facts().variables[&variable]);
                    ours.push(Log::Reward(value.to_bits()));
                }
                // What is not made yet has no number in the game.
                Request::LetGo { quest, reference } if self.world.creation(reference).is_some() => {
                    ours.push(Log::Request(Request::LetGo { quest, reference: FormId::default() }));
                }
                request => ours.push(Log::Request(request)),
            }
        }
        let mut theirs = take_log();
        if what == "loaded" {
            // To keep what was just made is part of loading.
            let is_compared =
                |log: &Log| !matches!(log, Log::Request(Request::Keep { quest, .. }) if Some(*quest) == about);
            ours.retain(is_compared);
            theirs.retain(is_compared);
        } else if what == "update" {
            // Quests that end let go of all at once, in the order in which it was loaded.
            let take_out = |logs: &mut Vec<Log>| -> BTreeSet<(FormId, FormId)> {
                let gone = logs.extract_if(.., |log| matches!(log, Log::Request(Request::LetGo { .. })));
                let gone = gone.filter_map(|log| match log {
                    Log::Request(Request::LetGo { quest, reference }) => Some((quest, reference)),
                    _ => None,
                });
                gone.filter(|gone| gone.1 != FormId::default()).collect()
            };
            assert_eq!(take_out(&mut ours), take_out(&mut theirs), "{what}");
        }
        assert_eq!(ours, theirs, "{what}");
    }

    fn same_quest(&self, quest: FormId, what: &str) {
        let (record, theirs) = (self.record(quest), object(quest));
        let state = self.ours.get(quest).unwrap();
        let context = || format!("{what} {quest}:\n{}", shown(record, &self.ours, quest));
        // Only the cache of the original needs to know about repeated conditions.
        let flags = QuestFlags::from_bits_retain(self.originals.flags(theirs));
        let ignored = QuestFlags::REPEATS_CONDITIONS;
        assert_eq!(state.flags - ignored, flags - ignored, "{}", context());
        let done = record.stages.iter().map(|stage| state.is_stage_done(record, stage.number)).collect();
        assert_eq!((state.stage(), done), self.originals.stages(theirs), "{}", context());
        let objectives: Vec<_> =
            record.objectives.iter().map(|known| state.objective(record, known.number).unwrap()).collect();
        assert_eq!(objectives, self.originals.objectives(theirs), "{}", context());
        same_filling(&self.ours, &self.world, quest, self.originals);

        let targets = self.ours.journal.targets(quest).iter().map(|place| {
            let objective = &record.objectives[place.objective];
            let mut leads_to = state.targets(record, objective.number)[place.target].clone();
            // What is not made yet has no number in the game.
            for reference in leads_to.iter_mut().filter(|reference| self.world.creation(**reference).is_some()) {
                *reference = FormId::default();
            }
            (objective.targets[place.target].alias, leads_to)
        });
        assert_eq!(targets.collect::<Vec<_>>(), self.originals.targets(theirs), "{}", context());

        let (instance, text) = self.originals.texts(theirs);
        assert_eq!(state.texts().instance(), instance, "{}", context());
        let data = state.texts().get(instance);
        assert_eq!(data.is_some(), text.is_some(), "{}", context());
        if let Some((data, text)) = data.zip(text) {
            let names = text.names.iter().map(|name| (name.0, FormId(name.1)));
            assert!(names.eq(data.names().iter().copied()), "{:?} {:?} {}", data.names(), text.names, context());
            let values = data.values().iter().map(|value| (value.0, value.1.to_bits()));
            assert!(values.eq(text.values), "{}", context());
            assert_eq!(data.entry(), text.entry, "{}", context());
        }
    }

    fn same_everywhere(&mut self, what: &str) {
        let journal = self.ours.journal.objectives().iter();
        let journal: Vec<_> =
            journal.map(|shown| (shown.quest, shown.objective, shown.instance, shown.state)).collect();
        assert_eq!(journal, self.originals.journal(), "{what}");
        let entries: Vec<_> =
            self.ours.journal.entries().map(|entry| (entry.quest, entry.stage, entry.number)).collect();
        assert_eq!(entries, self.originals.entries(), "{what}");
        assert_eq!(self.ours.running(), self.originals.lists()[1], "{what}");
        let next = call!(self.originals.game, 0x1_41b1_2cf0, fn() -> u32);
        assert_eq!(self.dice.number(), next, "{what}: dice");
    }

    /// Goes on with a quest whose references are loaded.
    fn load(&mut self, quest: FormId) {
        let record = self.record(quest);
        let state = self.ours.get(quest).unwrap();
        // What was made for it is real now, in both with the same number.
        let mut created = Vec::new();
        for alias in &record.aliases {
            let is_for_others = record.aliases.iter().any(|other| other.added_to == Some(alias.number));
            if !is_for_others {
                let made = state.references(record, alias.number).iter().copied();
                created.extend(made.filter(|&reference| self.world.creation(reference).is_some()));
            }
        }
        for &reference in &created {
            let base = self.world.creation(reference).unwrap().object;
            facts().references.insert(reference, Thing { base, ..Thing::default() });
            original::make_reference(&self.originals.game, reference, false);
            original::write(object(reference), 0xe0, object(base));
        }
        NEXT_CREATED.lock().unwrap().extend(created);
        let before = shown(record, &self.ours, quest);
        self.ours.loaded(quest, &mut with!(self));
        call!(self.originals.game, 0x1_405d_e950, fn(Object), object(quest));
        assert!(NEXT_CREATED.lock().unwrap().is_empty(), "{quest}: {before}");
    }

    /// Most often one that goes on, and that has what this is about.
    fn choose_quest(&self, random: &mut Random, what: Step) -> FormId {
        let running = self.ours.running().to_vec();
        let all: Vec<_> = self.forms.quests.iter().map(|quest| quest.id).collect();
        let among = |group: &BTreeSet<FormId>| running.iter().copied().filter(|quest| group.contains(quest)).collect();
        let (busy, rare): (Vec<_>, Vec<_>) = (among(&self.groups.rich), among(&self.groups.rare));
        let pick_from = |random: &mut Random, group: &BTreeSet<FormId>| {
            *group.iter().nth(random.below(group.len() as u32) as usize).unwrap()
        };
        let from_events: Vec<_> = running.iter().copied().filter(|&quest| self.record(quest).event.is_some()).collect();
        match what {
            // What an alias stands for can change while the references of the quest are loaded.
            Step::Alias if !self.loading.is_empty() && once_in(random, 3) => pick(random, &self.loading),
            Step::Stop if !from_events.is_empty() && once_in(random, 2) => pick(random, &from_events),
            Step::Start if once_in(random, 3) => pick_from(random, &self.groups.rare),
            Step::Start if once_in(random, 2) => pick_from(random, &self.groups.rich),
            Step::Objective | Step::AllObjectives | Step::Alias | Step::Targets | Step::Variable | Step::Text
                if !rare.is_empty() && once_in(random, 2) =>
            {
                pick(random, &rare)
            }
            Step::Stage | Step::Objective | Step::AllObjectives if !busy.is_empty() && !once_in(random, 4) => {
                pick(random, &busy)
            }
            _ if running.is_empty() || once_in(random, 6) => pick(random, &all),
            _ => pick(random, &running),
        }
    }

    /// Chooses what happens next. At times it is mostly events, and quests from them that end and may begin again.
    fn next_step(&mut self, random: &mut Random, is_about_story: bool) -> (&'static str, Option<FormId>) {
        /// Each as often as it is here.
        const ANY: [Step; 22] = [
            Step::Load,
            Step::Load,
            Step::Load,
            Step::EntryDone,
            Step::EntryDone,
            Step::EntryDone,
            Step::Event,
            Step::Start,
            Step::Stop,
            Step::Stage,
            Step::Stage,
            Step::Stage,
            Step::Objective,
            Step::Objective,
            Step::Objective,
            Step::AllObjectives,
            Step::Alias,
            Step::Targets,
            Step::Time,
            Step::Variable,
            Step::Text,
            Step::Update,
        ];
        const ABOUT_STORY: [Step; 12] = [
            Step::Load,
            Step::Load,
            Step::EntryDone,
            Step::EntryDone,
            Step::Event,
            Step::Event,
            Step::Event,
            Step::Stop,
            Step::Stop,
            Step::Time,
            Step::Update,
            Step::Update,
        ];

        if let Some(place) = self.loading.iter().position(|quest| self.groups.share_what_is_made.contains(quest)) {
            let quest = self.loading.swap_remove(place);
            self.load(quest);
            return ("loaded", Some(quest));
        }
        if self.waiting == Waiting::One {
            return self.step(random, Step::Update);
        }
        let what = pick(random, if is_about_story { &ABOUT_STORY[..] } else { &ANY });
        self.step(random, what)
    }

    /// One thing that may happen to quests. Gives its name, and the quest if it is about one.
    fn step(&mut self, random: &mut Random, what: Step) -> (&'static str, Option<FormId>) {
        let game = &self.originals.game;
        let quest = self.choose_quest(random, what);
        let theirs = object(quest);
        let record = self.forms.quests.get(quest).map(|quest| &quest.data).unwrap();
        match what {
            Step::Load if !self.loading.is_empty() => {
                let quest = self.loading.swap_remove(random.below(self.loading.len() as u32) as usize);
                self.load(quest);
                ("loaded", Some(quest))
            }
            Step::EntryDone if !self.entries.is_empty() => {
                let entry = self.entries.swap_remove(random.below(self.entries.len() as u32) as usize);
                let (quest, stage, number) = entry;
                self.ours.entry_done(quest, stage, number);
                let teller = read(place::TELLER, 0);
                call!(game, 0x1_407f_afd0, fn(Object, u32, u32, u32), teller, quest.0, stage.into(), number.into());
                ("entry done", Some(quest))
            }
            Step::Event => {
                let kind = self.choose_event(random);
                (self.tell(make_event(random, kind.letters)), None)
            }
            Step::Start => {
                self.start(random, quest);
                ("start", Some(quest))
            }
            Step::Stop => {
                self.ours.stop(quest);
                original::write(theirs, 0xf4, self.originals.flags(theirs) & !1);
                ("stop", Some(quest))
            }
            Step::Stage if !record.stages.is_empty() => {
                self.enter_stage(random, quest);
                ("stage", Some(quest))
            }
            Step::Objective if !record.objectives.is_empty() => {
                let choices: Vec<_> =
                    (1..record.objectives.len()).filter(|&place| is_or(&record.objectives[place])).collect();
                let place = match choices.is_empty() || once_in(random, 4) {
                    true => random.below(record.objectives.len() as u32) as usize,
                    false => pick(random, &choices) - random.below(2) as usize,
                };
                let state = pick(random, &[1, 1, 1, 0, 2, 3, 3, 4, 5]);
                let objective = record.objectives[place].number;
                self.ours.set_objective(quest, objective, original::objective_state(state), &with!(self));
                let theirs: Object = original::array(theirs, 0x118)[place];
                call!(game, 0x1_4057_7840, fn(Object, u32), theirs, state);
                ("objective", Some(quest))
            }
            Step::AllObjectives => {
                let is_done = once_in(random, 2);
                if is_done {
                    self.ours.complete_objectives(quest, &with!(self));
                    call!(game, 0x1_405d_6110, fn(Object), theirs);
                } else {
                    self.ours.fail_objectives(quest, &with!(self));
                    call!(game, 0x1_405d_61a0, fn(Object), theirs);
                }
                ("all objectives", Some(quest))
            }
            Step::Alias if !record.aliases.is_empty() => {
                self.change_alias(random, quest);
                ("alias", Some(quest))
            }
            Step::Targets => {
                let is_active = once_in(random, 2);
                self.ours.set_active(quest, is_active);
                call!(game, 0x1_405d_6ac0, fn(Object, bool), theirs, is_active);
                self.ours.update_targets(quest, &with!(self));
                self.update_their_targets();
                ("targets", Some(quest))
            }
            Step::Time => {
                let mut world = facts();
                world.days += random.between(0.0, 0.2);
                world.one_fails_of = pick(random, &[3, 10, 1000]);
                let quests = self.ours.running().to_vec();
                world.talked_about = quests.into_iter().filter(|_| once_in(random, 4)).collect();
                ("time", None)
            }
            Step::Variable => {
                self.change_variable(random, quest);
                ("variable", Some(quest))
            }
            Step::Text => {
                self.complete_texts(random, quest);
                ("text", Some(quest))
            }
            // Where there is nothing to do, the next frame comes.
            Step::Update | Step::Load | Step::EntryDone | Step::Stage | Step::Objective | Step::Alias => {
                self.update();
                ("update", None)
            }
        }
    }

    fn update(&mut self) {
        self.ours.update(|| true, &mut with!(self));
        self.originals.update();
        self.same_story();
        self.waiting = Waiting::Nothing;
    }

    /// Compares what the story says about why quests begin and others do not.
    fn same_story(&mut self) {
        /// The node above all others. In the running game it has the first of these numbers, and in the tests the other.
        const TOP: [FormId; 2] = [FormId(0x5b), FormId(0x0f00_3000)];
        let above = |id| {
            let forms = self.forms;
            let branch = forms.story_branches.get(id).map(|form| &form.data.node);
            let node = branch.or_else(|| forms.story_quests.get(id).map(|form| &form.data.node));
            node.and_then(|node| node.parent).map_or(TOP[0], |link| link.id)
        };
        let node = |kind, node| (kind, node, above(node), false, [0; 2]);
        let notes = std::mem::take(&mut self.ours.story_log.notes).into_iter().filter_map(|note| {
            Some(match note {
                // The game writes these in another function, where nobody can listen.
                StoryNote::Begins { .. } | StoryNote::Ends => return None,
                StoryNote::Node { node: id, outcome, .. } => match outcome {
                    NodeOutcome::Passed => node(3, id),
                    NodeOutcome::Failed => node(4, id),
                    NodeOutcome::Full => node(5, id),
                    NodeOutcome::Reset => node(10, id),
                },
                StoryNote::Quest { quest, list, outcome, .. } => {
                    let (kind, ends_event, days) = match outcome {
                        QuestOutcome::Runs => (6, false, [0.0; 2]),
                        QuestOutcome::Waits { passed, needed } => (7, false, [passed, needed]),
                        QuestOutcome::RanOnce => (8, false, [0.0; 2]),
                        QuestOutcome::HadItsTurn => (9, false, [0.0; 2]),
                        QuestOutcome::Passed { ends_event } => (11, ends_event, [0.0; 2]),
                        QuestOutcome::Failed => (12, false, [0.0; 2]),
                        QuestOutcome::EmptyAlias => (13, false, [0.0; 2]),
                    };
                    (kind, quest, list, ends_event, days.map(f32::to_bits))
                }
            })
        });
        let ours: Vec<original::Note> = notes.collect();
        for note in &ours {
            *self.notes.entry(note.0).or_default() += 1;
        }
        let mut theirs = original::take_story();
        theirs.iter_mut().filter(|note| note.2 == TOP[1]).for_each(|note| note.2 = TOP[0]);
        assert_eq!(ours, theirs, "what the story says");
    }

    /// Lets something happen, and gives a name to what was done.
    fn tell(&mut self, event: Option<Event>) -> &'static str {
        let Some(event) = event.filter(|event| event.kind.letters != EventKind::QUEST_START) else { return "nothing" };
        let has_care = self.groups.events_of_these.contains(&event.kind.letters);
        if has_care && (self.waiting != Waiting::Nothing || self.begins_to_share(&event)) {
            return "nothing";
        }
        let number = self.ours.tell(event.clone());
        assert_eq!(number, self.originals.tell(&event));
        if has_care {
            self.update();
            return "update";
        }
        self.waiting = Waiting::Any;
        "event"
    }

    /// Whether a quest of [`Groups::share_what_is_made`] begins if this happens now. A copy of all quests tries it.
    fn begins_to_share(&self, event: &Event) -> bool {
        let (mut ours, mut world, mut dice) = (self.ours.clone(), self.world.clone(), self.dice.clone());
        ours.tell(event.clone());
        ours.update(|| true, &mut Surroundings { forms: self.forms, world: &mut world, random: &mut dice });
        let begins = |quest| ours.requests.contains(&Request::Load(quest));
        self.groups.share_what_is_made.iter().copied().any(begins)
    }

    /// Most often one that quests begin with, and above all made-up ones.
    fn choose_event(&self, random: &mut Random) -> EventKind {
        let known: Vec<_> = self.forms.quests.iter().filter_map(|quest| EventKind::named(quest.data.event?)).collect();
        match random.below(4) {
            0 => pick(random, &KINDS),
            1 | 2 => *EventKind::named(pick(random, &made_up::EVENTS)).unwrap(),
            _ => *pick(random, &known),
        }
    }

    fn start(&mut self, random: &mut Random, quest: FormId) {
        let (game, theirs) = (&self.originals.game, object(quest));
        let is_now = once_in(random, 2);
        let has_care = self.groups.share_what_is_made.contains(&quest);
        if has_care && self.waiting != Waiting::Nothing {
            return;
        }
        if !is_now {
            self.waiting = if has_care { Waiting::One } else { Waiting::Any };
        }
        let started = if is_now { self.ours.start_now(quest, &mut with!(self)) } else { self.ours.start(quest) };
        let mut is_delayed = false;
        let can = call!(game, 0x1_405d_70c0, fn(Object, &mut bool, bool) -> bool, theirs, &mut is_delayed, is_now);
        let expected = match started {
            Start::Refused => (false, false),
            Start::Tried | Start::Begins => (true, true),
            Start::GoesOn => (true, false),
        };
        assert_eq!(expected, (can, is_delayed), "{quest}");
    }

    fn enter_stage(&mut self, random: &mut Random, quest: FormId) {
        let record = &self.forms.quests.get(quest).unwrap().data;
        let stage = pick(random, &record.stages.iter().map(|stage| stage.number).collect::<Vec<_>>());
        let stage = if once_in(random, 20) { stage ^ 1 } else { stage };
        let happens = self.ours.set_stage(quest, stage, &mut with!(self));
        assert_eq!(
            happens,
            call!(self.originals.game, 0x1_405d_71e0, fn(Object, u16) -> bool, object(quest), stage),
            "{quest} {stage}"
        );
    }

    fn change_variable(&mut self, random: &mut Random, quest: FormId) {
        let (game, theirs) = (&self.originals.game, object(quest));
        let record = &self.forms.quests.get(quest).unwrap().data;
        let variables: Vec<_> = self.forms.globals.iter().map(|global| global.id).collect();
        let used: Vec<_> = record.text_globals.iter().map(|variable| variable.id).collect();
        let variable = pick(random, if used.is_empty() { &variables } else { &used });
        let value = pick(random, &[0.0, 1.0, 2.5, -3.0, 2.9995, 3.0005, 3.002, 1e10]);
        facts().variables.insert(variable, value);
        original::write(object(variable), 0x30, value);
        let is_known = self.ours.update_value(quest, variable, &with!(self));
        let they_know = call!(game, 0x1_405d_96c0, fn(Object, Object) -> bool, theirs, object(variable));
        assert_eq!(is_known, they_know, "{quest}");
    }

    fn complete_texts(&mut self, random: &mut Random, quest: FormId) {
        let record = &self.forms.quests.get(quest).unwrap().data;
        let instance = self.ours.get(quest).unwrap().texts().instance();
        for _ in 0..10 {
            let instance = if once_in(random, 10) { instance ^ 1 } else { instance };
            let text = self.make_text(random, record);
            let ours = self.ours.complete_text(&text, quest, instance, &with!(self));
            *self.counts.entry(if ours == text { "same text" } else { "text with words" }).or_default() += 1;
            let theirs = original::complete_text(self.originals, &text, object(quest), instance);
            if ours != theirs {
                // The game loses all from the `Cap` of a tag on that it does not know.
                let mut rests = text.match_indices("Cap").map(|(place, _)| &text[..place]);
                let is_cut = rests.any(|rest| self.ours.complete_text(rest, quest, instance, &with!(self)) == theirs);
                assert!(is_cut, "{text}:\n{ours}\n{theirs}");
                *self.counts.entry("cut text").or_default() += 1;
            }
        }
    }

    /// A text with tags, of which some are broken.
    fn make_text(&self, random: &mut Random, record: &Quest) -> String {
        const SIGNS: [&str; 12] = ["<", ">", "=", ".", "Alias", "global", "Cap", "x", " ", "<<", ">>", "<Alias="];
        let aliases: Vec<_> =
            record.aliases.iter().filter_map(|alias| alias.name.as_deref()).chain(["player"]).collect();
        let used = record.text_globals.iter().filter_map(|variable| self.forms.get(*variable)?.name);
        let used: Vec<String> = used.map(|name| name.to_string()).chain(["GameHour".to_owned()]).collect();
        let mut text = String::new();
        for _ in 0..random.below(8) {
            let alias = pick(random, &aliases);
            let other = pick(random, &aliases);
            let variable = &used[random.below(used.len() as u32) as usize];
            let member = pick(random, &["", "", "", ".Name", ".NameCap", ".Cap", ".currentname", ".Month", ".CapCap"]);
            match random.below(6) {
                0 | 1 => text.push_str(&format!("a <Alias{member}={alias}> b")),
                2 | 3 => text.push_str(&format!("<Global{member}={variable}>")),
                4 => text.push_str(&format!("<Relationship.{other}={alias}>")),
                _ => (0..random.below(8)).for_each(|_| text.push_str(pick(random, &SIGNS))),
            }
        }
        text
    }

    /// Lets the game look at all markers again. Here one quest after the other does.
    fn update_their_targets(&mut self) {
        let shown: BTreeSet<_> = self.ours.journal.objectives().iter().map(|shown| shown.quest).collect();
        for quest in shown {
            self.ours.update_targets(quest, &with!(self));
        }
        call!(self.originals.game, 0x1_40ea_4e80, fn(Object), read(place::PLAYER, 0));
    }

    fn change_alias(&mut self, random: &mut Random, quest: FormId) {
        let game = &self.originals.game;
        let record = self.forms.quests.get(quest).map(|quest| &quest.data).unwrap();
        let place = random.below(record.aliases.len() as u32) as usize;
        let alias = &record.aliases[place];
        // The game makes things only once the quest is loaded, and nothing where nobody is any more, or that the alias has
        // lost. The port does so when the aliases are filled.
        let is_made_there = |other: &Alias| {
            const NUMBER: u32 = u32::MAX >> 1;
            matches!(other.fill, Fill::Created { at, .. } if at & NUMBER == alias.number)
        };
        let is_not_made = can_be_made(record, alias, alias.number) || record.aliases.iter().any(is_made_there);
        if is_not_made && self.loading.contains(&quest) {
            return;
        }
        let id = AliasId { quest, number: alias.number };
        let references: Vec<_> = facts().references.keys().copied().collect();
        let reference = pick(random, &references);
        let places: Vec<_> = facts().places.keys().copied().collect();
        let new_place = pick(random, &places);
        let (their_quest, their_alias) = (object(quest), original::array::<Object>(object(quest), 0x70)[place]);
        match (alias.kind, random.below(4)) {
            (AliasKind::Reference, 0) => {
                self.ours.clear_reference(id, &mut with!(self));
                call!(game, 0x1_405d_af40, fn(Object, Object), their_quest, their_alias);
            }
            (AliasKind::Reference, _) => {
                self.ours.force_reference(id, reference, &mut with!(self));
                call!(game, 0x1_405d_b0b0, fn(Object, u32, Object), their_quest, id.number, object(reference));
            }
            (AliasKind::References(_), 0) => {
                self.ours.clear_references(id, &mut with!(self));
                call!(game, 0x1_405d_b200, fn(Object, Object), their_quest, their_alias);
            }
            (AliasKind::References(_), 1) => {
                self.ours.remove_reference(id, reference, &mut with!(self));
                call!(game, 0x1_405d_b480, fn(Object, Object, Object), their_quest, their_alias, object(reference));
            }
            (AliasKind::References(_), _) => {
                self.ours.add_reference(id, reference, &mut with!(self));
                call!(game, 0x1_405d_b3c0, fn(Object, Object, Object), their_quest, their_alias, object(reference));
            }
            (AliasKind::Location, 0) => {
                self.ours.clear_place(id, &mut with!(self));
                call!(game, 0x1_405d_b770, fn(Object, Object), their_quest, their_alias);
            }
            (AliasKind::Location, _) => {
                self.ours.force_place(id, new_place, &mut with!(self));
                call!(game, 0x1_405d_b890, fn(Object, u32, Object), their_quest, id.number, object(new_place));
            }
        }
    }
}

/// Whether it is enough to do this objective or the one before it.
fn is_or(objective: &Objective) -> bool {
    ObjectiveFlags::from_bits_retain(objective.flags).contains(ObjectiveFlags::OR_PREVIOUS)
}

/// Whether a quest belongs to [`Groups::rare`].
fn is_rare(quest: &Quest) -> bool {
    let is_for_several = |target: &Target| {
        let mut aliases = quest.aliases.iter();
        aliases.any(|alias| alias.number == target.alias && matches!(alias.kind, AliasKind::References(_)))
    };
    !quest.text_globals.is_empty()
        || quest.objectives.iter().any(|objective| is_or(objective) || objective.targets.iter().any(is_for_several))
}

/// One quest with all that quests of the owner name, for a world that has all of it.
fn everything(forms: &Forms) -> Quest {
    let mut all = Quest::default();
    for quest in forms.quests.iter() {
        all.aliases.extend(quest.data.aliases.iter().cloned());
    }
    all
}

#[test]
#[ignore = "needs the game's executable and files"]
fn quests_live_the_same_lives() {
    let steps = env::var("F4_QUEST_STEPS").map_or(4000, |steps| steps.parse().unwrap());
    let originals = originals();
    let forms = originals.forms;
    let mut random = Random::new(env::var("F4_QUEST_SEED").map_or(1, |seed| seed.parse().unwrap()));
    // Nobody is missing. In the game, quests lose somebody who is not loaded if another quest stands for them too, and
    // ends or is loaded first: each quest destroys the stand-in for them, which is the same one.
    let mut world = make_world(&mut random, &everything(forms), forms, false);
    world.variables = forms.globals.iter().map(|global| (global.id, global.data.value)).collect();
    original::enter(&world);
    *facts() = world;
    let mut both = Both {
        originals: &originals,
        forms,
        ours: Quests::new(forms),
        world: Ours::default(),
        dice: originals.game.random(1),
        loading: Vec::new(),
        entries: Vec::new(),
        counts: BTreeMap::new(),
        notes: BTreeMap::new(),
        groups: Groups::new(forms),
        waiting: Waiting::Nothing,
    };
    for quest in forms.quests.iter() {
        both.same_quest(quest.id, "before");
    }

    both.ours.story_log.settings.is_on = true;
    both.ours.start_all(&mut with!(both));
    call!(originals.game, 0x1_407f_a780, fn(Object), read(place::TELLER, 0));
    both.same_requests("start", None);
    for step in 0..steps {
        let (what, quest) = both.next_step(&mut random, step / 500 % 2 == 1);
        let loading = both.loading.len();
        both.same_requests(what, quest);
        both.same_everywhere(&format!("{step} {what}"));
        for quest in both.loading.get(loading..).unwrap_or_default() {
            both.same_quest(*quest, &format!("{step} {what}"));
        }
        if let Some(quest) = quest {
            both.same_quest(quest, &format!("{step} {what}"));
        }
        if step % 500 == 499 {
            forms.quests.iter().for_each(|quest| both.same_quest(quest.id, &format!("{step} all")));
        }
    }
    println!("{:?}, notes of the story by their kind: {:?}", both.counts, both.notes);
}
