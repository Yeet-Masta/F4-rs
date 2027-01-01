//! Creatures and people, whose movements come from graphs that are added to their own.

use f4_formats::hkx::Packfile;
use f4_oracle::{game::game, havok::Event};

use super::{
    Added, Answer, STEP,
    files::{contents, duration, event_name, integer, link, objects, real, state, text},
    load, playing, state_of, watch,
};

const RAIDER: &str = r"Actors\Character\RaiderProject.hkx";

/// Standing and walking without a weapon, for somebody who is sure of themselves.
const ON_FOOT: Added = (
    r"Actors\Character\Behaviors\MTBehavior.hkx",
    &[
        r"Actors\Character\Animations\MT\Confident",
        r"Actors\Character\Animations\MT\Neutral",
        r"Actors\Character\Animations",
    ],
);

/// What one does with an automatic rifle.
pub const RIFLE: Added = (
    r"Actors\Character\Behaviors\WeaponBehavior.hkx",
    &[
        r"Actors\Character\Animations\Weapon\MachineGun",
        r"Actors\Character\Animations\Paired",
        r"Actors\Character\Animations",
    ],
);

const BRAHMIN: &str = r"Actors\Brahmin\BrahminProject.hkx";

const BRAHMIN_ON_FOOT: Added = (
    r"Actors\Shared\Behaviors\BrahminSharedCoreWrappingBehavior.hkx",
    &[r"Actors\Brahmin\Animations", r"Actors\Brahmin\Animations\DynamicAnimation"],
);

/// The event that brings somebody into the graph for walking, at once.
const ENTER_ON_FOOT: &str = "g_archetypeBaseStateStartInstant";

/// The event that brings somebody into the graph for a weapon, at once.
const ENTER_WEAPON: &str = "g_weapForceEquipInstant";

fn said(events: &[Event], name: &str) -> bool {
    events.iter().any(|event| event.name.eq_ignore_ascii_case(name))
}

/// The game names a graph with its folders by a number, and the owner has a list of its animations under that number.
#[test]
#[ignore = "needs the game's executable and files"]
fn added_graphs_are_those_of_the_lists() {
    let game = &mut *game();
    let behaviors = game.behaviors();
    for (project, (graph, folders)) in [(RAIDER, ON_FOOT), (RAIDER, RIFLE), (BRAHMIN, BRAHMIN_ON_FOOT)] {
        let number = load(behaviors, project, &[]).add_graph(graph, folders).unwrap();
        let animations = contents(behaviors, &format!(r"AnimTextData\AnimationFileData\{number}.txt"));
        let animations = String::from_utf8(animations).unwrap().to_ascii_lowercase();
        assert!(animations.contains(&folders[0].to_ascii_lowercase()), "{graph} has the number of another");
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn a_raider_walks_and_fires() {
    /// The state machine with a state for each added graph, in order. State 0 is for none of them.
    const GRAPHS: &str = "SwapTemplateState";

    let game = &mut *game();
    let mut raider = load(game.behaviors(), RAIDER, &[ON_FOOT, RIFLE]);
    let graph = |answer: &Answer| state_of(&answer.states, GRAPHS).map(|state| state.id);
    let answer = watch(&mut raider);
    assert_eq!(graph(&answer), Some(0));
    assert_eq!(answer.clips, []);

    assert!(raider.send(ENTER_ON_FOOT));
    let answer = watch(&mut raider);
    assert_eq!(graph(&answer), Some(1));
    assert_eq!(playing(&answer.clips, "PoseA_Idle1").unwrap().weight, 1.0);
    let standing = answer.pose;

    assert!(raider.send("moveStart"));
    for _ in 0..20 {
        watch(&mut raider);
    }
    let answer = watch(&mut raider);
    assert_eq!(playing(&answer.clips, "WalkForward").unwrap().weight, 1.0);
    assert!(playing(&answer.clips, "PoseA_Idle1").is_none());
    assert_ne!(answer.pose, standing);
    // The one for the camera has all of its bones to itself, but moves nobody.
    let camera = playing(&answer.clips, "Camera_WalkForward").unwrap();
    assert!(camera.weight > 0.5 && camera.motion_weight == 0.0, "{camera:?}");

    assert!(raider.send(ENTER_WEAPON));
    let answer = watch(&mut raider);
    assert_eq!(graph(&answer), Some(2));
    assert!(said(&answer.events, "weaponDraw"), "{:?}", answer.events);
    assert!(raider.send("attackStart"));
    let answer = watch(&mut raider);
    assert!(said(&answer.events, "WeaponFire"), "{:?}", answer.events);
    assert!(playing(&answer.clips, "WPNFireSingleReady").is_some());
}

/// The same animation is in two of the folders, with another length in each. The first one counts.
#[test]
#[ignore = "needs the game's executable and files"]
fn a_walk_begins_again_after_its_length() {
    /// The game adds up the steps, each of which is rounded.
    const TOLERANCE: f32 = 1e-4;

    let game = &mut *game();
    let behaviors = game.behaviors();
    let [length, other] = [0, 1].map(|folder| duration(behaviors, &format!(r"{}\WalkForward.hkx", ON_FOOT.1[folder])));
    assert!(length - other > STEP);

    let mut raider = load(behaviors, RAIDER, &[ON_FOOT]);
    raider.step(STEP);
    raider.send(ENTER_ON_FOOT);
    raider.send("moveStart");
    for step in 1..100 {
        let time = playing(&watch(&mut raider).clips, "WalkForward").unwrap().time;
        // Just before the end and just after the start are close to each other.
        let difference = (time - step as f32 * STEP).rem_euclid(length);
        assert!(difference.min(length - difference) < TOLERANCE, "step {step}: {time}");
    }
}

/// A brahmin goes over from standing to walking in the time that the file gives the transition, along a smooth curve.
#[test]
#[ignore = "needs the game's executable and files"]
fn a_brahmin_starts_to_walk_smoothly() {
    /// The game adds up the steps, each of which is rounded.
    const TOLERANCE: f32 = 1e-5;
    const SMOOTH: i32 = 0;
    const MOVEMENT: &str = "IdleLocomotionStateMachine";

    let game = &mut *game();
    let behaviors = game.behaviors();
    let data = contents(behaviors, BRAHMIN_ON_FOOT.0);
    let file = Packfile::read(&data).unwrap();
    let mut machines = file.objects().filter(|object| object.class_name() == "hkbStateMachine");
    let machine = machines.find(|machine| text(*machine, "name") == MOVEMENT).unwrap();
    let standing = state(machine, integer(machine, "startStateId"));
    let mut transitions = objects(link(standing, "transitions").unwrap(), "transitions");
    let moves = transitions
        .find(|transition| event_name(&file, integer(*transition, "eventId")).as_deref() == Some("moveStart"));
    let effect = link(moves.unwrap(), "transition").unwrap();
    assert_eq!(integer::<i32>(effect, "blendCurve"), SMOOTH);
    let duration = real(effect, "duration");

    let mut brahmin = load(behaviors, BRAHMIN, &[BRAHMIN_ON_FOOT]);
    brahmin.step(STEP);
    assert!(brahmin.send("g_defaultStateInstant"));
    brahmin.step(STEP);
    assert!(brahmin.send("moveStart"));
    for step in 1..20 {
        let answer = watch(&mut brahmin);
        let weight = |name| playing(&answer.clips, name).map_or(0.0, |clip| clip.weight);
        let passed = (step as f32 * STEP / duration).min(1.0);
        let expected = passed * passed * (3.0 - 2.0 * passed);
        let (walk, idle) = (weight("WalkForward"), weight("Idle"));
        assert!((walk - expected).abs() < TOLERANCE, "step {step}: {walk} instead of {expected}");
        assert!((walk + idle - 1.0).abs() < TOLERANCE, "step {step}: {walk} and {idle}");

        let state = state_of(&answer.states, MOVEMENT).unwrap();
        assert!((state.time - step as f32 * STEP).abs() < TOLERANCE, "step {step}: {state:?}");
        assert_eq!(state.transitions, usize::from(passed < 1.0), "step {step}: {state:?}");
    }
}

/// Numbers that the game takes at random begin with the same seed.
#[test]
#[ignore = "needs the game's executable and files"]
fn two_runs_answer_the_same() {
    const SEED: u32 = 7;
    /// Two seconds after each event.
    const STEPS: usize = 60;
    let runs: [(&str, &[Added], &[&str]); 4] = [
        (r"GenericBehaviors\OpenClose\OpenClose.hkx", &[], &["open", "close"]),
        (r"Critters\Crow\CrowProject.hkx", &[], &["fly"]),
        (BRAHMIN, &[BRAHMIN_ON_FOOT], &["g_defaultStateInstant", "moveStart", "attackStart", "moveStop"]),
        (RAIDER, &[ON_FOOT, RIFLE], &[ENTER_ON_FOOT, "moveStart", ENTER_WEAPON, "attackStart", "attackRelease"]),
    ];
    let game = &mut *game();
    for (project, added, events) in runs {
        let mut run = || {
            _ = game.random(SEED);
            let mut character = load(game.behaviors(), project, added);
            let mut answers = vec![watch(&mut character)];
            for event in events {
                character.send(event);
                answers.extend((0..STEPS).map(|_| watch(&mut character)));
            }
            answers
        };
        let [first, second] = [run(), run()];
        for (step, (first, second)) in first.iter().zip(&second).enumerate() {
            assert_eq!(first, second, "{project}, step {step}");
        }
        assert_eq!(first.len(), second.len());
    }
}

/// One variable chooses between walking and running, and another mixes in an animation that leans into a turn.
#[test]
#[ignore = "needs the game's executable and files"]
fn variables_change_how_a_raider_moves() {
    /// The game divides by distances on the line in another order, which changes the last bits.
    const TOLERANCE: f32 = 1e-6;
    const PACES: &str = "MTLocomotionBlend_SM";

    let game = &mut *game();
    let behaviors = game.behaviors();
    let data = contents(behaviors, ON_FOOT.0);
    let file = Packfile::read(&data).unwrap();
    let named = |class: &str, name: &str| {
        let mut objects = file.objects().filter(|object| object.class_name() == class);
        objects.find(|object| text(*object, "name") == name).unwrap_or_else(|| panic!("no {name} in the file"))
    };

    let paces = named("hkbStateMachine", PACES);
    for state in objects(paces, "states") {
        let (id, name) = (integer(state, "stateId"), text(state, "name"));
        let mut raider = load(behaviors, RAIDER, &[ON_FOOT]);
        raider.step(STEP);
        assert!(raider.set_integer("iSyncLocomotionSpeed", id));
        raider.send(ENTER_ON_FOOT);
        raider.send("moveStart");
        let states = watch(&mut raider).states;
        let found = state_of(&states, PACES).map(|state| (state.id, &*state.name));
        assert_eq!(found, Some((id, &*name)));
    }

    // Each child has a place on a line, and the variable says where between two of them one is.
    let places: Vec<_> = objects(named("hkbBlenderGenerator", "WalkTurnDeltaBlend"), "children")
        .map(|child| (text(link(child, "generator").unwrap(), "name"), real(child, "weight")))
        .collect();
    let place = |name| places.iter().find(|(child, _)| child == name).unwrap().1;
    let (straight, left) = (place("WalkForward"), place("WalkLeanLeft"));
    let mut raider = load(behaviors, RAIDER, &[ON_FOOT]);
    raider.step(STEP);
    raider.send(ENTER_ON_FOOT);
    raider.send("moveStart");
    for _ in 0..30 {
        raider.step(STEP);
    }
    for part in [0.25, 0.5, 0.75] {
        assert!(raider.set_real("TurnDeltaSmoothed", straight + (left - straight) * part));
        let clips = watch(&mut raider).clips;
        for (name, expected) in [("WalkForward", 1.0 - part), ("WalkLeanLeft", part)] {
            let weight = playing(&clips, name).unwrap().weight;
            assert!((weight - expected).abs() < TOLERANCE, "{name}: {weight} instead of {expected}");
        }
    }
    assert!(!raider.set_real("NoSuchVariable", 1.0));
    assert_eq!(raider.real("NoSuchVariable"), None);
    assert!(!raider.send("NoSuchEvent"));
}
