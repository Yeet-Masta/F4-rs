//! Asks both sides the same.

use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
};

use f4_ai::{
    conditions::{Argument, ParameterKind, Question, Scope, Signature},
    packages::inputs::{Inputs, Value},
};
use f4_core::random::Random;
use f4_forms::{FormId, Link, package::PackagePlace};
use f4_gameplay::conditions::people::function;
use f4_oracle::game::Game;

use super::{
    facts::{self, form, kind, references},
    stage::{self, StageInput, StageQuestion, StageScope, address, change_world, made_up_game},
    world::World,
};

/// The game's table of functions for scripts and conditions.
const TABLE: usize = 0x1_436f_6dd0;
const ENTRY_SIZE: usize = 0x50;
const ENTRIES: u16 = 818;

/// The numbers of two kinds of parameters: any reference, and an actor.
const REFERENCE: u32 = 4;
const ACTOR: u32 = 6;

/// How many of them are about people.
const OURS: usize = 250;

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

    /// The kinds of what it gets in its two parameters.
    fn parameters(&self) -> impl Iterator<Item = u32> {
        /// `GetInSharedCrimeFaction` may be asked about any reference, but takes each for an actor.
        const TAKES_ACTORS: u16 = 652;
        // Of three parameters or more, two share the first number.
        let step = if self.kinds.len() > 2 { 2 } else { 1 };
        let kinds = self.kinds.iter().step_by(step);
        kinds.map(|&kind| if self.id == TAKES_ACTORS { ACTOR } else { kind })
    }

    /// What the game says about a parameter.
    fn is(&self, game: &Game, question: usize, place: u32) -> bool {
        let data = [u64::from(self.id), 0, 0];
        // SAFETY: the signature of the functions that say what a parameter is.
        unsafe { game.function::<unsafe extern "win64" fn(*const [u64; 3], u32) -> bool>(question)(&data, place) }
    }

    fn signature(&self, game: &Game) -> Signature {
        const IS_REFERENCE: usize = 0x1_4072_dd00;
        const IS_FORM: usize = 0x1_4072_dca0;
        const IS_TEXT: usize = 0x1_4072_de10;
        let kind = |place: usize| {
            // Of three parameters or more, the first two are in the first number.
            let place = if self.kinds.len() > 2 { 2 * place } else { place };
            self.kinds.get(place)?;
            let place = place as u32;
            Some(if self.is(game, IS_REFERENCE, place) {
                ParameterKind::Reference
            } else if self.is(game, IS_FORM, place) {
                ParameterKind::Form
            } else if self.is(game, IS_TEXT, place) {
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
    let ours = (0..ENTRIES).filter(|&id| function::<World>(id).is_some());
    ours.map(|id| Entry::read(game, id)).collect()
}

#[test]
#[ignore = "needs the game's executable"]
fn functions_want_to_know_the_same() {
    let game = made_up_game();
    let entries = entries(&game);
    assert_eq!(entries.len(), OURS);
    for entry in &entries {
        let ours = function::<World>(entry.id).unwrap();
        assert_ne!(entry.function, 0, "{entry:?} is not for conditions");
        assert_eq!((ours.name, ours.signature), (&*entry.name, entry.signature(&game)), "{entry:?}");
    }
}

/// A parameter for both sides.
#[derive(Clone, Copy, Debug)]
struct Parameter {
    theirs: usize,
    ours: Argued,
}

/// An argument with a number in place of a key.
#[derive(Clone, Copy, Debug)]
enum Argued {
    Nothing,
    Reference(u32),
    Form(u32),
    Number(u32),
}

/// Any parameter of a kind that the game knows by this number.
fn parameter(random: &mut Random, kind: u32) -> Parameter {
    /// How often there is nothing in place of somebody or something.
    const NOTHING: u32 = 8;

    let mut form = |kinds: &[u8]| {
        let kind = kinds[random.below(kinds.len() as u32) as usize];
        let number = facts::numbered(kind, random.below(3));
        if random.below(NOTHING) == 0 {
            Parameter { theirs: 0, ours: Argued::Nothing }
        } else {
            Parameter { theirs: address(number), ours: Argued::Form(number) }
        }
    };
    let number = |number: u32| Parameter { theirs: number as usize, ours: Argued::Number(number) };
    match kind {
        // Something in the world, and somebody.
        REFERENCE | ACTOR => {
            let wanted = |&number: &u32| kind == REFERENCE || facts::is_actor(number);
            let all: Vec<_> = references().filter(wanted).collect();
            let number = all[random.below(all.len() as u32) as usize];
            if random.below(NOTHING) == 0 {
                Parameter { theirs: 0, ours: Argued::Nothing }
            } else {
                Parameter { theirs: address(number), ours: Argued::Reference(number) }
            }
        }
        5 => form(&[kind::ACTOR_VALUE]),
        7 | 11 => form(&[kind::SPELL]),
        14 => form(&[kind::QUEST]),
        15 => form(&[kind::RACE]),
        16 => form(&[kind::CLASS]),
        17 => form(&[kind::FACTION]),
        20 => form(&[kind::FURNITURE, kind::TERMINAL, kind::LIST]),
        25 => form(&[kind::PERSON]),
        29 => form(&[kind::PACKAGE]),
        31 => form(&[kind::EFFECT]),
        37 => form(&[kind::LIST]),
        39 => form(&[kind::PERK]),
        51 => form(&[kind::IDLE]),
        53 => form(&[kind::WEAPON, kind::LIST]),
        55 => form(&[kind::SLOT]),
        59 => form(&[kind::KEYWORD]),
        60 => form(&[kind::ROLE]),
        61 => form(&[kind::LOCATION]),
        78 => form(&[kind::SPELL, kind::EFFECT]),
        79 => form(&[kind::REGION]),
        // Any number, a sex, an alias, a source of spells.
        1 | 18 | 63 | 68 => number(random.below(6)),
        2 => number(random.between(0.0, 200.0).to_bits()),
        // An axis, as its letter.
        8 => number(u32::from(b'W') + random.below(5)),
        28 => number(random.below(10).wrapping_sub(1)),
        41 => number(random.below(1000)),
        // An input of a package. Only the lowest byte counts.
        71 | 72 | 76 => number(random.below(6) | (random.below(2) << 8)),
        // A speed and a direction. For those that it does not know, the game compares with what is left in its memory.
        81 | 82 => {
            // Those that the made-up people have come more often.
            let [speeds, directions] = if random.below(4) == 0 { [3, 4] } else { [2, 2] };
            number((random.below(speeds) << 16) | random.below(directions))
        }
        87 => number(random.below(0x20)),
        _ => panic!("a parameter of kind {kind}"),
    }
}

/// Inputs of a package, as both sides have them.
fn inputs(random: &mut Random) -> (Vec<(u8, StageInput)>, Inputs) {
    let theirs: Vec<_> = (0..4)
        .map(|number| {
            let value = match random.below(4) {
                0 => StageInput::Bool(random.below(2) == 0),
                1 => StageInput::Int(random.integer_between(-100, 100)),
                2 => StageInput::Float(random.between(-9.0, 9.0)),
                _ => StageInput::Place,
            };
            (number, value)
        })
        .collect();
    let mut ours = Inputs::default();
    for &(number, value) in &theirs {
        let value = match value {
            StageInput::Bool(value) => Value::Bool(value),
            StageInput::Int(value) => Value::Int(value),
            StageInput::Float(value) => Value::Float(value),
            StageInput::Place => Value::Place(PackagePlace::default()),
        };
        ours.set(number, value);
    }
    (theirs, ours)
}

/// Functions that always answer the same, with the answer.
const CONSTANT: [(u16, f32); 7] = [(112, 0.0), (192, 0.0), (229, 0.0), (282, 0.0), (306, 0.0), (521, 1.0), (530, 0.0)];

#[test]
#[ignore = "needs the game's executable"]
fn answers_about_made_up_people_are_the_same() {
    const WORLDS: u32 = 1200;
    const QUESTIONS: usize = 2;

    let game = made_up_game();
    let entries = entries(&game);
    let mut world = World::new();
    let mut random = Random::new(7);
    let mut answers = BTreeMap::<u16, BTreeSet<Option<u32>>>::new();
    let mut wrong = BTreeMap::<u16, (usize, String)>::new();
    for number in 0..WORLDS {
        let scope = StageScope {
            quest: form(1, number, 0, kind::QUEST),
            actor: if random.below(2) == 0 { facts::actor(2, number, 0) } else { 0 },
            has_inputs: random.below(6) != 0,
        };
        let (their_inputs, our_inputs) = inputs(&mut random);
        change_world(&game, number, scope, &their_inputs);
        let our_scope = Scope {
            quest: FormId(scope.quest).link(),
            inputs: scope.has_inputs.then_some(Cow::Borrowed(&our_inputs)),
            actor: world.actor_key(scope.actor),
            ..Scope::default()
        };
        for entry in &entries {
            for _ in 0..QUESTIONS {
                let subject = random.below(facts::references().count() as u32 + 1);
                if subject == 0 && entry.needs_subject {
                    continue;
                }
                let mut parameters = [Parameter { theirs: 0, ours: Argued::Nothing }; 2];
                parameters
                    .iter_mut()
                    .zip(entry.parameters())
                    .for_each(|(place, kind)| *place = parameter(&mut random, kind));
                let theirs = stage::ask(
                    &game,
                    entry.function,
                    StageQuestion { subject, parameters: parameters.map(|parameter| parameter.theirs) },
                );
                let question = Question {
                    subject: world.key(subject),
                    target: None,
                    arguments: parameters.map(|parameter| match parameter.ours {
                        Argued::Nothing => Argument::Nothing,
                        Argued::Reference(number) => Argument::Reference(world.key(number).unwrap()),
                        Argued::Form(number) => Argument::Form(Link::new(FormId(number))),
                        Argued::Number(number) => Argument::Number(number),
                    }),
                    scope: &our_scope,
                };
                let ours = function(entry.id).unwrap().ask(&mut world, &question);
                // All that are no numbers count as the same, as they do in conditions.
                let bits = |answer: Option<f32>| {
                    answer.map(|answer| if answer.is_nan() { u32::MAX } else { answer.to_bits() })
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

/// The game keeps the last answer about a faction, and gives it again if it is asked the same, whatever has changed.
/// Ours looks each time.
#[test]
#[ignore = "needs the game's executable"]
fn who_joins_a_faction_is_in_it_at_once() {
    const GET_IN_FACTION: u16 = 71;
    const SOMEBODY: u32 = 2;
    const FACTION: u32 = facts::numbered(kind::FACTION, 0);

    let game = made_up_game();
    let entry = Entry::read(&game, GET_IN_FACTION);
    let mut world = World::new();
    let is_in = |number| {
        facts::set_world(number);
        facts::whether(super::keys::IS_IN_FACTION, SOMEBODY, FACTION)
    };
    let [outside, inside] = [false, true].map(|wanted| (0..).find(|&number| is_in(number) == wanted).unwrap());

    let question = StageQuestion { subject: SOMEBODY, parameters: [address(FACTION), 0] };
    let mut answers = Vec::new();
    for number in [outside, inside] {
        change_world(&game, number, StageScope::default(), &[]);
        let theirs = if number == outside {
            stage::ask(&game, entry.function, question)
        } else {
            stage::ask_again(&game, entry.function, question)
        };
        let ours = Question {
            subject: world.key(SOMEBODY),
            target: None,
            arguments: [Argument::Form(Link::new(FormId(FACTION))), Argument::Nothing],
            scope: &Scope::default(),
        };
        answers.push((theirs, function(GET_IN_FACTION).unwrap().ask(&mut world, &ours)));
    }
    assert_eq!(answers, [(Some(0.0), Some(0.0)), (Some(0.0), Some(1.0))]);
}
