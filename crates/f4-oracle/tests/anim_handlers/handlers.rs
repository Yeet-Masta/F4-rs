//! What each trigger does.

use std::collections::HashMap;

use f4_core::{name::Name, random::Random};
use f4_gameplay::triggers::{Deed, Rules, Trigger};
use f4_oracle::game::{Game, game};

use super::{
    call,
    game_side::{Cast, prepare},
    memory::{Patch, at, name, pooled, zeros},
    stage::{Note, Stage, stage},
};

/// The handlers of the game, which it makes itself, by their names.
pub fn handlers(game: &Game) -> HashMap<Name, usize> {
    call!(game, 0x1_40f6_7500, fn(),);
    // The table of the factory, with its size and its entries: a name, what makes the handler, and the next entry.
    let factory = call!(game, 0x1_40f6_6d10, fn() -> usize,) + 8;
    // SAFETY: the game has just filled the table.
    unsafe {
        let (size, entries): (u32, usize) = (at(factory + 4), at(factory + 0x1818));
        let entries = (0..size as usize).map(|place| entries + place * 0x18);
        entries
            .filter(|entry| at::<usize>(entry + 0x10) != 0)
            .map(|entry| {
                let maker: usize = at(entry + 8);
                let make: unsafe extern "win64" fn(usize) -> usize = at(at::<usize>(maker) + 8);
                (name(entry), make(maker))
            })
            .collect()
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_game_has_the_same_triggers() {
    let game = game();
    let theirs = handlers(&game);
    assert_eq!(theirs.len(), 144);
    for trigger in Trigger::ALL {
        assert!(theirs.contains_key(&Name::new(trigger.name())), "{trigger:?}");
        assert_eq!(Trigger::named(Name::new(trigger.name())), Some(*trigger));
    }
    assert_eq!(Trigger::ALL.len(), theirs.len());
    // Each has code of its own.
    // SAFETY: a handler has its code in the second place of its table.
    let codes: std::collections::HashSet<usize> =
        theirs.values().map(|handler| unsafe { at(at::<usize>(*handler) + 8) }).collect();
    println!("{} different functions", codes.len());
}

/// What an event can have beside its name. Each handler takes what it knows, and has to bear the rest.
const PAYLOADS: [&str; 18] = [
    "",
    "",
    "0",
    "1",
    "2",
    "3",
    "4",
    "-1",
    "Enter",
    "Exit",
    "enter",
    "Exit",
    "AnimObjectCup",
    "AnimObjectPipe",
    "Door",
    "0.5,2,3.5",
    "0.7 250",
    "-1.5,3",
];

/// Those for a sound that fades. With a single number, the game reads on behind the end of the text.
const FADES: [&str; 6] = ["", "0.7 250", "1 70000", "x 5", " 40", "1e1 -3 7"];

/// Whether the game does this without a call, so that [`Cast::silent_deeds`] has it.
fn is_silent(deed: Deed) -> bool {
    matches!(
        deed,
        Deed::StopGraph | Deed::EndForcedGraph | Deed::HoldPipboyCamera | Deed::ForgetPipboyItem | Deed::AllowPitch(_)
    )
}

/// Compares one event, and returns what it did and whether it was answered.
fn compare(
    game: &Game,
    cast: &Cast,
    handler: usize,
    rules: &Rules,
    mut mine: Stage,
    trigger: Trigger,
    event: (&str, usize),
) -> (Vec<Note>, bool) {
    let (payload, pooled) = event;
    Cast::grabs(trigger);
    cast.set(game, rules, &mine, payload);
    let before = mine.clone();
    // SAFETY: a handler has its code in the second place of its table.
    let code: usize = unsafe { at(at::<usize>(handler) + 8) };
    let could_pitch = cast.pitch().0;
    let theirs = call!(game, code, fn(usize, usize, usize) -> bool, handler, cast.person(), pooled);
    let ours = mine.trigger(rules, trigger, payload);
    let about = || format!("{trigger:?} with {payload:?}\n{before:#?}");

    let (silent, loud): (Vec<Note>, Vec<Note>) =
        mine.notes.iter().partition(|note| matches!(note, Note::Did(deed) if is_silent(*deed)));
    assert_eq!(stage(|stage| stage.notes.clone()), loud, "{}", about());
    assert_eq!(theirs, ours, "{}", about());
    assert_eq!(cast.posture(before.posture), mine.posture, "{}", about());

    let mut silent: Vec<Deed> =
        silent.into_iter().filter_map(|note| if let Note::Did(deed) = note { Some(deed) } else { None }).collect();
    let pitch = silent.iter().find_map(|deed| if let Deed::AllowPitch(allows) = deed { Some(*allows) } else { None });
    assert_eq!(cast.pitch().0, pitch.unwrap_or(could_pitch), "{}", about());
    if pitch == Some(false) {
        assert_eq!(cast.pitch().1, 0.0);
    }
    // A graph that stands still already cannot stop.
    silent.retain(|deed| !matches!(deed, Deed::AllowPitch(_)) && (*deed != Deed::StopGraph || before.body.graph_runs));
    assert_eq!(cast.silent_deeds(&before), silent, "{}", about());
    let zooms = mine
        .notes
        .iter()
        .rev()
        .find_map(|note| if let Note::Did(Deed::ZoomBow(zooms)) = note { Some(*zooms) } else { None });
    assert_eq!(cast.is_bow_zoomed(), zooms.unwrap_or(before.body.player.is_bow_zoomed), "{}", about());
    assert!(!Cast::has_open_gesture(), "{}", about());
    (mine.notes, ours)
}

/// How many made-up people each trigger gets.
fn people() -> u32 {
    if std::env::var_os("F4_ALL_TRIGGERS").is_some() { 100_000 } else { 3_000 }
}

fn compare_all(triggers: impl Iterator<Item = Trigger>, seed: u32) {
    let mut game = game();
    let handlers = handlers(&game);
    let (cast, _patch): (Cast, Patch) = prepare(&mut game);
    let payloads = PAYLOADS.map(|payload| (payload, pooled(&game, payload)));
    let fades = FADES.map(|payload| (payload, pooled(&game, payload)));
    let mut random = Random::new(seed);
    let mut rules = Rules::default();
    for trigger in triggers {
        let payloads = if trigger == Trigger::FadeAwakeSound { &fades[..] } else { &payloads[..] };
        let handler = handlers[&Name::new(trigger.name())];
        let mut seen = HashMap::<String, u32>::new();
        for case in 0..people() {
            if case % 100 == 0 {
                rules.knockdown.force = random.between(0.0, 500.0);
                rules.jumps.height = random.between(10.0, 100.0);
                rules.jumps.from_water = random.between(0.5, 4.0);
            }
            let mine = Stage::random(&mut random);
            let event = payloads[random.below(payloads.len() as u32) as usize];
            let (notes, is_answered) = compare(&game, &cast, handler, &rules, mine, trigger, event);
            for note in notes {
                let note = format!("{note:?}");
                let end = note.find(['{', '(']).map_or(note.len(), |start| {
                    note[start + 1..].find([' ', '(', ')']).map_or(note.len(), |end| start + 1 + end)
                });
                *seen.entry(note[..end].to_owned()).or_default() += 1;
            }
            *seen.entry(format!("answered: {is_answered}")).or_default() += 1;
        }
        let mut seen: Vec<_> = seen.into_iter().collect();
        seen.sort();
        println!("{trigger:?}: {seen:?}");
        let does_nothing = matches!(trigger, Trigger::KillMoveStart | Trigger::IdleDialogueLock);
        let only_posture = matches!(
            trigger,
            Trigger::RecoilStop
                | Trigger::StaggerStop
                | Trigger::HeadTrackingOn
                | Trigger::TurnToLookOn
                | Trigger::TurnToLookOff
        );
        assert!(seen.len() > 1 || does_nothing || only_posture, "{trigger:?} never does anything");
    }
    let _ = zeros;
}

/// The triggers in four parts, so that they can be compared side by side if each runs in a process of its own.
fn part(which: usize) -> impl Iterator<Item = Trigger> {
    Trigger::ALL.iter().copied().skip(which).step_by(4)
}

#[test]
#[ignore = "needs the game's executable"]
fn people_do_the_same_1() {
    compare_all(part(0), 1);
}

#[test]
#[ignore = "needs the game's executable"]
fn people_do_the_same_2() {
    compare_all(part(1), 2);
}

#[test]
#[ignore = "needs the game's executable"]
fn people_do_the_same_3() {
    compare_all(part(2), 3);
}

#[test]
#[ignore = "needs the game's executable"]
fn people_do_the_same_4() {
    compare_all(part(3), 4);
}
