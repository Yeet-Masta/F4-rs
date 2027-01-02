//! Quests of a small made-up plugin, without the game.

use f4_core::name::Name;
use f4_forms::{
    FormId, Forms,
    load_order::{Plugin, Slot},
};

use super::{Course, Journal, News, Objective, ObjectiveKey, Progress, SMALL, source::Quests};
use crate::pipboy::data::{Entry, Group, Source, Tree, Value};

const QUEST: FormId = FormId(0x800);
const ERRAND: FormId = FormId(0x801);

fn record(tag: &[u8; 4], id: u32, data: &[u8]) -> Vec<u8> {
    let numbers = [data.len() as u32, 0, id, 0, 131].map(u32::to_le_bytes);
    [&tag[..], numbers.as_flattened(), data].concat()
}

fn field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [&tag[..], &u16::try_from(data.len()).unwrap().to_le_bytes(), data].concat()
}

/// A quest whose second and third objectives can be done in the place of the first one.
fn quest(id: FormId, kind: u8) -> Vec<u8> {
    let start = field(b"DNAM", &[0, 0, 0, 0, 0, 0, 0, 0, kind, 0, 0, 0]);
    let objective = |(number, flags): (u16, u32)| {
        [field(b"QOBJ", &number.to_le_bytes()), field(b"FNAM", &flags.to_le_bytes())].concat()
    };
    let objectives = [(10, 0), (20, 1), (30, 1), (40, 0)].map(objective);
    record(b"QUST", id.0, &[start, objectives.concat()].concat())
}

fn key(quest: FormId, number: u16) -> ObjectiveKey {
    ObjectiveKey { quest, instance: 1, number }
}

fn open(quest: FormId, number: u16) -> Objective {
    Objective { key: key(quest, number), progress: Progress::Open, is_displayed: true }
}

struct Notes {
    forms: Forms,
    objectives: Vec<Objective>,
    news: Vec<News>,
}

impl Notes {
    fn new() -> Self {
        let plugin =
            Plugin { name: String::new(), header: Default::default(), slot: Slot::Normal(0), masters: Vec::new() };
        let contents = [record(b"TES4", 0, &[]), quest(QUEST, 1), quest(ERRAND, SMALL)].concat();
        let mut forms = Forms::default();
        forms.load(&plugin, &contents, None).unwrap();
        Self { forms, objectives: Vec::new(), news: Vec::new() }
    }
}

impl Journal for Notes {
    fn forms(&self) -> &Forms {
        &self.forms
    }
    fn objectives(&self) -> Vec<Objective> {
        self.objectives.clone()
    }
    fn course(&self, _: FormId) -> Course {
        Course { instance: 1, is_running: true, ..Course::default() }
    }
    fn title(&self, _: FormId, _: u32) -> String {
        "Title".to_owned()
    }
    fn story(&self, _: FormId, _: u32) -> String {
        String::new()
    }
    fn task(&self, objective: ObjectiveKey) -> String {
        objective.number.to_string()
    }
    fn targets(&self, _: ObjectiveKey) -> Vec<FormId> {
        Vec::new()
    }
    fn shares_room(&self, _: FormId) -> bool {
        false
    }
    fn marker(&self, _: FormId, _: bool) -> Option<FormId> {
        None
    }
    fn quest_news(&self) -> &[News] {
        &self.news
    }
}

fn member<'a>(tree: &'a Tree, object: Entry, name: &str) -> &'a Value {
    tree.value(tree.member(object, Name::new(name)).unwrap()).unwrap()
}

/// The number of each listed quest, with the text of its objectives and whether each stands for the one before it too.
fn listed(tree: &Tree) -> Vec<(u32, Vec<(String, bool)>)> {
    let quests = tree.items(tree.group(Group::Quests)).iter();
    quests
        .map(|&quest| {
            let Value::Unsigned(id) = *member(tree, quest, "formID") else { panic!("no number") };
            let objectives = tree.items(tree.member(quest, Name::new("objectives")).unwrap()).iter();
            let shown = objectives.map(|&objective| {
                let Value::Text(text) = member(tree, objective, "text") else { panic!("no text") };
                (text.to_string(), *member(tree, objective, "or") == Value::Bool(true))
            });
            (id, shown.collect())
        })
        .collect()
}

fn texts(all: &[(&str, bool)]) -> Vec<(String, bool)> {
    all.iter().map(|(text, is_alternative)| ((*text).to_owned(), *is_alternative)).collect()
}

/// The game tells of each objective at once. Here all of a frame come together, when the journal has them already.
#[test]
fn several_objectives_of_a_frame_are_listed_once() {
    let (mut notes, mut tree, mut source) = (Notes::new(), Tree::default(), Quests::default());
    notes.objectives = [10, 40].map(|number| open(QUEST, number)).to_vec();
    notes.news = [10, 40].map(|number| News::Objective(key(QUEST, number))).to_vec();
    source.update(&mut tree, &notes);
    assert_eq!(listed(&tree), [(QUEST.0, texts(&[("10", false), ("40", false)]))]);
}

#[test]
fn what_was_dropped_meanwhile_is_not_listed() {
    let (mut notes, mut tree, mut source) = (Notes::new(), Tree::default(), Quests::default());
    notes.news = vec![News::Objective(key(QUEST, 10)), News::Dropped { quest: QUEST, instance: 1 }];
    source.update(&mut tree, &notes);
    assert_eq!(listed(&tree), []);
}

#[test]
fn objectives_stand_beside_those_that_can_take_their_place() {
    let (mut notes, mut tree, mut source) = (Notes::new(), Tree::default(), Quests::default());
    for number in [20, 40, 30, 10] {
        notes.objectives.push(open(QUEST, number));
        notes.news = vec![News::Objective(key(QUEST, number))];
        source.update(&mut tree, &notes);
    }
    let expected = texts(&[("10", false), ("20", true), ("30", true), ("40", false)]);
    assert_eq!(listed(&tree), [(QUEST.0, expected)]);
}

#[test]
fn small_quests_share_an_entry_while_something_is_left_to_do() {
    let (mut notes, mut tree, mut source) = (Notes::new(), Tree::default(), Quests::default());
    notes.objectives = vec![open(ERRAND, 10), open(QUEST, 10), open(ERRAND, 40)];
    source.fill(&mut tree, &notes, false);
    let quest = (QUEST.0, texts(&[("10", false)]));
    // The entry for all small ones has the number 0, and comes last.
    assert_eq!(listed(&tree), [quest.clone(), (0, texts(&[("10", false), ("40", false)]))]);

    for (place, number) in [(0, 10), (2, 40)] {
        notes.objectives[place].progress = Progress::Done;
        notes.news = vec![News::Objective(key(ERRAND, number))];
        source.update(&mut tree, &notes);
    }
    assert_eq!(listed(&tree), [quest]);
}
