//! Made-up fights, gone through by the game's trees and by ours.

use std::{collections::BTreeSet, env};

use f4_ai::combat::{
    attacks::{GrenadeSettings, Rules},
    board::{SuppressionKey, keys},
    events::{Event, Motion},
};
use f4_core::{name::Name, random::Random};
use f4_oracle::game::game;

use crate::{
    original::{self, Original, read_text, shared},
    ours::{self, LEGS, Ours, WALKING},
    scene::{Fight, OTHERS, Scene},
    stage::Shared,
    stand_ins::{ANIMATED_ATTACK, GRENADE_THROWN},
};

/// How many frames a case has.
const FRAMES: u32 = 60;

/// Goes through a case with both, and compares them after everything that happens. Gives what was done.
fn walk(seed: u32) -> Vec<String> {
    let game = game();
    // Every other case has the numbers that the game comes with.
    let mut settings = Shared::default();
    let mut rules: Rules = settings.vary(&game, if seed.is_multiple_of(2) { 0 } else { seed });
    settings.adjust(&mut rules);
    let mut outside = Random::new(seed + 2);
    let tree = match outside.below(8) {
        0 => "LowCombat",
        1 | 2 => WALKING[0].0,
        3 => WALKING[1].0,
        _ => "Action",
    };
    let fight = Fight::ALL[outside.below(3) as usize];
    let scene = Scene::new(seed + 1, rules, fight);
    let (mut original, mut ours) = (Original::new(game, scene.clone()), Ours::new(scene));
    let name = move |frame: u32, what: &str| format!("case {seed} ({tree}, {fight:?}), frame {frame} after {what}");

    original.start(tree);
    ours.start(tree);
    let mut all = compare(&original, &mut ours, &name(0, "the start"));
    for frame in 1..FRAMES {
        let seconds = [0.0, 0.01, 0.1, 0.3, 1.0][outside.below(5) as usize];
        // Somebody else says now and then whom they fight.
        let new_target = (outside.below(6) == 0).then(|| OTHERS[outside.below(OTHERS.len() as u32) as usize]);
        let pass = |scene: &mut Scene| {
            scene.frame += 1;
            scene.seconds += seconds;
            scene.last_target = scene.target;
            scene.target = new_target.unwrap_or(scene.target);
        };
        original.set_time(pass);
        pass(&mut ours.mind.person.scene);

        // Nobody strikes with a shield before a save was loaded.
        let loads = fight == Fight::Guarded && frame.is_multiple_of(4);
        let what = match if loads { 1 } else { outside.below(40) } {
            0 => {
                original.stop();
                ours.stop();
                all.extend(compare(&original, &mut ours, &name(frame, "the end")));
                original.start(tree);
                ours.start(tree);
                "a new start"
            }
            1..5 => {
                let data = ours.save();
                original.load(&data);
                ours.load(&data);
                "loading"
            }
            5..11 => {
                let event = ["ReloadComplete", "reloadComplete", "weaponFire"][outside.below(3) as usize];
                original.tell_animation(event);
                let actor = ours::fighter();
                ours.tell(&Event::Animation { actor, event: Name::new(event), payload: Name::new("") });
                "an animation"
            }
            11..15 => {
                let motions = [outside.below(3), outside.below(3)];
                original.tell_motion(motions);
                let [from, to] = motions.map(|motion| match motion {
                    0 => Motion::Steered,
                    1 => Motion::Animated,
                    _ => Motion::AnimatedButTurning,
                });
                let actor = ours::fighter();
                ours.tell(&Event::MotionChanged { actor, from, to });
                "another motion"
            }
            15..21 => {
                let event = ours.mind.person.scene.cover_event();
                original.tell_cover(event);
                let actor = ours::fighter();
                ours.tell(&Event::SuppressiveFireRequested { actor, suppression: SuppressionKey::default() });
                "a call for cover"
            }
            _ => "nothing",
        };
        all.extend(compare(&original, &mut ours, &name(frame, what)));
        original.update();
        ours.update();
        all.extend(compare(&original, &mut ours, &name(frame, &format!("{what} and an update"))));
        compare_saves(&original, &ours, &name(frame, what));
    }
    original.stop();
    ours.stop();
    all.extend(compare(&original, &mut ours, &name(FRAMES, "the end")));
    all
}

/// Compares what both have done since the last time, and how everything stands. Gives what was done.
fn compare(_: &Original, ours: &mut Ours, when: &str) -> Vec<String> {
    let when = format!("{when}, at {:?}", ours.place());
    let person = &mut ours.mind.person;
    let (theirs, mut asked) = shared(|shared| {
        let asked = std::mem::take(&mut shared.scene.asked);
        (std::mem::take(&mut shared.scene.log), asked)
    });
    let done = std::mem::take(&mut person.scene.log);
    assert!(done == theirs, "{when}: {}", first_difference(&done, &theirs));

    let mut ours_asked = std::mem::take(&mut person.scene.asked);
    // If a grenade is good enough without any other target, the original still looks whether it reaches the first one,
    // and does nothing with the answer.
    let GrenadeSettings { group_count, wary_group_count, .. } = person.scene.rules.grenades;
    if group_count == 1 || wary_group_count == 1 {
        ours_asked.retain(|asked| asked.0 != "blast");
        asked.retain(|asked| asked.0 != "blast");
    }
    let is_same = |(ours, theirs): (&Asked, &Asked)| {
        // The original adds and multiplies in another order here and there.
        let is_near = |(ours, theirs): (&f32, &f32)| (ours - theirs).abs() <= 1e-3 + theirs.abs() * 1e-5;
        ours.0 == theirs.0 && ours.1.len() == theirs.1.len() && ours.1.iter().zip(&theirs.1).all(is_near)
    };
    let are_same = ours_asked.len() == asked.len() && ours_asked.iter().zip(&asked).all(is_same);
    assert!(are_same, "{when}: {ours_asked:?} and not {asked:?}");

    let theirs = shared(|shared| shared.scene.clone());
    let keeps = |scene: &Scene| (scene.target, scene.group_threw_at, scene.moved_at, scene.random.clone().number());
    assert_eq!(keeps(&person.scene), keeps(&theirs), "{when}");

    assert_eq!(person.aims.len(), shared(|shared| shared.aims.len()), "{when}");
    for (number, aim) in person.aims.iter().enumerate().map(|(place, aim)| (place + 1, aim)) {
        let theirs = original::aim_numbers(number);
        assert_eq!(aim.as_ref().map(ours::aim_numbers), theirs, "{when}: aim {number}");
    }
    done
}

/// What was asked about, with numbers.
type Asked = (&'static str, Vec<f32>);

/// Says where two lists begin to differ.
fn first_difference(ours: &[String], theirs: &[String]) -> String {
    let same = ours.iter().zip(theirs).take_while(|(ours, theirs)| ours == theirs).count();
    format!("after {:?} we have {:?} and not {:?}", &ours[..same], &ours[same..], &theirs[same..])
}

/// Puts what a save ends with, which are the two resources of a fighter, into an order. The game has them in a table in
/// which their places depend on where the texts of their names are in memory.
fn sort_resources(mut data: Vec<u8>) -> Vec<u8> {
    let place = |name: &str| {
        let text = [&(name.len() as u16).to_le_bytes()[..], name.as_bytes()].concat();
        data.windows(text.len()).rposition(|other| other.eq_ignore_ascii_case(&text))
    };
    if let (Some(hands), Some(legs)) = (place("Action"), place(LEGS))
        && legs < hands
    {
        data[legs..].rotate_left(hands - legs);
    }
    data
}

/// Compares what both save.
fn compare_saves(original: &Original, ours: &Ours, when: &str) {
    let (theirs, saved) = (sort_resources(original.save()), sort_resources(ours.save()));
    let same = saved.iter().zip(&theirs).take_while(|(ours, theirs)| ours == theirs).count();
    if same < saved.len().max(theirs.len()) {
        std::fs::write("/tmp/t.bin", &theirs).unwrap();
    }
    if same == saved.len().max(theirs.len()) {
        return;
    }
    let rest = |data: &[u8]| data[same.min(data.len())..].iter().take(40).copied().collect::<Vec<_>>();
    let (ours_rest, theirs_rest) = (rest(&saved), rest(&theirs));
    panic!(
        "{when}, at {:?}: from byte {same} of {} on, {ours_rest:x?} and not {theirs_rest:x?}",
        ours.place(),
        theirs.len()
    );
}

#[test]
#[ignore = "needs the game's executable"]
fn both_do_the_same_in_the_same_fights() {
    /// Cases that are always run. `F4_ATTACK_CASES` is for more.
    const CASES: u32 = 2_000;

    let first: u32 = env::var("F4_ATTACK_FIRST").map_or(0, |first| first.parse().unwrap());
    let cases = env::var("F4_ATTACK_CASES").map_or(CASES, |count| count.parse().unwrap());
    let done: BTreeSet<String> = (first..first + cases).flat_map(walk).map(|what| kind(&what)).collect();
    if cases >= CASES {
        for what in DONE {
            assert!(done.contains(what), "nobody {what}, but {done:#?}");
        }
    }
}

/// What kinds of things people have to do in all cases together. 27 is what they say when they strike with a shield.
const DONE: [&str; 21] = [
    "act",
    "attack state",
    "begins to cover",
    "draws",
    "fights",
    "holds the gun as",
    "hurts for",
    "lays down",
    "looks for a new path",
    "offers",
    "readies",
    "says 25",
    "says 26",
    "says 27",
    "says 35",
    "shoots",
    "shuffles",
    "strike meleestart",
    "strikes specially with",
    "takes",
    "path",
];

/// The kind of something that was done: without numbers, but for what they say.
fn kind(what: &str) -> String {
    if what.starts_with("says") {
        return what.to_owned();
    }
    let end = what.find(|letter: char| letter.is_ascii_digit() || letter == '-').unwrap_or(what.len());
    what[..end].trim().to_owned()
}

#[test]
#[ignore = "needs the game's executable"]
fn moments_have_the_names_of_the_game() {
    let _game = game();
    // A key of the game has its name after its virtual functions.
    for (key, name) in [(GRENADE_THROWN, keys::GRENADE_THROWN), (ANIMATED_ATTACK, keys::ANIMATED_ATTACK)] {
        assert_eq!(read_text(key + 8), name.name());
    }
}
