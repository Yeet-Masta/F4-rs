//! Asks both sides the same.

use std::collections::{BTreeMap, BTreeSet};

use f4_ai::conditions::{Argument, OtherForms, ParameterKind, Question, Scope, Signature};
use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, Link,
    condition::{Comparison, Condition, Parameter as InPlugin, ParametersAre, Subject, Value},
};
use f4_gameplay::conditions::world::{function, signature};
use f4_oracle::game::Game;

use super::{
    keys as key, kinds,
    place::Place,
    scripts::{self, TEXTS},
    stage::{self, StageQuestion, made_up_game},
};
use crate::conditions_people::{
    facts::{self, form, references},
    stage::{StageScope, address, change_world},
};

/// The game's table of functions for scripts and conditions.
const TABLE: usize = 0x1_436f_6dd0;
const ENTRY_SIZE: usize = 0x50;
const ENTRIES: u16 = 818;

/// The number of a scene among the kinds of parameters.
const SCENE: u32 = 67;
/// The function whose parameters depend on each other.
const GET_VATS_VALUE: u16 = 407;

/// How many of the functions are about the world.
const OURS: usize = 229;

/// A function for conditions, as the game has it in its table.
#[derive(Clone, Debug)]
struct Entry {
    id: u16,
    name: String,
    needs_subject: bool,
    /// The numbers of the kinds of its parameters.
    kinds: Vec<u32>,
    function: usize,
}

impl Entry {
    fn read(game: &Game, id: u16) -> Self {
        let place = TABLE + usize::from(id) * ENTRY_SIZE;
        // SAFETY: the places are those of the table. Each parameter has its kind at 8.
        unsafe {
            let (count, parameters) = (*game.global::<u16>(place + 0x22), *game.global::<usize>(place + 0x28));
            Self {
                id,
                name: f4_oracle::game::text(*game.global::<*const u8>(place)),
                needs_subject: *game.global::<u8>(place + 0x20) != 0,
                kinds: (0..usize::from(count)).map(|index| *game.global(parameters + index * 0x10 + 8)).collect(),
                function: *game.global::<usize>(place + 0x40),
            }
        }
    }

    /// The kinds of what it gets in its two parameters. Of three, two share the first number.
    fn parameters(&self) -> impl Iterator<Item = u32> {
        self.kinds.iter().copied().step_by(if self.kinds.len() > 2 { 2 } else { 1 })
    }

    /// What the game says about a parameter, if the first one has this number.
    fn is(&self, game: &Game, question: usize, first: u32, place: u32) -> bool {
        let data = [u64::from(self.id), first.into(), 0];
        // SAFETY: the signature of the functions that say what a parameter is.
        unsafe { game.function::<unsafe extern "win64" fn(*const [u64; 3], u32) -> bool>(question)(&data, place) }
    }

    fn signature(&self, game: &Game, first: u32) -> Signature {
        const IS_REFERENCE: usize = 0x1_4072_dd00;
        const IS_FORM: usize = 0x1_4072_dca0;
        const IS_TEXT: usize = 0x1_4072_de10;
        let kind = |place: usize| {
            let place = if self.kinds.len() > 2 { 2 * place } else { place };
            let kind = *self.kinds.get(place)?;
            let place = place as u32;
            Some(if self.is(game, IS_REFERENCE, first, place) {
                ParameterKind::Reference
            // The game takes a scene for the number of a form, which it corrects for the load order all the same.
            } else if self.is(game, IS_FORM, first, place) || kind == SCENE {
                ParameterKind::Form
            } else if self.is(game, IS_TEXT, first, place) {
                ParameterKind::Text
            } else {
                ParameterKind::Number
            })
        };
        Signature { needs_subject: self.needs_subject, parameters: [kind(0), kind(1)] }
    }
}

/// The functions that are ours, as the game has them.
fn entries(game: &Game) -> Vec<Entry> {
    let ours = (0..ENTRIES).filter(|&id| function::<Place>(id).is_some());
    ours.map(|id| Entry::read(game, id)).collect()
}

/// A condition that asks a function with these numbers.
fn condition(function: u16, first: u32) -> Condition {
    Condition {
        comparison: Comparison::Equal,
        value: Value::Number(0.0),
        or_next: false,
        function,
        parameters: [InPlugin { number: first, ..InPlugin::default() }, InPlugin::default()],
        parameters_are: ParametersAre::Themselves,
        subject: Subject::Itself,
        reference: None,
        subject_data: 0,
        link_keyword: None,
        has_flag_16: false,
        has_old_actor_values: false,
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn functions_want_to_know_the_same() {
    let game = made_up_game();
    let entries = entries(&game);
    assert_eq!(entries.len(), OURS);
    for entry in &entries {
        assert_ne!(entry.function, 0, "{entry:?} is not for conditions");
        assert_eq!(function::<Place>(entry.id).unwrap().name, entry.name, "{entry:?}");
        for first in 0..if entry.id == GET_VATS_VALUE { 30 } else { 1 } {
            let ours = signature::<Place>(&condition(entry.id, first));
            assert_eq!(ours, Some(entry.signature(&game, first)), "{first} {entry:?}");
        }
    }
}

/// Every function for conditions is asked about people or about the world, and none in both.
#[test]
#[ignore = "needs the game's executable"]
fn no_function_is_missing() {
    use f4_gameplay::conditions::people;

    use crate::conditions_people::world::World;

    let game = made_up_game();
    for id in 0..ENTRIES {
        // SAFETY: the place is in the table.
        let has_function = unsafe { *game.global::<usize>(TABLE + usize::from(id) * ENTRY_SIZE + 0x40) != 0 };
        let found = [people::function::<World>(id).is_some(), function::<Place>(id).is_some()];
        assert_eq!(found.into_iter().filter(|&is_there| is_there).count(), usize::from(has_function), "{id}");
    }
}

/// A parameter for both sides.
#[derive(Clone, Copy, Debug)]
struct Parameter {
    theirs: usize,
    ours: Argued,
}

impl Parameter {
    const NOTHING: Self = Self { theirs: 0, ours: Argued::Nothing };

    fn number(number: u32) -> Self {
        Self { theirs: number as usize, ours: Argued::Number(number) }
    }

    fn form(number: u32) -> Self {
        Self { theirs: address(number), ours: Argued::Form(number) }
    }

    fn text(number: u32) -> Self {
        Self { theirs: scripts::text(number), ours: Argued::Text(TEXTS[number as usize]) }
    }
}

/// An argument with a number in place of a key.
#[derive(Clone, Copy, Debug)]
enum Argued {
    Nothing,
    Reference(u32),
    Form(u32),
    Text(&'static str),
    Number(u32),
}

/// A form of one of these types, or sometimes nothing.
fn any_form(random: &mut Random, kinds: &[u8]) -> Parameter {
    let kind = kinds[random.below(kinds.len() as u32) as usize];
    let number = facts::numbered(kind, random.below(3));
    if random.below(8) == 0 { Parameter::NOTHING } else { Parameter::form(number) }
}

/// Any parameter of a kind that the game knows by this number.
fn parameter(random: &mut Random, kind: u32) -> Parameter {
    let objects = [&kinds::OBJECTS[..], &[kinds::PERSON; 6]].concat();
    match kind {
        // Something in the world, and somebody.
        4 | 6 => {
            let wanted = |&number: &u32| kind == 4 || facts::is_actor(number);
            let all: Vec<_> = references().filter(wanted).collect();
            let number = all[random.below(all.len() as u32) as usize];
            if random.below(8) == 0 {
                Parameter::NOTHING
            } else {
                Parameter { theirs: address(number), ours: Argued::Reference(number) }
            }
        }
        0 | 83 if random.below(9) == 0 => Parameter::NOTHING,
        // A variable of a graph, and one of a script.
        0 | 74 => Parameter::text(random.below(3) + scripts::FIRST_VARIABLE),
        83 => Parameter::text(random.below(5)),
        5 => any_form(random, &[kinds::ACTOR_VALUE]),
        9 => any_form(random, &[kinds::CELL]),
        14 => any_form(random, &[kinds::QUEST]),
        17 => any_form(random, &[kinds::FACTION]),
        19 => any_form(random, &[kinds::GLOBAL]),
        21 => any_form(random, &objects),
        27 => any_form(random, &[kinds::WORLDSPACE, kinds::LIST]),
        33 => any_form(random, &[kinds::WEATHER, kinds::LIST]),
        35 => any_form(random, &[kinds::PERSON, kinds::FACTION]),
        37 => any_form(random, &[kinds::LIST]),
        49 => any_form(random, &[kinds::VOICE, kinds::LIST]),
        50 => any_form(random, &[kinds::ZONE]),
        48 => any_form(random, &[kinds::KEYWORD, kinds::LIST, kinds::PERSON]),
        53 if random.below(6) == 0 => Parameter::form(kinds::CAPS),
        53 => any_form(random, &[&objects[..], &[kinds::LIST; 9]].concat()),
        // An item that is in the world, or a list.
        56 if random.below(2) == 0 => Parameter::form(1 + random.below(10)),
        56 => any_form(random, &[kinds::LIST, kinds::COMPONENT]),
        59 => any_form(random, &[kinds::KEYWORD]),
        60 => any_form(random, &[kinds::ROLE]),
        61 => any_form(random, &[kinds::LOCATION]),
        // The game gets the number of a scene, and looks for it.
        SCENE => match any_form(random, &[kinds::SCENE]) {
            Parameter { ours: Argued::Form(number), .. } => {
                Parameter { theirs: number as usize, ours: Argued::Form(number) }
            }
            nothing => nothing,
        },
        69 => any_form(random, &[kinds::ASSOCIATION]),
        84 => any_form(random, &[kinds::DAMAGE, kinds::DAMAGE, kinds::KEYWORD]),
        86 => any_form(random, &[kinds::KEYWORD, kinds::LIST]),
        // Any number: a part of the body, a place of a byte or a flag.
        1 => Parameter::number([random.below(5), random.below(33), random.below(40) + 28][random.below(3) as usize]),
        // A distance, as a whole number or as the bits of one.
        2 => Parameter::number([random.below(20), random.between(0.0, 200.0).to_bits()][random.below(2) as usize]),
        // An axis, as its letter.
        8 => Parameter::number(u32::from(b'W') + random.below(5)),
        // A stage of a quest, with something above it that does not count.
        23 => Parameter::number(random.below(4) | random.below(2) << 16),
        // A type of objects.
        32 => Parameter::number([116, 3, 4, 13, 12, 22, 2, 54, 15, 33, 1, 0][random.below(12) as usize]),
        // What is asked of an event, and about which part of it.
        46 => Parameter::number(random.below(5) | random.below(3) << 16),
        54 | 58 | 63 | 68 | 70 | 85 => Parameter::number(random.below(6)),
        _ => panic!("a parameter of kind {kind}"),
    }
}

/// The parameters for what V.A.T.S. knows.
fn parameters_for_vats(random: &mut Random) -> [Parameter; 2] {
    let what = random.below(23);
    let second = match what {
        0 => any_form(random, &[kinds::WEAPON]),
        2 => any_form(random, &[&kinds::OBJECTS[..], &[kinds::PERSON; 9]].concat()),
        9 => any_form(random, &[kinds::SPELL]),
        1 | 3 | 10 => any_form(random, &[kinds::LIST]),
        15 => Parameter::number(random.below(12)),
        _ => Parameter::number(random.below(8).wrapping_sub(1)),
    };
    [Parameter::number(what), second]
}

/// Functions that always answer the same, with the answer.
const CONSTANT: [(u16, f32); 8] =
    [(64, 0.0), (225, 0.0), (309, 0.0), (315, 0.0), (437, 0.0), (473, 0.0), (488, 0.0), (520, 0.0)];

#[test]
#[ignore = "needs the game's executable"]
fn answers_about_the_made_up_world_are_the_same() {
    const WORLDS: u32 = 1500;
    const QUESTIONS: usize = 3;
    /// More, as this function is many in one.
    const QUESTIONS_ABOUT_SHOTS: usize = 80;

    let game = made_up_game();
    let entries = entries(&game);
    let mut random = Random::new(11);
    let mut answers = BTreeMap::<u16, BTreeSet<Option<u32>>>::new();
    let mut wrong = BTreeMap::<u16, (usize, String)>::new();
    for number in 0..WORLDS {
        facts::set_world(number);
        let quest = form(key::SCRIPTS, number, 0, kinds::QUEST);
        change_world(&game, number, StageScope { quest, ..StageScope::default() }, &[]);
        stage::fill(&game);
        let mut world = Place::new();
        let mut other_forms = OtherForms::default();
        kinds::damage_types().into_iter().for_each(|form| other_forms.add(FormId(form)));
        let scope = Scope { quest: FormId(quest).link(), other_forms, ..Scope::default() };
        for entry in &entries {
            for _ in 0..if entry.id == GET_VATS_VALUE { QUESTIONS_ABOUT_SHOTS } else { QUESTIONS } {
                let subject = random.below(references().count() as u32 + 1);
                if subject == 0 && entry.needs_subject {
                    continue;
                }
                let mut parameters = [Parameter::NOTHING; 2];
                if entry.id == GET_VATS_VALUE {
                    parameters = parameters_for_vats(&mut random);
                } else {
                    let places = parameters.iter_mut().zip(entry.parameters());
                    places.for_each(|(place, kind)| *place = parameter(&mut random, kind));
                }
                let asked = StageQuestion { subject, quest, parameters: parameters.map(|parameter| parameter.theirs) };
                let theirs = stage::ask(&game, entry.function, asked);
                let question = Question {
                    subject: world.people.key(subject),
                    target: None,
                    arguments: parameters.map(|parameter| match parameter.ours {
                        Argued::Nothing => Argument::Nothing,
                        Argued::Reference(number) => Argument::Reference(world.people.key(number).unwrap()),
                        Argued::Form(number) => Argument::Form(Link::new(FormId(number))),
                        Argued::Text(text) => Argument::Text(text),
                        Argued::Number(number) => Argument::Number(number),
                    }),
                    scope: &scope,
                };
                let ours = function(entry.id).unwrap().ask(&mut world, &question);
                // All that are no numbers count as the same, as they do in conditions, and so do both zeros.
                let bits = |answer: Option<f32>| {
                    answer.map(|answer| if answer.is_nan() { u32::MAX } else { (answer + 0.0).to_bits() })
                };
                if bits(theirs) != bits(ours) {
                    let what =
                        format!("{} about {subject} {parameters:?} in {number}: {ours:?}, not {theirs:?}", entry.name);
                    wrong.entry(entry.id).or_insert((0, what)).0 += 1;
                }
                answers.entry(entry.id).or_default().insert(bits(theirs));
            }
        }
    }
    let report: Vec<_> = wrong.values().map(|(count, what)| format!("{count} times, first {what}")).collect();
    assert!(report.is_empty(), "{} functions differ:\n{}", report.len(), report.join("\n"));
    for (id, answers) in &answers {
        match CONSTANT.iter().find(|(constant, _)| constant == id) {
            Some((_, answer)) => assert_eq!(*answers, BTreeSet::from([Some(answer.to_bits())]), "{id}"),
            None => assert!(answers.len() > 1, "{id} always has the same answer: {answers:?}"),
        }
    }
}

/// The game keeps what somebody is one of, and their voice, and answers from that as long as it is asked about the same
/// one. Ours looks each time.
#[test]
#[ignore = "needs the game's executable"]
fn who_changes_is_somebody_else_at_once() {
    /// `GetIsID` and `GetIsVoiceType`, the types of forms that they ask for, and what somebody is now.
    const CASES: [(u16, u8, usize); 2] = [(72, kinds::PERSON, key::CHOSEN_FROM), (426, kinds::VOICE, key::VOICE)];
    const SOMEBODY: u32 = 2;
    /// The game does not keep it for who is never saved.
    const IS_TEMPORARY: u32 = 1 << 14;

    let game = made_up_game();
    for (id, kind, fact) in CASES {
        let entry = Entry::read(&game, id);
        let asked_for = facts::numbered(kind, 0);
        let is_one = |number| {
            facts::set_world(number);
            form(fact, SOMEBODY, 0, kind) == asked_for
        };
        let is_kept = |number| {
            facts::set_world(number);
            facts::bits(key::FLAGS, SOMEBODY, 0) & IS_TEMPORARY == 0
        };
        // Who was chosen from nothing is what their base is, which is left out here.
        let is_other = |number| !is_one(number) && form(fact, SOMEBODY, 0, kind) != 0;
        let before = (0..).find(|&number| is_other(number) && is_kept(number)).unwrap();
        let after = (0..).find(|&number| is_one(number) && is_kept(number)).unwrap();

        let asked = StageQuestion { subject: SOMEBODY, quest: 0, parameters: [address(asked_for), 0] };
        let mut answers = Vec::new();
        for number in [before, after] {
            change_world(&game, number, StageScope::default(), &[]);
            stage::fill(&game);
            let theirs = if number == before {
                stage::ask(&game, entry.function, asked)
            } else {
                stage::ask_again(&game, entry.function, asked)
            };
            let mut world = Place::new();
            let question = Question {
                subject: world.people.key(SOMEBODY),
                target: None,
                arguments: [Argument::Form(Link::new(FormId(asked_for))), Argument::Nothing],
                scope: &Scope::default(),
            };
            answers.push((theirs, function(id).unwrap().ask(&mut world, &question)));
        }
        assert_eq!(answers, [(Some(0.0), Some(0.0)), (Some(0.0), Some(1.0))], "{}", entry.name);
    }
}

/// The numbers of types of objects are those that the game's own factories have.
#[test]
#[ignore = "needs the game's executable"]
fn types_of_objects_have_the_same_numbers() {
    const GET_IS_OBJECT_TYPE: u16 = 432;
    const FACTORY: usize = 0x1_4015_1b70;
    /// The place of the method that says the number.
    const NUMBER: usize = 0x28;
    /// Where the game has the names of all types.
    const NAMES: usize = 0x1_436d_67d8;
    const NAME_SIZE: usize = 0x18;
    const TYPES: u8 = 0x9f;

    let game = made_up_game();
    let mut world = Place::new();
    let subject = world.people.key(1);
    let mut listed = 0;
    for kind in 0..TYPES {
        // SAFETY: the signatures of the function that finds a factory, and of its method. All types have a name.
        let (number, tag) = unsafe {
            let factory = game.function::<unsafe extern "win64" fn(u8) -> usize>(FACTORY)(kind);
            if factory == 0 {
                continue;
            }
            let method = stage::read::<usize>(stage::read(factory, 0), NUMBER);
            let number = game.function::<unsafe extern "win64" fn(usize) -> u32>(method)(factory);
            (number, **game.global::<*const [u8; 4]>(NAMES + usize::from(kind) * NAME_SIZE))
        };
        world.only_type = Some(Tag(tag));
        let scope = Scope::default();
        let ours: Vec<_> = (0..200)
            .filter(|&asked| {
                let arguments = [Argument::Number(asked), Argument::Nothing];
                let question = Question { subject, target: None, arguments, scope: &scope };
                function(GET_IS_OBJECT_TYPE).unwrap().ask(&mut world, &question) == Some(1.0)
            })
            .collect();
        // Ours only knows what can be in the world.
        assert!(ours.is_empty() || ours == [number], "{ours:?}, not {number} for {:?}", Tag(tag));
        listed += ours.len();
    }
    assert_eq!(listed, 36);
}
