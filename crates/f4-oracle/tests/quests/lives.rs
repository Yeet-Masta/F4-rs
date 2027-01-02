//! Whole lives of quests: they begin with the game, or because of events, scripts and other quests, go through stages and
//! objectives, get other actors, and end.

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
};

use f4_core::random::Random;
use f4_forms::{FormId, Forms, alias::AliasKind, quest::Quest};
use f4_gameplay::quests::{AliasId, Quests, Request, Start, Surroundings, event::KINDS, flags::QuestFlags};

use crate::{
    aliases::{make_event, make_world, same_filling, shown},
    facts::{Ours, Thing, facts, once_in, pick},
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
    /// The number that the game gives the event that is the first here.
    first_event: u32,
    counts: BTreeMap<&'static str, u32>,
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
    fn same_requests(&mut self, what: &str) {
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
                request => ours.push(Log::Request(request)),
            }
        }
        let mut theirs = take_log();
        for log in &mut theirs {
            if let Log::Request(Request::EventDone { event, .. }) = log {
                *event -= self.first_event;
            }
        }
        // Quests that end let go of all at once, and what is loaded is kept by who loads it.
        let is_compared = |log: &Log| !matches!(log, Log::Request(Request::Keep { .. } | Request::LetGo { .. }));
        if what == "loaded" || what == "update" {
            ours.retain(is_compared);
            theirs.retain(is_compared);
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
            let leads_to = state.targets(record, objective.number)[place.target].clone();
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
        self.ours.loaded(quest, &mut with!(self));
        call!(self.originals.game, 0x1_405d_e950, fn(Object), object(quest));
        assert!(NEXT_CREATED.lock().unwrap().is_empty());
    }

    /// Most often one that goes on, and that has what this is about.
    fn choose_quest(&self, random: &mut Random, what: u32) -> FormId {
        let running = self.ours.running().to_vec();
        let all: Vec<_> = self.forms.quests.iter().map(|quest| quest.id).collect();
        // Most quests have neither stages nor objectives. Those that do have them get more to do.
        let has_more = |quest: &FormId| {
            let record = self.record(*quest);
            !record.stages.is_empty() && !record.objectives.is_empty()
        };
        let busy: Vec<_> = running.iter().copied().filter(has_more).collect();
        let can_be: Vec<_> = all.iter().copied().filter(has_more).collect();
        match what {
            7 if once_in(random, 2) => pick(random, &can_be),
            9..16 if !busy.is_empty() && !once_in(random, 4) => pick(random, &busy),
            _ if running.is_empty() || once_in(random, 6) => pick(random, &all),
            _ => pick(random, &running),
        }
    }

    /// One thing that may happen to quests. Gives its name, and the quest if it is about one.
    fn step(&mut self, random: &mut Random) -> (&'static str, Option<FormId>) {
        let game = &self.originals.game;
        let what = random.below(22);
        let quest = self.choose_quest(random, what);
        let theirs = object(quest);
        let record = self.forms.quests.get(quest).map(|quest| &quest.data).unwrap();
        match what {
            0..3 if !self.loading.is_empty() => {
                let quest = self.loading.swap_remove(random.below(self.loading.len() as u32) as usize);
                self.load(quest);
                ("loaded", Some(quest))
            }
            3..6 if !self.entries.is_empty() => {
                let entry = self.entries.swap_remove(random.below(self.entries.len() as u32) as usize);
                let (quest, stage, number) = entry;
                self.ours.entry_done(quest, stage, number);
                let teller = read(place::TELLER, 0);
                call!(game, 0x1_407f_afd0, fn(Object, u32, u32, u32), teller, quest.0, stage.into(), number.into());
                ("entry done", Some(quest))
            }
            6 => {
                let kind = pick(random, &KINDS);
                if let Some(event) = make_event(random, kind.letters).filter(|_| kind.letters != *b"QSTR") {
                    let number = self.ours.tell(event.clone());
                    assert_eq!(number, self.originals.tell(&event) - self.first_event);
                }
                ("event", None)
            }
            7 => {
                self.start(random, quest);
                ("start", Some(quest))
            }
            8 => {
                self.ours.stop(quest);
                original::write(theirs, 0xf4, self.originals.flags(theirs) & !1);
                ("stop", Some(quest))
            }
            9..12 if !record.stages.is_empty() => {
                self.enter_stage(random, quest);
                ("stage", Some(quest))
            }
            12..15 if !record.objectives.is_empty() => {
                let place = random.below(record.objectives.len() as u32) as usize;
                let state = pick(random, &[1, 1, 1, 0, 2, 3, 3, 4, 5]);
                let objective = record.objectives[place].number;
                self.ours.set_objective(quest, objective, original::objective_state(state), &with!(self));
                let theirs: Object = original::array(theirs, 0x118)[place];
                call!(game, 0x1_4057_7840, fn(Object, u32), theirs, state);
                ("objective", Some(quest))
            }
            15 => {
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
            16 if !record.aliases.is_empty() => {
                self.change_alias(random, quest);
                ("alias", Some(quest))
            }
            17 => {
                let is_active = once_in(random, 2);
                self.ours.set_active(quest, is_active);
                call!(game, 0x1_405d_6ac0, fn(Object, bool), theirs, is_active);
                self.ours.update_targets(quest, &with!(self));
                self.update_their_targets();
                ("targets", Some(quest))
            }
            18 => {
                let mut world = facts();
                world.days += random.between(0.0, 0.2);
                let quests = self.ours.running().to_vec();
                world.talked_about = quests.into_iter().filter(|_| once_in(random, 4)).collect();
                ("time", None)
            }
            19 => {
                self.change_variable(random, quest);
                ("variable", Some(quest))
            }
            20 => {
                self.complete_texts(random, quest);
                ("text", Some(quest))
            }
            _ => {
                self.ours.update(|| true, &mut with!(self));
                self.originals.update();
                ("update", None)
            }
        }
    }

    fn start(&mut self, random: &mut Random, quest: FormId) {
        let (game, theirs) = (&self.originals.game, object(quest));
        let is_now = once_in(random, 2);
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
        first_event: 0,
        counts: BTreeMap::new(),
    };
    for quest in forms.quests.iter() {
        both.same_quest(quest.id, "before");
    }

    both.ours.start_all(&mut with!(both));
    call!(originals.game, 0x1_407f_a780, fn(Object), read(place::TELLER, 0));
    both.same_requests("start");
    for step in 0..steps {
        let (what, quest) = both.step(&mut random);
        both.same_requests(what);
        both.same_everywhere(&format!("{step} {what}"));
        if let Some(quest) = quest {
            both.same_quest(quest, &format!("{step} {what}"));
        }
        if step % 500 == 499 {
            forms.quests.iter().for_each(|quest| both.same_quest(quest.id, &format!("{step} all")));
        }
    }
    println!("{:?}", both.counts);
}
