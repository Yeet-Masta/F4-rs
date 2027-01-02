//! The poses that come out of our behavior graphs beside those of the game's own, and how far both move the character.
//!
//! Both graphs get the same random events, variables and steps of time, from a fixed seed. That they then are in the same
//! states and play the same clips is shown by `graph_steps.rs`. Modifiers that turn bones are turned off in the game, as
//! ours do nothing yet.
//!
//! To look further than a usual run does, set `F4_GRAPH_RUNS` to how many runs there should be for each character, each
//! with a seed of its own.

use std::{collections::BTreeMap, env, ffi::c_void};

use f4_animation::{
    Placement,
    animation::packed::Packing,
    graph::{Behavior, Graph, Project},
};
use f4_core::random::Random;
use f4_oracle::{
    game::{Game, game},
    havok::{Behaviors, Bone, Character},
};
use glam::Vec4;

/// The usual time between two steps.
const STEP: f32 = 1.0 / 30.0;

/// A graph that is added to a character: its file, and the folders of its animations.
type Added = (&'static str, &'static [&'static str]);

/// A character that runs in both, and what it gets.
#[derive(Clone, Copy)]
struct Actor<'a> {
    project: &'a str,
    added: &'static [Added],
    /// The event that leads into the added graph that is looked at.
    entrance: Option<&'static str>,
    /// What is sent at random. Without any it is every event that the character knows.
    events: &'static [&'static str],
    /// Variables with the highest value that they get.
    variables: &'static [(&'static str, f32)],
    steps: usize,
}

const WALKING: Added = (
    r"Actors\Character\Behaviors\MTBehavior.hkx",
    &[
        r"Actors\Character\Animations\MT\Confident",
        r"Actors\Character\Animations\MT\Neutral",
        r"Actors\Character\Animations",
    ],
);
const WEAPON: Added = (
    r"Actors\Character\Behaviors\WeaponBehavior.hkx",
    &[
        r"Actors\Character\Animations\Weapon\MachineGun",
        r"Actors\Character\Animations\Paired",
        r"Actors\Character\Animations",
    ],
);

const PERSON_ON_FOOT: Actor<'static> = Actor {
    project: r"Actors\Character\RaiderProject.hkx",
    added: &[WALKING, WEAPON],
    entrance: Some("g_archetypeBaseStateStartInstant"),
    events: &[
        "moveStart",
        "moveStop",
        "Walk",
        "Jog",
        "Run",
        "sprintStart",
        "sprintStop",
        "sneakStart",
        "sneakStop",
        "TurnLeft",
        "TurnRight",
        "TurnStop",
        "jumpStart",
        "jumpLand",
        "jumpEnd",
        "MT_staggerBackSmall",
    ],
    variables: &[
        ("Speed", 400.0),
        ("SpeedSmoothed", 400.0),
        ("TurnDelta", 1.0),
        ("TurnDeltaSmoothed", 1.0),
        ("WalkSpeedMult", 2.0),
        ("JogSpeedMult", 2.0),
        ("RunSpeedMult", 2.0),
        ("iSyncLocomotionSpeed", 4.0),
        ("iSyncWalkRun", 3.0),
        ("iSyncIdleLocomotion", 2.0),
        ("iIsInSneak", 2.0),
        ("iIsPlayer", 2.0),
    ],
    steps: 900,
};
const PERSON_WITH_WEAPON: Actor<'static> = Actor {
    entrance: Some("g_weapForceEquipInstant"),
    events: &[
        "moveStart",
        "moveStop",
        "sneakStart",
        "sneakStop",
        "attackStart",
        "attackRelease",
        "reloadStart",
        "reloadEnd",
        "sightedStateEnter",
        "sightedStateExit",
        "sprintStart",
        "sprintStop",
        "TurnLeft",
        "TurnRight",
        "TurnStop",
        "staggerStart",
        "staggerStop",
    ],
    variables: &[
        ("Speed", 400.0),
        ("SpeedSmoothed", 400.0),
        ("Direction", 1.0),
        ("TurnDelta", 1.0),
        ("TurnDeltaSmoothed", 1.0),
        ("fLocomotionRunPlaybackSpeed", 2.0),
        ("fLocomotionWalkPlaybackSpeed", 2.0),
        ("weaponSpeedMult", 2.0),
        ("iSyncIdleLocomotion", 2.0),
        ("iSyncDirection", 4.0),
        ("iLocomotionSpeedState", 3.0),
        ("iIsInSneak", 2.0),
        ("iIsPlayer", 2.0),
    ],
    ..PERSON_ON_FOOT
};

/// `hkaSignedQuaternion::unpackSignedQuaternion40`.
const UNPACK_THREE_12: usize = 0x1_41fb_fa10;
/// `hkaSignedQuaternion::unpackSignedQuaternion48`.
const UNPACK_THREE_15: usize = 0x1_41fb_fc40;

/// Stands for the game's function.
///
/// # Safety
///
/// Only for the game, which gives it a packed rotation of 5 bytes and a place for the result.
unsafe extern "win64" fn unpack_three_12(packed: *const u8, rotation: *mut Vec4) {
    // SAFETY: the caller vouches for both.
    unsafe { rotation.write(Packing::Three12.unpack(&*packed.cast::<[u8; 5]>()).into()) };
}

/// Stands for the game's function.
///
/// # Safety
///
/// Only for the game, which gives it a packed rotation of 6 bytes and a place for the result.
unsafe extern "win64" fn unpack_three_15(packed: *const u8, rotation: *mut Vec4) {
    // SAFETY: the caller vouches for both.
    unsafe { rotation.write(Packing::Three15.unpack(&*packed.cast::<[u8; 6]>()).into()) };
}

/// The farthest that something is off, and when.
#[derive(Debug, Default)]
struct Worst(BTreeMap<&'static str, (f32, String)>);

impl Worst {
    fn see(&mut self, what: &'static str, off: f32, describe: impl FnOnce() -> String) {
        let entry = self.0.entry(what).or_default();
        if off > entry.0 || off.is_nan() {
            *entry = (off, describe());
        }
    }
}

fn runs() -> u32 {
    env::var("F4_GRAPH_RUNS").map_or(1, |runs| runs.parse().expect("F4_GRAPH_RUNS is a number"))
}

fn start(game: &mut Game) -> (u32, Behaviors<'_>) {
    const SEED: u32 = 77;
    game.behaviors();
    game.leave_bones_alone();
    // SAFETY: both have the signature of the function that they replace.
    unsafe {
        game.replace(UNPACK_THREE_12, unpack_three_12 as *const c_void);
        game.replace(UNPACK_THREE_15, unpack_three_15 as *const c_void);
    }
    let dice = game.random(SEED).number();
    (dice, game.behaviors())
}

fn load<'a>(dice: u32, behaviors: Behaviors<'a>, project: &str, added: &[Added]) -> Option<(Graph, Character<'a>)> {
    let mut theirs = behaviors.character(project)?;
    let files = &mut |path: &str| Ok(behaviors.file(&format!(r"Meshes\{path}")));
    let ours = Project::load(project, files).unwrap_or_else(|error| panic!("{project}: {error}"));
    let mut ours = Graph::new(&ours, dice);
    for (graph, folders) in added {
        assert!(theirs.add_graph(graph, folders).is_some(), "the game cannot add {graph}");
        assert!(ours.add(&Behavior::load(graph, folders, files).unwrap()), "we cannot add {graph}");
    }
    Some((ours, theirs))
}

fn compare(ours: &mut Graph, theirs: &mut Character, actor: &Actor, seed: u32, worst: &mut Worst) {
    let mut random = Random::new(seed);
    let known: Vec<_> = ours.events().map(str::to_owned).collect();
    let events: Vec<_> =
        if actor.events.is_empty() { known } else { actor.events.iter().map(|&event| event.to_owned()).collect() };
    let mut log = Vec::new();
    for step in 0..actor.steps {
        let mut now = Vec::new();
        if step == 1 {
            now.extend(actor.entrance.map(str::to_owned));
        }
        if !events.is_empty() && random.below(10) == 0 {
            now.push(events[random.below(events.len() as u32) as usize].clone());
        }
        for event in now {
            assert_eq!(ours.send(&event), theirs.send(&event), "{event}");
            log.push(format!("{step} {event}"));
        }
        if !actor.variables.is_empty() && random.below(4) == 0 {
            let (name, most) = actor.variables[random.below(actor.variables.len() as u32) as usize];
            let is_real = ours.variables().any(|(other, is_real)| is_real && other.eq_ignore_ascii_case(name));
            let are_set = if is_real {
                let value = random.between(-0.1, 1.0) * most;
                [ours.set_real(name, value), theirs.set_real(name, value)]
            } else {
                let value = random.below(most as u32) as i32;
                [ours.set_integer(name, value), theirs.set_integer(name, value)]
            };
            assert_eq!(are_set, [true; 2], "{name}");
        }
        let (our, (_, their_motion)) = (ours.play(STEP), theirs.play(STEP));
        let pose = theirs.pose();
        assert_eq!(our.pose.bones.len(), pose.len());
        let context = |log: &[String]| {
            format!(
                "{} step {step} after {:?}\n{:#?}\n{:?}",
                actor.project,
                &log[log.len().saturating_sub(4)..],
                ours.clips(),
                ours.states().iter().map(|state| format!("{} {}", state.machine, state.name)).collect::<Vec<_>>()
            )
        };
        let mut see = |kind: [&'static str; 3], ours: &Placement, theirs: &Bone| {
            let turned = if ours.rotation.dot(theirs.rotation) < 0.0 { -theirs.rotation } else { theirs.rotation };
            let size = ours.translation.length().max(1.0);
            let off = [
                (ours.translation - theirs.translation).length() / size,
                (ours.rotation - turned).length(),
                (ours.scale - theirs.scale).length(),
            ];
            for (kind, off) in kind.into_iter().zip(off) {
                worst.see(kind, off, || format!("{ours:?}\n{theirs:?}\n{}", context(&log)));
            }
        };
        see(["moved", "turned", "grown"], &our.motion, &their_motion);
        for (ours, theirs) in our.pose.bones.iter().zip(&pose) {
            see(["bone moved", "bone turned", "bone grown"], ours, theirs);
        }
    }
}

fn compare_runs(actor: &Actor) {
    let game = &mut *game();
    let mut worst = Worst::default();
    for seed in 1..=runs() {
        let (dice, behaviors) = start(game);
        let (mut ours, mut theirs) = load(dice, behaviors, actor.project, actor.added).unwrap();
        compare(&mut ours, &mut theirs, actor, seed, &mut worst);
    }
    for (kind, (off, when)) in &worst.0 {
        println!("{kind}: {off}\n{when}");
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn a_person_on_foot() {
    compare_runs(&PERSON_ON_FOOT);
}
#[test]
#[ignore = "needs the game's executable and files"]
fn a_person_with_a_weapon() {
    compare_runs(&PERSON_WITH_WEAPON);
}
const ALONE: Actor<'static> = Actor { project: "", added: &[], entrance: Some("g_archetypeBaseStateStartInstant"), events: &[], variables: &[], steps: 600 };
#[test]
#[ignore = "needs the game's executable and files"]
fn a_brahmin() {
    compare_runs(&Actor { project: r"Actors\Brahmin\BrahminProject.hkx", added: &[(
    r"Actors\Shared\Behaviors\BrahminSharedCoreWrappingBehavior.hkx",
    &[r"Actors\Brahmin\Animations", r"Actors\Brahmin\Animations\DynamicAnimation"],
)], ..ALONE });
}
#[test]
#[ignore = "needs the game's executable and files"]
fn a_dog() {
    compare_runs(&Actor { project: r"Actors\Dogmeat\Dogmeat.hkx", added: &[(
    r"Actors\Dogmeat\Behaviors\DogmeatDefault.hkx",
    &[
        r"Actors\ViciousDog\Animations\Injured\MobilityDown",
        r"Actors\ViciousDog\Animations",
        r"Actors\Dogmeat\Animations\Default\Neutral",
        r"Actors\Dogmeat\Animations",
    ],
)], ..ALONE });
}
#[test]
#[ignore = "needs the game's executable and files"]
fn a_robot() {
    compare_runs(&Actor { project: r"Actors\Robot\RobotProject.hkx", added: &[(r"Actors\Robot\Behaviors\HandyBehavior.hkx", &[r"Actors\Robot\Animations\Claw", r"Actors\Robot\Animations"])], ..ALONE });
}
#[test]
#[ignore = "needs the game's executable and files"]
fn a_vertibird() {
    compare_runs(&Actor { project: r"Actors\Vertibird\VertibirdProject.hkx", added: &[(
    r"Actors\Vertibird\Behaviors\FlightBehavior.hkx",
    &[r"Actors\Vertibird\Animations", r"Actors\Vertibird\Animations\PrydwenPerch"],
)], ..ALONE });
}
#[test]
#[ignore = "needs the game's executable and files"]
fn everyone() {
    let game = &mut *game();
    let paths: Vec<_> = game.behaviors().files().into_iter().filter(|p| p.ends_with(".hkx") && !p.contains(r"\animations\") && !p.contains("_sharedproject")).collect();
    for (n, path) in paths.into_iter().enumerate() {
        let (dice, behaviors) = start(game);
        let data = behaviors.file(path).unwrap();
        if !f4_formats::hkx::Packfile::read(&data).unwrap().objects().any(|o| o.class_name() == "hkbProjectData") { continue }
        let path = path.strip_prefix(r"meshes\").unwrap();
        let Some((mut ours, mut theirs)) = load(dice, behaviors, path, &[]) else { continue };
        let mut worst = Worst::default();
        compare(&mut ours, &mut theirs, &Actor { project: path, steps: 60, entrance: None, ..ALONE }, n as u32, &mut worst);
        for (kind, (off, when)) in &worst.0 {
            if *off > 1e-5 || off.is_nan() { println!("BAD {path} {kind}: {off}\n{when}"); }
        }
        println!("DONE {path}");
    }
}
