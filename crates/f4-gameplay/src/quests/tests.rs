//! Quests in a small made-up plugin, without the game.

use std::collections::{BTreeMap, BTreeSet};

use f4_core::random::Random;
use f4_formats::plugin::{Header, Tag};
use f4_forms::{
    FormId, Forms,
    condition::Conditions,
    load_order::{Plugin, Slot},
    message::Message,
};

use super::{
    AliasId, ObjectiveState, Quests, Request, Start, Surroundings, World,
    event::{Event, EventKind, Told},
    request::{Notice, RoleChange},
    truncated,
    world::{Asked, Creation, Search, Status},
};

const QUEST: FormId = FormId(0x800);
const OTHER: FormId = FormId(0x801);
const PLACE: FormId = FormId(0x900);
const FRIEND: FormId = FormId(0xa00);
const ENEMY: FormId = FormId(0xa01);

type Field = (&'static [u8; 4], Vec<u8>);

fn field(tag: &'static [u8; 4], data: impl AsRef<[u8]>) -> Field {
    (tag, data.as_ref().to_vec())
}

fn number(tag: &'static [u8; 4], number: u32) -> Field {
    field(tag, number.to_le_bytes())
}

/// A condition that only holds for those whom [`Facts::good`] names.
fn is_good() -> Field {
    field(b"CTDA", [0; 32])
}

fn record(tag: &[u8; 4], id: FormId, fields: &[Field]) -> Vec<u8> {
    let mut data = Vec::new();
    for (tag, contents) in fields {
        data.extend(*tag);
        data.extend(u16::try_from(contents.len()).unwrap().to_le_bytes());
        data.extend(contents);
    }
    let numbers = [data.len() as u32, 0, id.0, 0, 131].map(u32::to_le_bytes);
    [&tag[..], numbers.as_flattened(), &data].concat()
}

/// A quest with these [flags](super::flags::QuestFlags) and this priority.
fn quest(id: FormId, flags: u16, priority: u8, fields: &[Field]) -> Vec<u8> {
    let start = [&flags.to_le_bytes()[..], &[priority], &[0; 9]].concat();
    record(b"QUST", id, &[&[field(b"DNAM", start)], fields].concat())
}

/// A stage with a single entry.
fn stage(number: u16, flags: u8, entry_flags: u8) -> [Field; 3] {
    let [low, high] = number.to_le_bytes();
    [field(b"INDX", [low, high, flags, 0]), field(b"QSDT", [entry_flags]), field(b"CNAM", b"Here we are\0")]
}

fn objective(number: u16, flags: u32) -> [Field; 3] {
    [field(b"QOBJ", number.to_le_bytes()), field(b"FNAM", flags.to_le_bytes()), field(b"NNAM", b"Do it\0")]
}

fn forms(records: &[Vec<u8>]) -> Forms {
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    let start = record(b"TES4", FormId::default(), &[]);
    forms.load(&plugin, &[start, records.concat()].concat(), None).unwrap();
    assert!(forms.type_of(QUEST).is_none_or(|tag| tag == Tag(*b"QUST")));
    forms
}

/// A world with little in it.
#[derive(Default)]
struct Facts {
    references: BTreeMap<FormId, Status>,
    /// Those for whom conditions hold.
    good: BTreeSet<FormId>,
    days: f32,
    /// The value of all global variables.
    value: f32,
    is_talked_about: bool,
    made: u32,
    discarded: Vec<FormId>,
}

impl World for Facts {
    fn holds(&self, conditions: &Conditions, asked: &Asked<'_>) -> bool {
        conditions.0.is_empty() || asked.subject.is_some_and(|subject| self.good.contains(&subject))
    }

    fn days_passed(&self) -> f32 {
        self.days
    }

    fn global(&self, _: FormId) -> f32 {
        self.value
    }

    fn status(&self, reference: FormId) -> Option<Status> {
        self.references.get(&reference).copied()
    }

    fn search(&self, _: Search) -> Vec<FormId> {
        self.references.keys().copied().collect()
    }

    fn loaded_person(&self, _: FormId) -> Option<FormId> {
        None
    }

    fn unloaded_people(&self) -> Vec<(FormId, FormId)> {
        Vec::new()
    }

    fn special_references(&self, _: FormId, _: FormId) -> Vec<FormId> {
        Vec::new()
    }

    fn links(&self, _: FormId) -> Vec<FormId> {
        Vec::new()
    }

    fn linked_to(&self, _: FormId) -> Vec<FormId> {
        Vec::new()
    }

    fn distance_squared(&self, _: FormId, _: FormId) -> f32 {
        1.0
    }

    fn place_of(&self, _: FormId) -> Option<FormId> {
        Some(PLACE)
    }

    fn places(&self) -> Vec<FormId> {
        vec![PLACE]
    }

    fn has_keyword(&self, _: FormId, _: FormId) -> bool {
        false
    }

    fn place_around(&self, _: FormId) -> Option<FormId> {
        None
    }

    fn is_cleared(&self, _: FormId) -> bool {
        false
    }

    fn marker(&self, _: FormId) -> Option<FormId> {
        None
    }

    fn create(&mut self, _: &Creation) -> Option<FormId> {
        self.made += 1;
        let new = FormId(0xff00_0000 + self.made);
        self.references.insert(new, Status::empty());
        Some(new)
    }

    fn discard(&mut self, reference: FormId) {
        self.discarded.push(reference);
    }

    fn is_talked_about(&self, _: FormId) -> bool {
        self.is_talked_about
    }

    fn named_form(&self, reference: FormId) -> Option<FormId> {
        Some(reference)
    }

    fn text_of(&self, form: FormId, _: &str) -> Option<String> {
        Some(if form == FRIEND { "friend" } else { "enemy" }.to_owned())
    }

    fn name_now(&self, _: FormId) -> Option<String> {
        None
    }

    fn name_from(&self, _: &Message, _: Option<FormId>) -> String {
        String::new()
    }

    fn date(&self, _: &str, _: f32) -> Option<String> {
        None
    }

    fn relationship(&self, _: FormId, _: FormId) -> Option<String> {
        None
    }
}

/// All that a test works with.
struct Game {
    forms: Forms,
    quests: Quests,
    facts: Facts,
    random: Random,
}

impl Game {
    /// A game with these records, and with a friend and an enemy.
    fn new(records: &[Vec<u8>]) -> Self {
        let forms = forms(records);
        let references = [FRIEND, ENEMY].map(|id| (id, Status::ACTOR));
        let facts = Facts { references: references.into(), ..Facts::default() };
        Self { quests: Quests::new(&forms), forms, facts, random: Random::new(1) }
    }

    /// Lets the quests do something.
    fn with<T>(&mut self, act: impl FnOnce(&mut Quests, &mut Surroundings<'_>) -> T) -> T {
        let with = &mut Surroundings { forms: &self.forms, world: &mut self.facts, random: &mut self.random };
        act(&mut self.quests, with)
    }

    /// Lets frames go by in which all is loaded at once, and all scripts end at once. Gives what was wanted.
    fn go_on(&mut self) -> Vec<Request> {
        let mut all = Vec::new();
        for _ in 0..4 {
            self.with(|quests, with| quests.update(|| true, with));
            for request in std::mem::take(&mut self.quests.requests) {
                match request {
                    Request::Load(quest) => self.with(|quests, with| quests.loaded(quest, with)),
                    Request::Entry { quest, stage, entry } => self.quests.entry_done(quest, stage, entry),
                    _ => {}
                }
                all.push(request);
            }
        }
        all
    }

    fn begin(&mut self, quest: FormId) -> Vec<Request> {
        assert_eq!(self.quests.start(quest), Start::Tried);
        let requests = self.go_on();
        assert!(requests.contains(&Request::Started(quest)), "{requests:?}");
        requests
    }

    fn references(&self, alias: u32) -> &[FormId] {
        self.quests.get(QUEST).unwrap().references(&self.forms.quests.get(QUEST).unwrap().data, alias)
    }

    fn objectives(&self) -> Vec<(u16, ObjectiveState)> {
        self.quests.journal.objectives().iter().map(|shown| (shown.objective, shown.state)).collect()
    }
}

#[test]
fn quests_come_to_their_first_and_last_stages() {
    let stages = [stage(5, 1 << 1, 0), stage(20, 0, 0), stage(100, 1 << 2, 0)].concat();
    let mut game = Game::new(&[quest(QUEST, 0, 0, &stages)]);
    game.quests.start(QUEST);
    game.with(|quests, with| quests.update(|| true, with));
    assert!(game.quests.requests.contains(&Request::Load(QUEST)));
    game.with(|quests, with| quests.loaded(QUEST, with));
    game.with(|quests, with| quests.update(|| true, with));
    assert_eq!(game.quests.get(QUEST).unwrap().stage(), 5);
    assert!(game.quests.running().is_empty(), "it waits for the script of its first stage");
    game.quests.entry_done(QUEST, 5, 0);
    game.with(|quests, with| quests.update(|| true, with));
    assert_eq!(game.quests.running(), [QUEST]);

    assert!(game.with(|quests, with| quests.set_stage(QUEST, 20, with)));
    assert!(!game.with(|quests, with| quests.set_stage(QUEST, 20, with)), "it was there already");
    assert!(!game.with(|quests, with| quests.set_stage(QUEST, 21, with)), "there is no such stage");
    game.quests.stop(QUEST);
    let requests = game.go_on();
    assert!(requests.contains(&Request::Entry { quest: QUEST, stage: 100, entry: 0 }));
    assert!(requests.contains(&Request::Stopped(QUEST)));
    assert!(game.quests.running().is_empty());
    assert!(!game.with(|quests, with| quests.set_stage(QUEST, 20, with)), "it does not go on");
}

#[test]
fn stages_finish_quests_once() {
    let mut game = Game::new(&[quest(QUEST, 0, 0, &[stage(1, 0, 0), stage(2, 0, 1), stage(3, 0, 2)].concat())]);
    game.begin(QUEST);
    game.with(|quests, with| quests.set_stage(QUEST, 1, with));
    game.with(|quests, with| quests.set_stage(QUEST, 2, with));
    assert!(game.quests.requests.contains(&Request::Completed(QUEST)));
    game.quests.requests.clear();
    game.with(|quests, with| quests.set_stage(QUEST, 3, with));
    assert!(!game.quests.requests.contains(&Request::StatusChanged(QUEST)), "what is finished cannot fail");
    let entries: Vec<_> = game.quests.journal.entries().map(|entry| entry.stage).collect();
    assert_eq!(entries, [3, 2, 1]);
}

#[test]
fn finished_quests_lead_to_the_next() {
    for (flags, expected) in [(1, Start::GoesOn), (0, Start::Tried)] {
        let stage = [field(b"INDX", [1, 0, 0, 0]), field(b"QSDT", [flags])];
        let entry = [number(b"NAM0", OTHER.0), field(b"CNAM", b"On to the next\0")];
        let mut game = Game::new(&[quest(QUEST, 0, 0, &[&stage[..], &entry].concat()), quest(OTHER, 0, 0, &[])]);
        game.begin(QUEST);
        game.with(|quests, with| quests.set_stage(QUEST, 1, with));
        game.go_on();
        assert_eq!(game.quests.start(OTHER), expected);
    }
}

#[test]
fn an_entry_needs_its_conditions() {
    let fields = [
        field(b"INDX", [1, 0, 0, 0]),
        field(b"QSDT", [0]),
        is_good(),
        field(b"CNAM", b"First\0"),
        field(b"QSDT", [0]),
        field(b"CNAM", b"Second\0"),
    ];
    let mut game = Game::new(&[quest(QUEST, 0, 0, &fields)]);
    game.begin(QUEST);
    assert!(game.with(|quests, with| quests.set_stage(QUEST, 1, with)));
    let entries: Vec<_> = game.quests.journal.entries().map(|entry| entry.number).collect();
    assert_eq!(entries, [1]);
    assert_eq!(game.with(|quests, with| quests.journal_text(QUEST, 1, with)).as_deref(), Some("Second"));
}

#[test]
fn objectives_that_belong_together_are_done_together() {
    // It is enough to do 20 or 30.
    let objectives = [objective(10, 0), objective(20, 0), objective(30, 1), objective(40, 0)].concat();
    let mut game = Game::new(&[quest(QUEST, 0, 0, &objectives)]);
    game.begin(QUEST);
    let mut set = |objective, state| {
        game.with(|quests, with| quests.set_objective(QUEST, objective, state, with));
        game.objectives()
    };
    use ObjectiveState::{CompletedDisplayed, Displayed};
    set(40, Displayed);
    set(30, Displayed);
    assert_eq!(set(20, Displayed), [(40, Displayed), (20, Displayed), (30, Displayed)]);
    let done = set(30, CompletedDisplayed);
    assert_eq!(done, [(40, Displayed), (20, CompletedDisplayed), (30, CompletedDisplayed)]);
    let shown = |notice| Request::Show { notice, quest: QUEST };
    assert!(game.quests.requests.contains(&shown(Notice::Started)));
    assert!(game.quests.requests.contains(&shown(Notice::ObjectiveCompleted(30))));
    assert!(!game.quests.requests.contains(&shown(Notice::ObjectiveCompleted(20))));
}

#[test]
fn a_long_journal_forgets_the_first_quest() {
    let objectives = [objective(1, 0), objective(2, 0)].concat();
    let mut game = Game::new(&[quest(QUEST, 0, 0, &objectives), quest(OTHER, 0, 0, &objectives)]);
    game.quests.journal.limits.most_objectives = 2;
    game.begin(QUEST);
    game.begin(OTHER);
    for (quest, objective) in [(QUEST, 1), (QUEST, 2), (OTHER, 2)] {
        game.with(|quests, with| quests.set_objective(quest, objective, ObjectiveState::Displayed, with));
    }
    let quests: Vec<_> = game.quests.journal.objectives().iter().map(|shown| shown.quest).collect();
    assert_eq!(quests, [OTHER]);
}

#[test]
fn aliases_choose_by_conditions_and_reserve() {
    const RESERVES: u32 = 1;
    const ONLY_ACTORS: u32 = 1 << 18;
    let alias = [number(b"ALST", 3), number(b"FNAM", RESERVES | ONLY_ACTORS), is_good(), field(b"ALED", [])];
    let mut game = Game::new(&[quest(QUEST, 0, 0, &alias), quest(OTHER, 0, 0, &alias)]);
    // Nothing is reserved before the quests have begun that start with the game.
    game.with(|quests, with| quests.start_all(with));
    game.quests.start(QUEST);
    assert!(game.go_on().contains(&Request::CouldNotStart(QUEST)), "nobody is good");

    game.facts.good.insert(FRIEND);
    let requests = game.begin(QUEST);
    let alias = AliasId { quest: QUEST, number: 3 };
    assert_eq!(game.references(3), [FRIEND]);
    assert_eq!(game.quests.roles(FRIEND), [alias]);
    assert!(requests.contains(&Request::Role { alias, reference: FRIEND, change: RoleChange::Begins }));
    assert!(game.quests.is_reserved(FRIEND));
    game.quests.start(OTHER);
    assert!(game.go_on().contains(&Request::CouldNotStart(OTHER)), "the friend is taken");

    game.quests.stop(QUEST);
    let requests = game.go_on();
    assert!(requests.contains(&Request::Role { alias, reference: FRIEND, change: RoleChange::Ends }));
    assert!(game.quests.roles(FRIEND).is_empty() && !game.quests.is_reserved(FRIEND));
    game.begin(OTHER);
}

#[test]
fn what_was_made_vanishes_if_another_alias_stays_empty() {
    const ONLY_ACTORS: u32 = 1 << 18;
    let fields = [
        number(b"ALST", 0),
        number(b"FNAM", ONLY_ACTORS),
        is_good(),
        field(b"ALED", []),
        number(b"ALST", 1),
        number(b"ALCO", ENEMY.0),
        number(b"ALCA", 0),
        field(b"ALED", []),
        number(b"ALST", 2),
        field(b"ALED", []),
    ];
    let mut game = Game::new(&[quest(QUEST, 0, 0, &fields)]);
    game.facts.good.insert(FRIEND);
    game.quests.start(QUEST);
    assert!(game.go_on().contains(&Request::CouldNotStart(QUEST)));
    assert_eq!(game.facts.discarded, [FormId(0xff00_0001)]);
    assert_eq!(game.references(0), []);
    assert_eq!(game.references(1), []);
}

#[test]
fn aliases_follow_those_of_other_quests() {
    const OPTIONAL_AND_FOLLOWS: u32 = 1 << 1 | 1 << 20;
    let lender = [number(b"ALST", 7), number(b"FNAM", 1 << 1), field(b"ALED", [])];
    let borrower = [
        number(b"ALST", 2),
        number(b"FNAM", OPTIONAL_AND_FOLLOWS),
        number(b"ALEQ", OTHER.0),
        number(b"ALEA", 7),
        field(b"ALED", []),
    ];
    let mut game = Game::new(&[quest(QUEST, 0, 0, &borrower), quest(OTHER, 0, 0, &lender)]);
    game.begin(OTHER);
    game.begin(QUEST);
    assert_eq!(game.references(2), []);
    let lender = AliasId { quest: OTHER, number: 7 };
    game.with(|quests, with| quests.force_reference(lender, ENEMY, with));
    assert_eq!(game.references(2), [ENEMY]);
    game.with(|quests, with| quests.clear_reference(lender, with));
    assert_eq!(game.references(2), []);
}

#[test]
fn texts_have_names_and_values() {
    const VARIABLE: FormId = FormId(0xb00);
    const STORES_NAME: u32 = 1 << 8;
    let fields = [
        number(b"QTGL", VARIABLE.0),
        number(b"ALST", 0),
        field(b"ALID", b"Boss\0"),
        number(b"FNAM", STORES_NAME),
        is_good(),
        field(b"ALED", []),
    ];
    let variable = record(b"GLOB", VARIABLE, &[field(b"EDID", b"Payment\0"), field(b"FLTV", 1.0_f32.to_le_bytes())]);
    let mut game = Game::new(&[variable, quest(QUEST, 0, 0, &fields)]);
    game.facts.good.insert(FRIEND);
    game.facts.value = 2.5;
    game.begin(QUEST);
    let mut complete = |text: &str| game.with(|quests, with| quests.complete_text(text, QUEST, 1, with));
    assert_eq!(complete("My <Alias=Boss> gets <Global=Payment>."), "My friend gets 2.50.");
    assert_eq!(complete("<Alias.NameCap=boss> <Alias=Nobody> <Other=1>"), "Friend [...] <Other=1>");

    for (value, expected) in [(3.0005, "3"), (3.002, "3.00"), (2.9995, "3.00")] {
        game.facts.value = value;
        assert!(game.with(|quests, with| quests.update_value(QUEST, VARIABLE, with)));
        let text = game.with(|quests, with| quests.complete_text("<Global=payment>", QUEST, 1, with));
        assert_eq!(text, expected);
    }
}

#[test]
fn quests_with_a_higher_priority_come_first() {
    let mut game = Game::new(&[quest(QUEST, 0, 50, &[]), quest(OTHER, 0, 50, &[]), quest(FormId(0x7ff), 0, 60, &[])]);
    for quest in [OTHER, QUEST, FormId(0x7ff)] {
        game.begin(quest);
    }
    assert_eq!(game.quests.running(), [FormId(0x7ff), OTHER, QUEST]);
}

#[test]
fn quests_that_run_once_do_not_begin_again() {
    const RUNS_ONCE: u16 = 1 << 8;
    let mut game = Game::new(&[quest(QUEST, RUNS_ONCE, 0, &[]), quest(OTHER, 0, 0, &[])]);
    for quest in [QUEST, OTHER] {
        game.begin(quest);
        assert_eq!(game.quests.start(quest), Start::GoesOn);
        game.quests.stop(quest);
        game.go_on();
    }
    assert_eq!(game.quests.start(QUEST), Start::Refused);
    assert_eq!(game.quests.start(OTHER), Start::Tried);
}

/// A game in which two quests can begin when the player gets a level, one after the other, as often as all had their turn.
fn game_with_story(quest_flags: u16) -> Game {
    const ALL_BEFORE_REPEATING: u32 = 1 << 16;
    const TOP: FormId = FormId(0xc00);
    const LIST: FormId = FormId(0xc01);
    let quest = |id| quest(id, quest_flags, 0, &[field(b"ENAM", b"LEVL")]);
    let list = [
        number(b"PNAM", TOP.0),
        number(b"DNAM", ALL_BEFORE_REPEATING),
        number(b"QNAM", 2),
        number(b"NNAM", QUEST.0),
        number(b"NNAM", OTHER.0),
    ];
    Game::new(&[
        quest(QUEST),
        quest(OTHER),
        record(b"SMEN", TOP, &[field(b"ENAM", b"LEVL")]),
        record(b"SMQN", LIST, &list),
    ])
}

#[test]
fn events_begin_the_quests_of_a_list_in_turn() {
    let mut game = game_with_story(0);
    game.facts.days = 1.0;
    let event = Event { kind: EventKind::named(*b"LEVL").unwrap(), told: vec![Told::Number(2)] };
    for expected in [QUEST, OTHER, QUEST] {
        let number = game.quests.tell(event.clone());
        let requests = game.go_on();
        assert!(requests.contains(&Request::EventDone { event: number, began: true }));
        assert_eq!(game.quests.running(), [expected]);
        assert_eq!(game.quests.get(expected).unwrap().event(), Some(&event));
        game.quests.stop(expected);
        game.go_on();
    }
    let other = Event { kind: EventKind::named(*b"CURE").unwrap(), told: vec![Told::Form(None)] };
    let event = game.quests.tell(other);
    assert!(game.go_on().contains(&Request::EventDone { event, began: false }));
}

#[test]
fn quests_that_run_once_get_no_second_turn() {
    const RUNS_ONCE: u16 = 1 << 8;
    let mut game = game_with_story(RUNS_ONCE);
    game.facts.days = 1.0;
    let event = Event { kind: EventKind::named(*b"LEVL").unwrap(), told: vec![Told::Number(2)] };
    for expected in [&[QUEST][..], &[OTHER], &[]] {
        game.quests.tell(event.clone());
        game.go_on();
        assert_eq!(game.quests.running(), expected);
        expected.iter().for_each(|&quest| game.quests.stop(quest));
        game.go_on();
    }
}

#[test]
fn a_quest_keeps_each_reference_once() {
    let fields = [
        number(b"ALST", 0),
        is_good(),
        field(b"ALED", []),
        number(b"ALST", 1),
        number(b"FNAM", 1 << 1),
        field(b"ALED", []),
    ];
    let mut game = Game::new(&[quest(QUEST, 0, 0, &fields)]);
    game.facts.good.insert(FRIEND);
    assert_eq!(game.with(|quests, with| quests.start_now(QUEST, with)), Start::Begins);
    game.quests.requests.clear();
    let second = AliasId { quest: QUEST, number: 1 };
    let keep = |reference| Request::Keep { quest: QUEST, reference };
    let let_go = |reference| Request::LetGo { quest: QUEST, reference };
    // The friend is already being loaded for the first alias.
    game.with(|quests, with| quests.force_reference(second, FRIEND, with));
    assert!(!game.quests.requests.contains(&keep(FRIEND)));
    game.with(|quests, with| quests.force_reference(second, ENEMY, with));
    assert!(game.quests.requests.contains(&keep(ENEMY)) && !game.quests.requests.contains(&let_go(FRIEND)));
    game.with(|quests, with| quests.clear_reference(second, with));
    assert!(game.quests.requests.contains(&let_go(ENEMY)));
}

#[test]
fn events_wait_if_there_is_no_time() {
    let mut game = game_with_story(0);
    let event = Event { kind: EventKind::named(*b"LEVL").unwrap(), told: vec![Told::Number(2)] };
    game.quests.tell(event);
    game.with(|quests, with| quests.update(|| false, with));
    assert_eq!(game.quests.requests, []);
    assert!(!game.go_on().is_empty());
}

#[test]
fn whom_somebody_talks_about_stays_in_aliases() {
    let alias = [number(b"ALST", 0), is_good(), field(b"ALED", [])];
    let mut game = Game::new(&[quest(QUEST, 0, 0, &alias)]);
    game.facts.good.insert(ENEMY);
    game.begin(QUEST);
    game.facts.is_talked_about = true;
    game.quests.stop(QUEST);
    game.go_on();
    assert_eq!(game.references(0), [ENEMY]);
    game.facts.is_talked_about = false;
    game.go_on();
    assert_eq!(game.references(0), []);
}

#[test]
fn large_numbers_lose_more_than_their_fraction() {
    assert_eq!([2.9, -2.9, 2_147_483_520.0].map(truncated), [2, -2, 2_147_483_520]);
    assert_eq!([2_147_483_648.0, -3e9, f32::NAN].map(truncated), [i32::MIN; 3]);
}
