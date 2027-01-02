//! Lets both sides carry out the same commands.

use std::collections::{BTreeMap, BTreeSet};

use f4_core::random::Random;
use f4_gameplay::{commands::answers::answer, conditions::world::function};
use f4_oracle::game::Game;
use f4_script::console::Argument;

use super::{
    asking::{self, Asked, BROKEN, Typed, bits},
    knowledge::Asking,
};
use crate::{
    conditions_people::{
        facts::{self, references},
        stage::{StageScope, address, change_world},
    },
    conditions_world::{
        kinds,
        place::Place,
        scripts::TEXTS,
        stage::{self, StageQuestion, made_up_game},
    },
};

/// Any argument for a parameter of this kind.
fn argument(random: &mut Random, kind: u32) -> Typed {
    /// How often there is nothing in place of somebody or something.
    const NOTHING: u32 = 8;

    let objects = [&kinds::OBJECTS[..], &[kinds::PERSON; 6]].concat();
    let form = |random: &mut Random, kinds: &[u8]| {
        let kind = kinds[random.below(kinds.len() as u32) as usize];
        let number = facts::numbered(kind, random.below(3));
        if random.below(NOTHING) == 0 { Typed::NOTHING } else { Typed::form(address(number), number) }
    };
    match kind {
        4 | 6 => {
            let all: Vec<_> = references().filter(|&number| kind == 4 || facts::is_actor(number)).collect();
            let number = all[random.below(all.len() as u32) as usize];
            if random.below(NOTHING) == 0 { Typed::NOTHING } else { Typed::form(address(number), number) }
        }
        0 => Typed::text(TEXTS[random.below(TEXTS.len() as u32) as usize]),
        5 => form(random, &[kinds::ACTOR_VALUE]),
        9 => form(random, &[kinds::CELL]),
        14 => form(random, &[kinds::QUEST]),
        17 => form(random, &[kinds::FACTION]),
        19 => form(random, &[kinds::GLOBAL]),
        21 => form(random, &objects),
        27 => form(random, &[kinds::WORLDSPACE, kinds::LIST]),
        33 => form(random, &[kinds::WEATHER, kinds::LIST]),
        35 => form(random, &[kinds::PERSON, kinds::FACTION]),
        37 => form(random, &[kinds::LIST]),
        49 => form(random, &[kinds::VOICE, kinds::LIST]),
        50 => form(random, &[kinds::ZONE]),
        53 if random.below(6) == 0 => Typed::form(address(kinds::CAPS), kinds::CAPS),
        53 => form(random, &[&objects[..], &[kinds::LIST; 9]].concat()),
        56 if random.below(2) == 0 => {
            let number = 1 + random.below(10);
            Typed::form(address(number), number)
        }
        56 => form(random, &[kinds::LIST, kinds::COMPONENT]),
        59 => form(random, &[kinds::KEYWORD]),
        60 => form(random, &[kinds::ROLE]),
        61 => form(random, &[kinds::LOCATION]),
        67 => form(random, &[kinds::SCENE]),
        69 => form(random, &[kinds::ASSOCIATION]),
        84 => form(random, &[kinds::DAMAGE, kinds::KEYWORD]),
        86 => form(random, &[kinds::KEYWORD, kinds::LIST]),
        1 => Typed::whole(random.integer_between(0, 40)),
        2 => Typed::number(random.between(0.0, 200.0)),
        8 => Typed::axis(random),
        // A stage of a quest.
        23 => Typed::whole(random.integer_between(0, 4)),
        32 => Typed::byte([116, 3, 4, 13, 12, 22, 2, 54, 15, 33, 1, 0][random.below(12) as usize]),
        46..=48 => Typed::whole(random.integer_between(0, 5)),
        54 | 58 | 63 | 68 | 70 | 85 => Typed::whole(random.integer_between(0, 5)),
        _ => panic!("a parameter of kind {kind}"),
    }
}

/// How many commands are compared here. Of 229 questions about the world, the others have no command any more.
const COMMANDS: usize = 206;

/// Commands that always give the same. Some are questions that do. The others need the quest of a condition, which a line
/// has not.
const CONSTANT: [&str; 18] = [
    "GetConcussed",
    "GetInCurrentLocationAlias",
    "GetIsAliasRef",
    "GetIsAlignment",
    "GetIsCreature",
    "GetIsCreatureType",
    "GetIsEditorLocationAlias",
    "GetKeywordDataForAlias",
    "GetLocationAliasCleared",
    "GetLocationAliasRefTypeAliveCount",
    "GetPersuasionNumber",
    "GetTotalPersuasionNumber",
    "HasSameEditorLocationAsRefAlias",
    "IsInSameCurrentLocationAsRefAlias",
    "IsLocationAliasLoaded",
    "IsPS3",
    "IsXBox",
    "LocationAliasHasKeyword",
];

/// The game keeps what somebody is one of, and their voice, until it is asked about somebody else. This makes it look
/// again.
fn forget_last_answers(game: &Game) {
    const KEPT: [usize; 2] = [0x1_459d_9d00, 0x1_459d_9d10];
    for place in KEPT {
        // SAFETY: both are pointers that the functions only compare.
        unsafe { *game.global::<usize>(place) = 1 };
    }
}

/// Whether the second number of `GetVATSValue` stands for a form. The game takes what was typed for the place of the form
/// in its memory, and crashes.
fn wants_form(given: &[Typed]) -> bool {
    const ABOUT_FORMS: [i32; 6] = [0, 1, 2, 3, 9, 10];
    matches!(given[0].ours, Argument::Whole(what) if ABOUT_FORMS.contains(&what))
}

#[test]
#[ignore = "needs the game's executable"]
fn commands_about_the_world_answer_the_same() {
    const WORLDS: u32 = 700;
    const QUESTIONS: usize = 3;

    let mut game = made_up_game();
    asking::replace_reader(&mut game);
    let is_here = |asked: &Asked| {
        asked.condition != 0 && asked.function().is_some_and(|function_id| function::<Place>(function_id).is_some())
    };
    let commands: Vec<_> = asking::all(&game).into_iter().filter(is_here).collect();
    let mut random = Random::new(29);
    let mut answers = BTreeMap::<&str, BTreeSet<Option<u32>>>::new();
    let mut wrong = BTreeMap::<&str, (usize, String)>::new();
    for number in 0..WORLDS {
        change_world(&game, number, StageScope::default(), &[]);
        stage::fill(&game);
        let mut world = Asking { world: Place::new(), type_of: |_| None, base_of: kinds::base_of, pressed: None };
        for asked in &commands {
            let name = &*asked.command.name;
            for _ in 0..QUESTIONS {
                let about = random.below(references().count() as u32 + 1);
                if about == 0 && asked.command.needs_reference {
                    continue;
                }
                let given = asked.arguments(&mut random, argument);
                if name == "GetVATSValue" && wants_form(&given) {
                    continue;
                }
                let theirs = if BROKEN.contains(&name) {
                    let parameters = asking::parameters(&given);
                    stage::ask(&game, asked.condition, StageQuestion { subject: about, quest: 0, parameters })
                } else {
                    forget_last_answers(&game);
                    asked.carry_out(&game, address(about), &given)
                };
                let typed: Vec<Argument> = given.iter().map(|typed| typed.ours.clone()).collect();
                let ours = answer(&mut world, &asked.call(about, &typed)).map(|answer| answer.value);
                if bits(theirs) != bits(ours) {
                    let what = format!("{name} about {about} {typed:?} in {number}: {ours:?}, not {theirs:?}");
                    wrong.entry(name).or_insert((0, what)).0 += 1;
                }
                answers.entry(name).or_default().insert(bits(theirs));
            }
        }
    }
    let report: Vec<_> = wrong.values().map(|(count, what)| format!("{count} times, first {what}")).collect();
    assert!(report.is_empty(), "{} commands differ:\n{}", report.len(), report.join("\n"));
    assert_eq!(commands.len(), COMMANDS);
    let constant: Vec<_> = answers.iter().filter(|(_, answers)| answers.len() < 2).map(|(name, _)| *name).collect();
    assert_eq!(constant, CONSTANT);
}
