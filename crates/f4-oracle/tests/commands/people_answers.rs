//! Lets both sides carry out the same commands.

use std::collections::{BTreeMap, BTreeSet};

use f4_core::random::Random;
use f4_gameplay::{commands::answers::answer, conditions::people::function};
use f4_script::console::Argument;

use super::{
    asking::{self, Asked, BROKEN, Typed, bits},
    knowledge::{Asking, pressed_button},
    own,
};
use crate::conditions_people::{
    facts::{self, kind, references},
    stage::{self, StageQuestion, StageScope, address, change_world, made_up_game},
    world::World,
};

/// Any argument for a parameter of this kind.
fn argument(random: &mut Random, kind: u32) -> Typed {
    /// How often there is nothing in place of somebody or something.
    const NOTHING: u32 = 8;

    let mut form = |kinds: &[u8]| {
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
        42 => form(&[own::MODIFIER]),
        51 => form(&[kind::IDLE]),
        53 => form(&[kind::WEAPON, kind::LIST]),
        55 => form(&[kind::SLOT]),
        59 => form(&[kind::KEYWORD]),
        60 => form(&[kind::ROLE]),
        61 => form(&[kind::LOCATION]),
        78 => form(&[kind::SPELL, kind::EFFECT]),
        79 => form(&[kind::REGION]),
        0 => Typed::text(["NPC_", "WEAP", "TACT", "npc_", "FURN", "SPEL"][random.below(6) as usize]),
        1 => Typed::whole(random.integer_between(-1, 5)),
        10 => Typed::whole(random.integer_between(0, 2)),
        18 | 63 | 68 => Typed::whole(random.integer_between(0, 5)),
        // Degrees, and values that angles can have.
        2 if random.below(2) == 0 => Typed::number(random.between(-1.5, 1.5)),
        2 => Typed::number(random.between(-400.0, 400.0)),
        8 => Typed::axis(random),
        28 => Typed::whole(random.integer_between(0, 6)),
        41 => Typed::whole(random.integer_between(0, 1000)),
        71 | 72 | 76 => Typed::byte(random.below(6) as u8),
        // Sides of furniture, which the game has 16 bits higher than the console.
        87 => {
            let sides = random.integer_between(0, 0x1f);
            Typed { theirs: (sides << 16).to_le_bytes().to_vec(), ours: Argument::Whole(sides) }
        }
        _ => panic!("a parameter of kind {kind}"),
    }
}

/// Commands that read behind the end of something, or what is left in memory, if one types a `0` in place of a form.
/// Nobody can type an idle.
const CRASHING: [&str; 4] =
    ["GetObjectiveFailed", "GetObjectiveCompleted", "GetObjectiveDisplayed", "IsLastIdlePlayed"];

/// The kind of a parameter. One command may be asked about any reference, but takes each for an actor.
fn kind_for(command: &str, kind: u32) -> u32 {
    if command == "GetInSharedCrimeFaction" { 6 } else { kind }
}

/// Commands about settings, which are not in the made-up world.
const SETTINGS: [&str; 2] = ["GetGameSetting", "GetINISetting"];

/// How many commands are compared here: those of 250 questions about people without the two that always fail in the
/// game, and the others.
const COMMANDS: usize = 262;

/// Commands that always give the same. Some are questions that do. The others need the quest or the package of a
/// condition, which a line has not, or ask about sides of furniture that the made-up world has lower.
const CONSTANT: [&str; 14] = [
    "GetAliasedRef",
    "GetContainer",
    "GetIgnoreCrime",
    "GetLocationAliasRefTypeDeadCount",
    "GetNumericPackageData",
    "GetWithinPackageLocation",
    "GetXPForNextLevel",
    "IsActorUsingATorch",
    "IsFurnitureEntryType",
    "IsFurnitureExitType",
    "IsHorseStolen",
    "IsIdlePlaying",
    "IsNullPackageData",
    "IsWindowsPC",
];

#[test]
#[ignore = "needs the game's executable"]
fn commands_about_people_answer_the_same() {
    const WORLDS: u32 = 700;
    const QUESTIONS: usize = 3;

    let mut game = made_up_game();
    asking::replace_reader(&mut game);
    own::prepare(&mut game);
    let is_here = |asked: &Asked| match asked.function().filter(|_| asked.condition != 0) {
        Some(id) => function::<World>(id).is_some(),
        None => !SETTINGS.contains(&&*asked.command.name),
    };
    let commands: Vec<_> = asking::all(&game).into_iter().filter(is_here).collect();
    let mut world = Asking { world: World::new(), type_of: own::type_of_base, base_of: stage::base_of, pressed: None };
    let mut random = Random::new(23);
    let mut answers = BTreeMap::<&str, BTreeSet<Option<u32>>>::new();
    let mut wrong = BTreeMap::<&str, (usize, String)>::new();
    for number in 0..WORLDS {
        change_world(&game, number, StageScope::default(), &[]);
        own::fill(&game);
        world.pressed = pressed_button();
        for asked in &commands {
            let name = &*asked.command.name;
            for _ in 0..QUESTIONS {
                let about = random.below(references().count() as u32 + 1);
                if about == 0 && asked.command.needs_reference {
                    continue;
                }
                let given = asked.arguments(&mut random, |random, kind| argument(random, kind_for(name, kind)));
                if CRASHING.contains(&name) && given.iter().any(|typed| typed.ours == Argument::Nothing) {
                    continue;
                }
                let theirs = if BROKEN.contains(&name) {
                    let parameters = asking::parameters(&given);
                    stage::ask(&game, asked.condition, StageQuestion { subject: about, parameters })
                } else {
                    let carry_out = || asked.carry_out(&game, address(about), &given);
                    if name == "IsAnimPlaying" { own::with_own_models(carry_out) } else { carry_out() }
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
