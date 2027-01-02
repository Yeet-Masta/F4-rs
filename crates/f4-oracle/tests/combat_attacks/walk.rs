//! Made-up fights, gone through by the game's trees and by ours.

use std::{collections::BTreeMap, env};

use f4_ai::combat::{
    attacks::Rules,
    board::SuppressionKey,
    events::{Event, Motion},
};
use f4_core::{name::Name, random::Random};
use f4_oracle::game::game;

use crate::{
    original::{self, Original, shared},
    ours::{self, Ours},
    scene::Scene,
    stage::Shared,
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
    let tree = if outside.below(8) == 0 { "LowCombat" } else { "Action" };
    let scene = Scene::new(seed + 1, rules, outside.below(2) == 0);
    let (mut original, mut ours) = (Original::new(game, scene.clone()), Ours::new(scene));
    let name = move |frame: u32, what: &str| format!("case {seed} ({tree}), frame {frame} after {what}");

    original.start(tree);
    ours.start(tree);
    let mut all = compare(&original, &mut ours, &name(0, "the start"));
    for frame in 1..FRAMES {
        let seconds = [0.0, 0.01, 0.1, 0.3, 1.0][outside.below(5) as usize];
        let pass = |scene: &mut Scene| {
            scene.frame += 1;
            scene.seconds += seconds;
            scene.last_target = scene.target;
        };
        original.set_time(pass);
        pass(&mut ours.mind.person.scene);

        let what = match outside.below(40) {
            0 => {
                original.stop();
                ours.stop();
                all.extend(compare(&original, &mut ours, &name(frame, "the end")));
                original.start(tree);
                ours.start(tree);
                "a new start"
            }
            1 | 2 => {
                let data = ours.save();
                original.load(&data);
                ours.load(&data);
                "loading"
            }
            3..9 => {
                let event = ["ReloadComplete", "reloadComplete", "weaponFire"][outside.below(3) as usize];
                original.tell_animation(event);
                let actor = ours::fighter();
                ours.tell(&Event::Animation { actor, event: Name::new(event), payload: Name::new("") });
                "an animation"
            }
            9..13 => {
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
            13..19 => {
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
    let (theirs, asked) = shared(|shared| {
        let asked = std::mem::take(&mut shared.scene.asked);
        (std::mem::take(&mut shared.scene.log), asked)
    });
    let done = std::mem::take(&mut person.scene.log);
    assert!(done == theirs, "{when}: {}", first_difference(&done, &theirs));

    let ours_asked = std::mem::take(&mut person.scene.asked);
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

/// Compares what both save.
fn compare_saves(original: &Original, ours: &Ours, when: &str) {
    let (theirs, saved) = (original.save(), ours.save());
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
    const CASES: u32 = 400;

    let first: u32 = env::var("F4_ATTACK_FIRST").map_or(0, |first| first.parse().unwrap());
    let cases = env::var("F4_ATTACK_CASES").map_or(CASES, |count| count.parse().unwrap());
    let mut done: BTreeMap<String, usize> = BTreeMap::new();
    for seed in first..first + cases {
        for what in walk(seed) {
            // Numbers in it do not matter for which kinds of things were done.
            let kind = what.split(|letter: char| letter.is_ascii_digit()).next().unwrap_or_default();
            *done.entry(kind.trim().to_owned()).or_default() += 1;
        }
    }
    println!("{done:#?}");
}
