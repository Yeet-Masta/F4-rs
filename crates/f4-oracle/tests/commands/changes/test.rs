//! Carries out every command that changes people on both sides.

use std::{collections::BTreeMap, env, iter};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::FormId;
use f4_gameplay::commands::people::change;
use f4_oracle::game::game;
use f4_script::console::{Argument, Found, Group};

use super::{
    memory::{self, address, more},
    notes::{self, Notes},
    ours::{Ours, TAGS},
    stand_ins,
};
use crate::{
    commands::asking::{self, Asked, Typed, bits},
    facts::{self, kind},
};

/// Commands that are not written yet: what they need is too much for a deed, and is the work of other slices.
const NOT_WRITTEN: [&str; 20] = [
    "Say",
    "SayTo",
    "SexChange",
    "PlaceLeveledActorAtMe",
    "ShowInventory",
    "SetVoiceType",
    "ToggleGodMode",
    "ToggleMotionDriven",
    "ToggleControlsDriven",
    "SetNPCWeight",
    "ToggleImmortalMode",
    "SetRace",
    "PerformAction",
    "SetInChargen",
    "ChangeAnimArchetype",
    "ChangeAnimFlavor",
    "SetAngryWithPlayer",
    "SetOutfit",
    "DismemberActor",
    "SwitchSkeleton",
];

/// Commands that the game crashes in if they are about nothing. None of them can be typed without a reference.
const NEEDS_SOMETHING: [&str; 8] = [
    "EquipSpell",
    "DualCast",
    "SetCrimeFaction",
    "SetActorsAI",
    "EvaluateSpellConditions",
    "PushActorAway",
    "SetActorFullName",
    "SetVATSTarget",
];

/// Commands that take whatever is left in memory for the quest if one types `0`.
const SETS_OBJECTIVES: [&str; 3] = ["SetObjectiveCompleted", "SetObjectiveDisplayed", "SetObjectiveFailed"];

fn typed(number: u32) -> Typed {
    if number == 0 {
        return Typed::NOTHING;
    }
    let kind = facts::kind_of(number);
    let kind = match kind {
        kind::ACTOR => Tag(*b"ACHR"),
        kind::OBJECT => Tag(*b"REFR"),
        _ => TAGS.iter().find(|(known, _)| *known == kind).map_or(Tag(*b"KYWD"), |(_, tag)| *tag),
    };
    let found = Found { id: FormId(number), kind };
    Typed { theirs: address(number).to_le_bytes().to_vec(), ours: Argument::Form(found) }
}

/// Any argument for a parameter of this kind.
fn argument(random: &mut Random, command: &str, kind: u32) -> Typed {
    /// How often there is nothing in place of somebody or something.
    const NOTHING: u32 = 10;

    let mut form = |kinds: &[u8]| {
        let kind = kinds[random.below(kinds.len() as u32) as usize];
        let number = facts::numbered(kind, random.below(3));
        typed(if random.below(NOTHING) == 0 { 0 } else { number })
    };
    match kind {
        0 => Typed::text(["", "one", "Two", "three", "four", "5", "-6.5"][random.below(7) as usize]),
        1 | 23 => match random.below(8) {
            0 => Typed::whole(random.integer_between(i32::MIN, i32::MAX)),
            1 => Typed::whole([0x1_0000, 0x1_0001, 256, -32768, i32::MAX, i32::MIN][random.below(6) as usize]),
            2..4 => Typed::whole(random.integer_between(0, 3) * 10),
            _ => Typed::whole(random.integer_between(-5, 5)),
        },
        18 | 58 | 68 => Typed::whole(random.integer_between(0, 5)),
        2 => match random.below(3) {
            0 => Typed::number(random.integer_between(-2, 12) as f32),
            1 => Typed::number(random.integer_between(-1000, 1000) as f32 / 64.0),
            _ => Typed::number([0.0, -0.0, 1.0, 0.5, 2.0, 1e9][random.below(6) as usize]),
        },
        3 | 21 | 53 if command == "AddItem" => form(&[kind::WEAPON, more::AMMO, more::LEVELED_ITEMS]),
        3 | 21 | 53 => form(&[kind::WEAPON, more::AMMO]),
        4 | 26 => {
            let count = facts::references().count() as u32;
            typed(random.below(count + 1))
        }
        5 => form(&[kind::ACTOR_VALUE]),
        6 => {
            let count = facts::references().filter(|&number| facts::is_actor(number)).count() as u32;
            typed(random.below(count + 1))
        }
        7 if command.contains("Spell") && !command.starts_with("Add") && !command.starts_with("Remove") => {
            form(&[kind::SPELL, kind::WEAPON])
        }
        7 | 11 => form(&[kind::SPELL]),
        9 => form(&[more::CELL]),
        13 => form(&[more::TOPIC]),
        14 => form(&[kind::QUEST]),
        16 => form(&[kind::CLASS]),
        17 => form(&[kind::FACTION]),
        19 => form(&[more::GLOBAL]),
        25 => form(&[kind::PERSON]),
        29 => form(&[kind::PACKAGE]),
        30 => form(&[more::STYLE]),
        31 => form(&[kind::EFFECT]),
        35 => form(&[kind::FACTION, kind::PERSON]),
        36 => form(&[more::SHADER]),
        39 => form(&[kind::PERK]),
        52 => form(&[more::MESSAGE]),
        62 => form(&[
            kind::WEAPON,
            more::AMMO,
            more::LEVELED_ITEMS,
            more::LEVELED_PEOPLE,
            more::LEVELED_SPELLS,
        ]),
        75 => form(&[more::REFERENCE_EFFECT]),
        other => panic!("{command} has a parameter of the kind {other}"),
    }
}

/// Packages and worn things fit to somebody only now and then. This makes them fit more often.
fn fit(random: &mut Random, command: &str, about: u32, given: &mut [Typed]) {
    if matches!(command, "Wait" | "StopWaiting") && facts::is_actor(about) && random.below(3) != 0 {
        given[0] = typed(stand_ins::package(about, random.below(2)));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn commands_change_people_in_the_same_way() {
    /// So many worlds, in each of which each command is carried out some times.
    const WORLDS: u32 = 1500;
    const TIMES: usize = 3;

    let worlds = env::var("F4_COMMAND_WORLDS").map_or(WORLDS, |worlds| worlds.parse().unwrap());
    let mut game = game();
    asking::replace_reader(&mut game);
    stand_ins::replace(&mut game);
    let commands = asking::in_group(&game, Group::People);
    let compared: Vec<&Asked> =
        commands.iter().filter(|asked| !NOT_WRITTEN.contains(&&*asked.command.name)).collect();
    for name in NOT_WRITTEN {
        assert!(commands.iter().any(|asked| asked.command.name == name), "{name} changes nobody");
    }

    let mut random = Random::new(5);
    // How often each command did something, and failed.
    let mut seen: BTreeMap<&str, [u32; 2]> = BTreeMap::new();
    // The first difference of each command.
    let mut differences: BTreeMap<&str, String> = BTreeMap::new();
    for world in 0..worlds {
        memory::change_world(&game, world);
        for asked in compared.iter().flat_map(|asked| iter::repeat_n(asked, TIMES)) {
            let name = &*asked.command.name;
            let count = facts::references().count() as u32;
            let least = u32::from(NEEDS_SOMETHING.contains(&name));
            let about = least + random.below(count + 1 - least);
            let mut given = asked.arguments(&mut random, |random, kind| argument(random, name, kind));
            fit(&mut random, name, about, &mut given);

            if SETS_OBJECTIVES.contains(&name) && given[0].ours == Argument::Nothing {
                continue;
            }

            let context = || format!("{name} about {about:#x} in the world {world} with {given:?}");
            eprint_before_a_crash(&context);
            // A line has variables too, but none that anybody has given a value.
            let locals = [0_u64; 16];
            let their_value = asked.carry_out_in(&game, locals.as_ptr().expose_provenance(), address(about), &given);
            let ids: Vec<u32> = given.iter().map(|typed| id(&typed.ours)).collect();
            memory::note_fields(name, &ids);
            match name {
                "EnablePlayerControls" => stand_ins::note_controls(true),
                "DisablePlayerControls" => stand_ins::note_controls(false),
                _ => {}
            }
            let theirs = notes::take();

            let arguments: Vec<_> = given.iter().map(|typed| typed.ours.clone()).collect();
            let our_value = change(&mut Ours::default(), &asked.call(about, &arguments)).expect("the world knows all");
            let ours = notes::take();
            if (bits(our_value), &ours) != (bits(their_value), &theirs) {
                let text = || format!("{}\n  ours: {our_value:?} {ours:?}\ntheirs: {their_value:?} {theirs:?}", context());
                differences.entry(name).or_insert_with(text);
            }

            let Notes { deeds, lines } = theirs;
            let [does, fails] = seen.entry(name).or_default();
            *does += u32::from(!deeds.is_empty() || !lines.is_empty());
            *fails += u32::from(their_value.is_none());
            // So that the next command does not see what this one has changed.
            memory::restore(&game, [about].into_iter().chain(ids));
        }
    }
    let all: Vec<_> = differences.into_values().collect();
    assert!(all.is_empty(), "{}", all.join("\n"));

    /// Commands that do nothing in the released game.
    const SILENT: [&str; 5] = [
        "EssentialDeathReload",
        "PreloadMagicEffect",
        "ScriptEffectElapsedSeconds",
        "SetNPCRadio",
        "StartRadioConversation",
    ];
    let idle: Vec<_> = seen.iter().filter(|(_, [does, _])| *does == 0).map(|(name, _)| *name).collect();
    assert_eq!(idle, SILENT, "these never did anything");
    println!("{} commands in {worlds} worlds: {seen:?}", seen.len());
}

fn id(argument: &Argument) -> u32 {
    match argument {
        Argument::Form(form) => form.id.0,
        _ => 0,
    }
}

/// With `F4_COMMAND_TRACE`, says what comes next. A crash in the game's code ends the process without a word about it.
fn eprint_before_a_crash(context: &impl Fn() -> String) {
    if env::var_os("F4_COMMAND_TRACE").is_some() {
        eprintln!("{}", context());
    }
}
