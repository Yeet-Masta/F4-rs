//! A made-up plugin with lines that have all that the owner's rarely have: sounds in the place of voices, percentages,
//! ends of scenes, and responses of others.

use f4_core::random::Random;
use f4_formats::plugin::{Header, Tag};
use f4_forms::{
    FormId, Forms, Link,
    answer::Answer,
    load_order::{Plugin, Slot},
};

use crate::stage::field;

/// The numbers of its forms.
pub const QUEST: u32 = 0x800;
pub const SCENES: [u32; 2] = [0x801, 0x802];
pub const SOUND: u32 = 0x810;
pub const OUTPUT: u32 = 0x811;
pub const IDLE: u32 = 0x812;
pub const FACE: u32 = 0x813;
/// The one that is played with recorded voices.
pub const TALK_IDLE: u32 = 0x814;
pub const TOPICS: u32 = 0x900;
/// A topic about which there is nothing to say.
pub const EMPTY_TOPIC: u32 = TOPICS + OCCASIONS.len() as u32;
const ANSWERS: u32 = 0xa00;
const ANSWERS_OF_TOPIC: u32 = 12;

/// The occasions of its topics.
const OCCASIONS: [&[u8; 4]; 7] = [b"HELO", b"SCEN", b"SCEN", b"WFPI", b"TRAD", b"IMPT", b"IMQU"];

/// A record of a plugin, as the game reads it.
pub struct Made {
    pub tag: Tag,
    pub id: u32,
    pub data: Vec<u8>,
}

fn numbers(numbers: &[u32]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
}

fn of_type(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    field(Tag(*tag), data)
}

/// Something by chance, or nothing.
fn maybe(dice: &mut Random, one_of: u32, number: u32) -> u32 {
    if dice.below(one_of) == 0 { number } else { 0 }
}

fn response(dice: &mut Random, number: u32) -> Vec<u8> {
    let face = if dice.below(3) == 0 { FACE } else { u32::MAX };
    let sound = maybe(dice, 5, SOUND);
    let percentage = [0, 0, 20, 90][dice.below(4) as usize];
    let start = [numbers(&[face]), vec![number as u8], numbers(&[sound]), vec![0, percentage, 0]].concat();
    let mut data = of_type(b"TRDA", &[start, numbers(&[u32::MAX; 2])].concat());
    let text = "x".repeat([0, 5, 19, 20, 21, 90][dice.below(6) as usize]);
    data.extend(of_type(b"NAM1", format!("{text}\0").as_bytes()));
    if dice.below(4) == 0 {
        data.extend(of_type(b"SNAM", &numbers(&[IDLE])));
    }
    if dice.below(4) == 0 {
        data.extend(of_type(b"WZMD", &[]));
    }
    data
}

fn answer(dice: &mut Random, id: u32) -> Vec<u8> {
    const STARTS_SCENE_AT_END: u32 = 0x1;
    const ENDS_SCENE: u32 = 0x40;
    const HAS_NO_LIPS: u32 = 0x800;

    let flags = maybe(dice, 2, STARTS_SCENE_AT_END) | maybe(dice, 2, ENDS_SCENE) | maybe(dice, 3, HAS_NO_LIPS);
    let mut data = of_type(b"ENAM", &numbers(&[flags]));
    for number in 0..[0, 1, 1, 2, 2, 3][dice.below(6) as usize] {
        data.extend(response(dice, number + 1));
    }
    if dice.below(2) == 0 {
        data.extend(of_type(b"TSCE", &numbers(&[SCENES[dice.below(2) as usize]])));
    }
    if dice.below(6) == 0 && id != ANSWERS {
        // Those before are there when the game links it.
        data.extend(of_type(b"DNAM", &numbers(&[ANSWERS + dice.below(id - ANSWERS)])));
    }
    if dice.below(4) == 0 {
        data.extend(of_type(b"ONAM", &numbers(&[OUTPUT])));
    }
    data.extend(of_type(b"INAM", &numbers(&[dice.below(4)])));
    data
}

/// Its records.
pub fn records() -> Vec<Made> {
    let mut dice = Random::new(7);
    let made = |tag: &[u8; 4], id, data| Made { tag: Tag(*tag), id, data };
    let mut records = vec![made(b"QUST", QUEST, of_type(b"DNAM", &[0; 12]))];
    for (place, id) in (0..).zip(SCENES) {
        // Each has an action about one of the topics for scenes.
        let action = [
            of_type(b"ANAM", &[0; 2]),
            of_type(b"ENAM", &[0; 4]),
            of_type(b"DATA", &numbers(&[TOPICS + 1 + place])),
            of_type(b"ANAM", &[]),
        ];
        records.push(made(b"SCEN", id, [of_type(b"PNAM", &numbers(&[QUEST])), action.concat()].concat()));
    }
    for place in 0..=OCCASIONS.len() {
        let occasion = OCCASIONS.get(place).copied().unwrap_or(b"HELO");
        let fields =
            [of_type(b"QNAM", &numbers(&[QUEST])), of_type(b"DATA", &[0; 4]), of_type(b"SNAM", occasion)].concat();
        records.push(made(b"DIAL", TOPICS + place as u32, fields));
        if place < OCCASIONS.len() {
            for answer_place in 0..ANSWERS_OF_TOPIC {
                let id = ANSWERS + place as u32 * ANSWERS_OF_TOPIC + answer_place;
                records.push(made(b"INFO", id, answer(&mut dice, id)));
            }
        }
    }
    records
}

/// The forms of these records as the port reads them.
pub fn forms(records: &[Made]) -> Forms {
    let record =
        |tag: &[u8; 4], id: u32, data: &[u8]| [&tag[..], &numbers(&[data.len() as u32, 0, id, 0, 131]), data].concat();
    let mut plugin = record(b"TES4", 0, &[]);
    let mut left = records.iter().peekable();
    while let Some(made) = left.next() {
        plugin.extend(record(&made.tag.0, made.id, &made.data));
        // The answers of a topic are in a group behind it.
        let mut answers = Vec::new();
        while let Some(answer) = left.next_if(|next| next.tag == Tag(*b"INFO")) {
            answers.extend(record(&answer.tag.0, answer.id, &answer.data));
        }
        if !answers.is_empty() {
            plugin.extend([&b"GRUP"[..], &numbers(&[answers.len() as u32 + 24, made.id, 7, 0, 0]), &answers].concat());
        }
    }
    let header = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&header, &plugin, None).unwrap();
    forms
}

/// The link to a form.
pub fn link<T>(id: u32) -> Link<T> {
    Link::new(FormId(id))
}

/// All of its answers.
pub fn answers(forms: &Forms) -> Vec<Link<Answer>> {
    forms.answers.iter().map(|answer| Link::new(answer.id)).collect()
}
