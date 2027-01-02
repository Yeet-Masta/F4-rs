//! What can be worked out by hand, without the game.

use f4_core::random::Random;
use f4_formats::plugin::{Header, Tag};
use f4_forms::{
    FormId, Forms, Link,
    answer::Answer,
    condition::Condition,
    dialogue::Topic,
    load_order::{Plugin, Slot},
    quest::Quest,
};
use f4_world::ReferenceKey;

use super::{
    Chooser, Circumstances, Date, Effect, Line, Memory, Moment, Occasion, Progress, Quests, Talk, Topics, Voice,
    VoiceFile, VoiceSettings,
};

/// The bytes of numbers, as fields of records have them.
pub fn numbers(numbers: &[u32]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
}

/// A record of a plugin, with its type, its flags, the number of the form and its fields.
pub fn record(tag: [u8; 4], flags: u32, id: u32, fields: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut data = Vec::new();
    for (tag, contents) in fields {
        data.extend(*tag);
        data.extend((contents.len() as u16).to_le_bytes());
        data.extend(contents);
    }
    [&tag[..], &numbers(&[data.len() as u32, flags, id, 0, 131]), &data].concat()
}

/// The forms of a plugin with these records.
pub fn forms_in(slot: Slot, records: &[Vec<u8>]) -> Forms {
    let plugin = Plugin { name: String::new(), header: Header::default(), slot, masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &[record(*b"TES4", 0, 0, &[]), records.concat()].concat(), None).unwrap();
    forms
}

const QUEST: u32 = 0x800;
const TOPIC: u32 = 0x801;
const GROUP: u32 = 0x40;
const TALK: Talk = Talk { speaker: None, listener: None };

/// Somewhere, where all quests run and a condition is true if it asks for an odd function.
struct Anywhere;

impl Circumstances for Anywhere {
    fn is_true(&mut self, condition: &Condition, _: Talk, _: Option<Link<Quest>>) -> bool {
        condition.function % 2 == 1
    }

    fn is_running(&self, _: Link<Quest>) -> bool {
        true
    }

    fn player(&self) -> Option<ReferenceKey> {
        None
    }

    fn is_activated(&self, _: ReferenceKey) -> bool {
        true
    }
}

fn quest() -> Vec<u8> {
    record(*b"QUST", 0, QUEST, &[(b"DNAM", vec![0; 12])])
}

/// A topic for when somebody meets someone.
fn topic(flags: u8) -> Vec<u8> {
    let fields = [(b"QNAM", numbers(&[QUEST])), (b"DATA", vec![flags, 0, 0, 0]), (b"SNAM", b"HELO".to_vec())];
    record(*b"DIAL", 0, TOPIC, &fields)
}

/// The flags of an answer, and its time in parts of a day.
fn flags(flags: u16, reset: u16) -> (&'static [u8; 4], Vec<u8>) {
    (b"ENAM", [flags.to_le_bytes(), reset.to_le_bytes()].concat())
}

/// A condition for a function.
fn condition(function: u32) -> (&'static [u8; 4], Vec<u8>) {
    (b"CTDA", numbers(&[0, 0, function, 0, 0, 0, 0, 0]))
}

fn link<T>(id: u32) -> Link<T> {
    Link::new(FormId(id))
}

/// Asks for several answers, one after the other, and remembers them.
fn talk(forms: &Forms, memory: &mut Memory, count: usize) -> Vec<u32> {
    let topics = Topics::new(forms);
    let mut dice = Random::new(1);
    let answers = (0..count).map(|_| {
        let mut chooser = Chooser { forms, topics: &topics, memory, dice: &mut dice, circumstances: &mut Anywhere };
        let answer = chooser.answer(link(TOPIC), TALK);
        if let Some(answer) = answer {
            memory.finish(forms, answer, Date::default());
        }
        answer.map_or(0, |answer| answer.id.0)
    });
    answers.collect()
}

/// The children of a topic are in a group behind it.
fn forms(topic: Vec<u8>, answers: &[Vec<u8>]) -> Forms {
    let answers = answers.concat();
    let size = answers.len() as u32 + 24;
    let children = [&b"GRUP"[..], &numbers(&[size, TOPIC, 7, 0, 0]), &answers].concat();
    forms_in(Slot::Normal(0), &[quest(), topic, children])
}

#[test]
fn the_first_possible_answer_is_given() {
    let forms = forms(
        topic(0),
        &[
            record(*b"INFO", 0, 0x810, &[flags(0, 0), condition(2)]),
            record(*b"INFO", 0, 0x811, &[flags(0x4, 0), condition(1)]),
            record(*b"INFO", 0, 0x812, &[flags(0, 0), condition(1)]),
            record(*b"INFO", 0, 0x813, &[flags(0, 0)]),
        ],
    );
    // The first one is not possible, and the second one is said once.
    assert_eq!(talk(&forms, &mut Memory::default(), 3), [0x811, 0x812, 0x812]);
}

#[test]
fn everything_is_said_before_something_is_repeated() {
    let answers = [0x810, 0x811, 0x812].map(|id| record(*b"INFO", 0, id, &[flags(0x2, 0)]));
    let forms = forms(topic(1), &answers);
    for round in talk(&forms, &mut Memory::default(), 30).chunks(3) {
        let mut round = round.to_vec();
        round.sort_unstable();
        assert_eq!(round, [0x810, 0x811, 0x812]);
    }
}

#[test]
fn groups_remember_what_was_said() {
    let in_group = (b"GNAM", numbers(&[0x810]));
    let forms = forms(
        topic(0),
        &[
            record(*b"INFO", GROUP, 0x810, &[flags(0, 0)]),
            record(*b"INFO", 0, 0x811, &[flags(0, 0), in_group.clone()]),
            record(*b"INFO", 0, 0x812, &[flags(0, 0), in_group]),
        ],
    );
    // Without chance, the second one only has its turn because the first one was said.
    assert_eq!(talk(&forms, &mut Memory::default(), 2), [0x811, 0x812]);
}

#[test]
fn groups_in_a_circle_have_no_end() {
    let in_group = |id| (b"GNAM", numbers(&[id]));
    let forms = forms(
        topic(0),
        &[
            record(*b"INFO", GROUP, 0x810, &[flags(0x100, 0), in_group(0x811)]),
            record(*b"INFO", GROUP, 0x811, &[flags(0x100, 0), in_group(0x810)]),
            record(*b"INFO", 0, 0x812, &[flags(0, 0), in_group(0x811)]),
        ],
    );
    let mut memory = Memory::default();
    memory.finish(&forms, link(0x812), Date::default());
    assert!([0x810, 0x811, 0x812].iter().all(|&answer| memory.is_said(link(answer))));
    // None of them can be reached from the topic.
    assert_eq!(talk(&forms, &mut memory, 1), [0]);
}

#[test]
fn groups_of_other_topics_are_left_out() {
    let forms = forms(topic(0), &[record(*b"INFO", 0, 0x811, &[flags(0, 0), (b"GNAM", numbers(&[0x900]))])]);
    assert_eq!(talk(&forms, &mut Memory::default(), 1), [0]);
}

#[test]
fn quests_are_asked_for_an_occasion() {
    let forms = forms(topic(0), &[record(*b"INFO", 0, 0x810, &[flags(0, 0)])]);
    let ask = |occasion, quests: Quests<'_>| {
        let mut chooser = Chooser {
            forms: &forms,
            topics: &Topics::new(&forms),
            memory: &mut Memory::default(),
            dice: &mut Random::new(1),
            circumstances: &mut Anywhere,
        };
        chooser.answer_on(occasion, quests, TALK)
    };
    let running = [link(QUEST)];
    assert_eq!(ask(Occasion::HELLO, Quests::Running(&running)), Some(link(0x810)));
    assert_eq!(ask(Occasion::HELLO, Quests::Only(link(QUEST))), Some(link(0x810)));
    assert_eq!(ask(Occasion::HELLO, Quests::Running(&[])), None);
    assert_eq!(ask(Occasion::GREETING, Quests::Running(&running)), None);
}

#[test]
fn answers_wait_for_hours() {
    /// A quarter of a day.
    const SIX_HOURS: u16 = 16_384;

    let forms = forms(topic(0), &[record(*b"INFO", 0, 0x810, &[flags(0, SIX_HOURS)])]);
    let said = Date { year: 2287, month: 9, day: 23, hour: 10.0 };
    let rests_at = |now: Date| {
        let mut memory = Memory::default();
        memory.finish(&forms, link(0x810), said);
        memory.wake(&forms, now, |_| 0.0);
        memory.is_resting(link(0x810))
    };
    assert!(rests_at(Date { hour: 15.9, ..said }));
    assert!(!rests_at(Date { hour: 16.1, ..said }));
    // On the next day, only the hours before count as later. This is a mistake of the original.
    assert!(!rests_at(Date { day: 24, hour: 3.0, ..said }));
    assert!(rests_at(Date { day: 24, hour: 17.0, ..said }));
}

#[test]
fn answers_with_many_days_wait_for_ever() {
    let global = record(*b"GLOB", 0, 0x820, &[(b"FLTV", 3.0_f32.to_le_bytes().to_vec())]);
    let answer = record(*b"INFO", 0, 0x810, &[flags(0, 0), (b"MODQ", numbers(&[0x820]))]);
    let forms = forms(topic(0), &[answer, global]);
    let mut memory = Memory::default();
    let said = Date { year: 2287, month: 9, day: 1, hour: 0.0 };
    memory.finish(&forms, link(0x810), said);
    // 72 hours are still 49 behind the 23 that the original takes off.
    memory.wake(&forms, Date { year: 2300, hour: 23.9, ..said }, |_| 3.0);
    assert!(memory.is_resting(link(0x810)));
}

/// The start of a response with this number and percentage.
fn response(number: u8, percentage: u16) -> (&'static [u8; 4], Vec<u8>) {
    let [low, high] = percentage.to_le_bytes();
    let data = [&numbers(&[u32::MAX])[..], &[number], &numbers(&[0]), &[0, low, high], &numbers(&[u32::MAX; 2])];
    (b"TRDA", data.concat())
}

#[test]
fn a_line_tells_what_happens_when() {
    let scene = (b"TSCE", numbers(&[0x830]));
    let stages = (b"TIQS", [10_u16.to_le_bytes(), 20_u16.to_le_bytes()].concat());
    let text = (b"NAM1", b"Ten lettrs\0".to_vec());
    // It starts its scene when it ends, and ends that of the speaker.
    let answer = record(
        *b"INFO",
        0,
        0x810,
        &[flags(0x41, 0), response(1, 0), text, response(2, 50), scene, (b"INTV", numbers(&[3])), stages],
    );
    let forms = forms(topic(0), &[answer]);
    let mut memory = Memory::default();
    let settings = VoiceSettings::default();
    let mut line = Line::new(link(0x810), None);
    let result = |moment, stage| Effect::Result { answer: link::<Answer>(0x810), moment, stage: Some(stage) };
    assert_eq!(line.begin(&forms), [result(Moment::Begin, 10)]);

    let first = line.response(&forms).unwrap();
    assert_eq!(first.text, "Ten lettrs");
    assert_eq!(settings.length(Voice::default(), first), 0.5);
    assert_eq!(settings.length(Voice { sound: Some(2.0), lips: Some(0.0) }, first), 2.1);
    assert_eq!(settings.length(Voice { sound: Some(2.0), lips: Some(3.0) }, first), 3.1);

    let mut advance = |line: &mut Line, seconds| line.advance(&forms, &mut memory, &settings, seconds, Date::default());
    line.say(4.0);
    assert_eq!(advance(&mut line, 2.5), []);
    // Only the last response can be interrupted without a percentage of its own.
    assert!(!line.is_interruptible(&forms, &settings));
    // Less than 30 percent are left.
    assert_eq!(advance(&mut line, 1.0), [Progress::ShowSubtitle]);
    assert_eq!(advance(&mut line, 0.5), [Progress::ResponseIsOver]);

    assert!(line.is_last(&forms));
    line.say(4.0);
    assert_eq!(advance(&mut line, 1.9), []);
    assert!(!line.is_interruptible(&forms, &settings));
    assert_eq!(advance(&mut line, 0.2), []);
    assert!(line.is_interruptible(&forms, &settings));
    let starts = Effect::StartScene { scene: link(0x830), phase: 3, alias: None };
    assert_eq!(advance(&mut line, 1.5), [Progress::ShowSubtitle, Progress::Effect(starts)]);
    assert_eq!(advance(&mut line, 0.2), [Progress::Effect(result(Moment::End, 20)), Progress::EndScene]);
    assert_eq!(advance(&mut line, 0.3), [Progress::ResponseIsOver]);
    assert_eq!(line.response(&forms), None);
    assert!(memory.is_said(link(0x810)) && memory.is_heard(link(0x810)));
}

#[test]
fn an_interrupted_line_still_counts() {
    let answer = record(*b"INFO", 0, 0x810, &[flags(0, 0), response(1, 0)]);
    let forms = forms(topic(0), &[answer]);
    let mut memory = Memory::default();
    let mut line = Line::new(link(0x810), None);
    line.say(4.0);
    let end = Effect::Result { answer: link(0x810), moment: Moment::End, stage: None };
    assert_eq!(line.interrupt(&forms, &mut memory, Date::default()), [end]);
    assert_eq!(line.interrupt(&forms, &mut memory, Date::default()), []);
    assert!(memory.is_said(link(0x810)));
}

#[test]
fn responses_can_be_those_of_an_answer_further_on() {
    let same_as = |id| (b"DNAM", numbers(&[id]));
    let answers = [
        record(*b"INFO", 0, 0x810, &[same_as(0x811)]),
        record(*b"INFO", 0, 0x811, &[same_as(0x812)]),
        record(*b"INFO", 0, 0x812, &[response(1, 0)]),
    ];
    let forms = forms(topic(0), &answers);
    let line = Line::new(link(0x810), None);
    let [response] = line.responses(&forms) else { panic!("it has one response") };
    // For the file, only the next one is looked at.
    assert_eq!(VoiceFile::new(&forms, line.answer, response).unwrap().name, "00000811_1");
}

#[test]
fn answers_in_a_circle_have_no_end() {
    let same_as = |id| (b"DNAM", numbers(&[id]));
    let answers =
        [record(*b"INFO", 0, 0x810, &[same_as(0x811)]), record(*b"INFO", 0, 0x811, &[same_as(0x810), response(1, 0)])];
    let forms = forms(topic(0), &answers);
    // The original would look for ever.
    assert_eq!(Line::new(link(0x810), None).responses(&forms).len(), 1);
}

#[test]
fn files_of_small_plugins_have_short_numbers() {
    let topic_record = record(*b"DIAL", 0, TOPIC, &[]);
    let answer = record(*b"INFO", 0, 0x812, &[response(3, 0)]);
    let children = [&b"GRUP"[..], &numbers(&[answer.len() as u32 + 24, TOPIC, 7, 0, 0]), &answer].concat();
    let forms = forms_in(Slot::Small(0x123), &[topic_record, children]);
    let topic: &Topic = &forms.topics.iter().next().unwrap().data;
    let answer = topic.answers[0];
    assert_eq!(answer.id, FormId(0xfe12_3812));
    let response = &forms.get(answer).unwrap().data.responses[0];
    let file = VoiceFile::new(&forms, answer, response).unwrap();
    assert_eq!(file.name, "00000812_3");
    let path = file.path("Small.esl", "MaleEvenToned");
    assert_eq!(path, r"Data\Sound\Voice\Small.esl\MaleEvenToned\00000812_3.wav");
    assert_eq!(Tag(*b"DIAL"), <Topic as f4_forms::FormType>::TAG);
}
