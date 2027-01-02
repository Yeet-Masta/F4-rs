//! What the HUD says about what one looks at, and what the buttons for it do.

use std::collections::{BTreeMap, HashMap};

use f4_core::{name::Name, random::Random};
use f4_oracle::game::{game, text};
use f4_platform::input::{
    buttons::{Button, Device},
    controls::Context,
    event::Press,
};
use f4_ui::hud::{
    crosshair::{Aim, IsCrime},
    rollover::{
        Finder, InReach, Told,
        command::{Command, Words},
    },
};

use super::{
    cases, one_of,
    sights::{Case, Said, Scene, stand_ins, take_chosen, take_keys},
    world::{Address, call, get, memory, name, set},
};

/// The crosshair with a number of the game. They begin with 1.
fn aim_of(number: u32) -> Aim {
    match number {
        1 => Aim::Holstered,
        2 => Aim::Melee,
        3 => Aim::Fists,
        4 => Aim::Gun,
        5 => Aim::Sights,
        6 => Aim::Scope,
        7 => Aim::Command,
        8 => Aim::Activate,
        _ => panic!("no crosshair has the number {number}"),
    }
}

fn said_here(finder: &Finder) -> Option<Said> {
    let prompt = finder.prompt.get()?;
    Some(Said {
        texts: [&prompt.name, &prompt.button, &prompt.second_button].map(ToString::to_string),
        flags: [
            prompt.is_enabled,
            prompt.is_second_enabled,
            prompt.is_holotape,
            prompt.is_legendary,
            prompt.is_tagged,
        ],
    })
}

/// The game keeps names without their case, so the spelling that came first counts.
fn without_case(said: Option<Said>) -> Option<Said> {
    said.map(|said| Said { texts: said.texts.map(|text| text.to_ascii_lowercase()), ..said })
}

/// The original writes this in front of the name if there are no words for a command.
fn lacks_words(case: &Case, theirs: &Said) -> bool {
    let has_words = !matches!(case.player.command, None | Some(Command::Release));
    !has_words && theirs.texts[1].starts_with("(null) ")
}

/// Which kinds of answers came up, to see that the cases are about something.
fn note(case: &Case, finder: &Finder, seen: &mut BTreeMap<&'static str, u32>) {
    let Some(prompt) = finder.prompt.get() else {
        *seen.entry("nothing").or_default() += 1;
        return;
    };
    let words = Words::default();
    let sight = case.sight(&words);
    let what = if sight.buttons.is_some() && !case.player.is_carrying && prompt.button != "" {
        "choices"
    } else if prompt.name == "WATER" {
        "water"
    } else if prompt.button.is_empty() && case.door.is_some() {
        "door"
    } else if finder.aim.get() == Some(&Aim::Command) {
        "command"
    } else {
        "use"
    };
    *seen.entry(what).or_default() += 1;
    for (name, is) in [
        ("second button", !prompt.second_button.is_empty()),
        ("tape", prompt.is_holotape),
        ("legendary", prompt.is_legendary),
        ("no name", prompt.name.is_empty()),
        ("no crime with a mine", prompt.button == "Disarm" && finder.is_crime.get() == Some(&IsCrime(false))),
        ("a pocket", prompt.button.eq_ignore_ascii_case("pickpocket")),
    ] {
        *seen.entry(name).or_default() += u32::from(is);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_is_said() {
    let mut game = game();
    let _stand_ins = stand_ins(&mut game);
    let mut scene = Scene::new();
    let words = Words::default();
    let random = &mut Random::new(13);
    let mut finder = Finder::default();
    let mut seen = BTreeMap::new();
    let (mut without_words, mut chosen) = (0, 0);
    for round in 0..cases(60_000) {
        let case = scene.some(random);
        // `HUDRolloverModel::DoUpdateActivatePrompt`
        call!(0x1_40ab_6bc0, (Address), scene.model);
        let told = finder.look(&case.sight(&words));

        let (ours, mut theirs) = (without_case(said_here(&finder)), without_case(scene.said()));
        if let Some(said) = theirs.as_mut().filter(|said| lacks_words(&case, said)) {
            said.texts[1].clear();
            without_words += 1;
        }
        assert_eq!(ours, theirs, "{round}: {case:#?}");
        let (in_reach, is_crime, aim) = scene.others();
        assert_eq!(finder.in_reach.get().map(|InReach(thing)| *thing), in_reach, "{round}: {case:#?}");
        assert_eq!(finder.is_crime.get().map(|IsCrime(is)| *is), is_crime, "{round}: {case:#?}");
        assert_eq!(finder.aim.get(), Some(&aim_of(aim)), "{round}: {case:#?}");
        let told: Vec<_> = told
            .into_iter()
            .map(|told| match told {
                Told::AddKeys(context) => (context as u32, true),
                Told::RemoveKeys(context) => (context as u32, false),
            })
            .collect();
        assert_eq!(told, take_keys(), "{round}: {case:#?}");
        note(&case, &finder, &mut seen);

        for _ in 0..random.below(8) {
            chosen += u32::from(press(&scene, &mut finder, random));
        }
    }
    println!("{seen:?}, {without_words} without words, {chosen} chosen");
    assert!(seen.len() == 12 && seen.values().all(|count| *count > 50), "{seen:?}");
    assert!(without_words > 0 && chosen > 1000);
}

/// Gives the same button to both, and says whether that chose something.
fn press(scene: &Scene, finder: &mut Finder, random: &mut Random) -> bool {
    let action = one_of(&["SpecialActivate", "SpecialActivate", "SecondaryActivate", "Activate"], random);
    let (value, held) = one_of(&[(1.0, 0.0), (1.0, 0.2), (0.0, 0.3), (0.0, 0.0), (0.0, -1.0), (0.5, 0.0)], random);
    let (event, _) = button_event(action, value, held);
    // Both functions belong to the third of the parts that the model begins with.
    let user = scene.model.wrapping_byte_add(0x10);
    if call!(0x1_40ab_8390, (Address, Address) -> bool, user, event) {
        call!(0x1_40ab_8470, (Address, Address), user, event);
    }
    let press = Press { device: Device::Gamepad, button: Button(0), value, held };
    let ours = finder.press(Name::new(action), &press);
    let theirs = take_chosen();
    assert_eq!(ours.map(|choice| choice as u32).into_iter().collect::<Vec<_>>(), theirs, "{action} {value} {held}");
    ours.is_some()
}

/// A `ButtonEvent` of the game, and the word in it.
pub fn button_event(action: &str, value: f32, held: f32) -> (Address, Address) {
    extern "win64" fn word_of(event: Address) -> Address {
        get(event, 0x60)
    }
    let (event, table, word) = (memory(0x80), memory(0x20), memory(0x10));
    set(table, 0x10, word_of as *const std::ffi::c_void);
    set(event, 0, table);
    set(word, 0, name(action));
    set(event, 0x60, word);
    set(event, 0x38, [value, held]);
    (event, word)
}

#[test]
#[ignore = "needs the game's executable"]
fn words_are_those_of_the_game() {
    /// The variables of the game, and the table of functions with which a setting of this kind begins.
    const VARIABLES: std::ops::Range<usize> = 0x1_436c_b000..0x1_4673_7000;
    const SETTING: usize = 0x1_42c4_a918;
    let game = game();
    let mut words = HashMap::new();
    for address in VARIABLES.step_by(8) {
        // SAFETY: the variables can be read, and what begins with the table is a setting: its value and name come next.
        unsafe {
            if *game.global::<usize>(address) == SETTING {
                let name = text(*game.global(address + 16));
                if name.starts_with('s') {
                    words.insert(name, text(*game.global(address + 8)));
                }
            }
        }
    }
    for [setting, default] in Words::SETTINGS {
        assert_eq!(words.get(*setting).map(String::as_str), Some(*default), "{setting}");
    }
}

/// The numbers of the contexts that are used here are those that the game knows them by.
#[test]
fn contexts_have_their_numbers() {
    let numbers = [Context::QuickContainer, Context::SpecialActivate, Context::SecondActivate, Context::QuickContainerPerk];
    assert_eq!(numbers.map(|context| context as u32), [0x19, 0x1a, 0x1b, 0x1c]);
}
