//! The poses that come out of our behavior graphs beside those of the game's own, and how far both move the character.
//!
//! Both graphs get the same random events, variables and steps of time, from a fixed seed. That they then are in the same
//! states and play the same clips is shown by `graph_steps.rs`. Modifiers that turn bones work in both, but nobody sees
//! anything here. What they do with something to look at is shown by `graph_bones`. Only those of ragdolls are turned off
//! in the game, as ours do nothing yet.
//!
//! # How near the two have to be
//!
//! The same bits are not possible, as the original divides and takes roots by way of estimates of the processor. The
//! largest of these, in rotations that are unpacked, is left out: the game unpacks them with our code here, which
//! `animations.rs` compares on its own. [`TOLERANCE`] is for what is left.
//!
//! To look further than a usual run does, set `F4_GRAPH_RUNS` to how many runs there should be for each character, each
//! with a seed of its own.

use std::{collections::BTreeSet, env, ffi::c_void};

use f4_animation::{
    Placement, Pose,
    animation::packed::Packing,
    graph::{Behavior, Graph, Project},
};
use f4_core::random::Random;
use f4_formats::hkx::Packfile;
use f4_oracle::{
    game::{Game, game},
    havok::{Behaviors, Bone, Character},
};
use glam::{Quat, Vec4};

/// The usual time between two steps.
const STEP: f32 = 1.0 / 30.0;
/// Other times, of which one comes now and then.
const ODD_STEPS: [f32; 5] = [1.0 / 144.0, 0.016, 0.1, 0.7, 0.0];

/// How much a rotation or a size may be off, and a place as a part of its distance, or in game units if it is nearer than
/// one of them. Each of several animations that are mixed, and the sum of their weights, adds an error of a few parts in
/// 2^23, and where an animation moves fast the time of it does too. The largest that was seen is 3.7e-5.
const TOLERANCE: f32 = 4e-5;
/// How much the way of the whole character in a step may be off in game units, beside its own [`TOLERANCE`]. It is the
/// difference of two places in an animation, which can be hundreds of units from its start.
const MOTION_TOLERANCE: f32 = 4e-4;
/// The original divides times by way of an estimate too. Where a bone jumps within an animation, or is turned by half a
/// turn so that both ways round are as short, it can be on the other side than ours. Then ours has to be there this many
/// seconds sooner or later.
const TIME_TOLERANCE: f32 = 2e-6;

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
    /// The first seed, as some rare things come with few.
    seed: u32,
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
    // A switch of a modifier changes within a step there, just before an event.
    seed: 7,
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
/// Only in cover something else often plays between two states.
const PERSON_IN_COVER: Actor<'static> = Actor {
    events: &[
        "enterCover",
        "enterCoverLeft",
        "enterCoverRight",
        "enterCoverStandingLeft",
        "enterCoverStandingRight",
        "enterCoverEnd",
        "enterCoverPartial",
        "rifleSightedStart",
        "rifleSightedStartOver",
        "rifleSightedEnd",
        "attackStart",
        "attackStartAuto",
        "attackStartOver",
        "attackRelease",
        "grenadeThrowStart",
        "throwEnd",
        "dodgeCover",
        "exitCover",
    ],
    variables: &[("bPartialCover", 2.0), ("isMirrored", 2.0), ("isSightedOver", 2.0), ("weaponSpeedMult", 2.0)],
    steps: 1500,
    seed: 1,
    ..PERSON_WITH_WEAPON
};
/// The arms that the player sees, which have layers, and animations for single bones of the weapon.
const FIRST_PERSON: Actor<'static> = Actor {
    project: r"Actors\Character\_1stPerson\Character_FirstPersonBase.hkx",
    added: &[(
        r"Actors\Character\_1stPerson\Behaviors\GunBehavior.hkx",
        &[
            r"Actors\Character\_1stPerson\Animations\PipeRiflePistol",
            r"Actors\Character\_1stPerson\Animations\Common",
            r"Actors\Character\_1stPerson\Animations\Paired",
        ],
    )],
    entrance: Some("g_weapForceEquipInstant"),
    events: &[
        "moveStart",
        "moveStop",
        "TwistRight",
        "TwistLeft",
        "turnStop",
        "sprintStart",
        "sprintStop",
        "attackStart",
        "attackRelease",
        "attackStartAuto",
        "sneakStart",
        "sneakStop",
        "rifleSightedStart",
        "rifleSightedEnd",
        "reloadStart",
        "reloadEnd",
        "jumpStart",
        "jumpLand",
        "jumpEnd",
        "jiggleAfterFireEffectSingle",
        "jiggleAfterMoveEffectSmall",
        "staggerBackSmall",
        "staggerStop",
        "pa_PairedKillPistolBash",
        "pa_PairedRifleGunButt",
        "PairEnd",
        "GunDown",
        "GunUp",
    ],
    variables: &[
        ("Speed", 400.0),
        ("SpeedSmoothed", 400.0),
        ("Direction", 1.0),
        ("TurnDelta", 1.0),
        ("weaponSpeedMult", 2.0),
        ("iIsInSneak", 2.0),
        ("isReloading", 2.0),
    ],
    steps: 1500,
    seed: 1,
};
/// What lets creatures walk, turn, attack and stagger.
const WALKING_EVENTS: &[&str] = &[
    "moveStart",
    "moveStop",
    "walkStart",
    "trotStart",
    "runStart",
    "sprintStart",
    "sprintStop",
    "turnLeft",
    "turnRight",
    "turnStop",
    "attackStart",
    "attackStop",
    "evadeLeft",
    "evadeRight",
    "staggerStart",
    "staggerStop",
    "meleeStart_1",
    "meleeStart_Claw1",
    "meleeStart_PowerForward1",
    "recoilStart",
    "recoilStop",
    "TurnStart_MoveToMove",
];
/// Something that gets every event that it knows.
const ANYTHING: Actor<'static> = Actor {
    project: "",
    added: &[],
    entrance: Some("g_archetypeBaseStateStartInstant"),
    events: &[],
    variables: &[],
    steps: 600,
    seed: 1,
};
const BRAHMIN: Actor<'static> = Actor {
    project: r"Actors\Brahmin\BrahminProject.hkx",
    added: &[(
        r"Actors\Shared\Behaviors\BrahminSharedCoreWrappingBehavior.hkx",
        &[r"Actors\Brahmin\Animations", r"Actors\Brahmin\Animations\DynamicAnimation"],
    )],
    entrance: Some("g_defaultStateInstant"),
    events: WALKING_EVENTS,
    ..ANYTHING
};
const DOG: Actor<'static> = Actor {
    project: r"Actors\Dogmeat\Dogmeat.hkx",
    added: &[(
        r"Actors\Dogmeat\Behaviors\DogmeatDefault.hkx",
        &[r"Actors\ViciousDog\Animations", r"Actors\Dogmeat\Animations\Default\Neutral", r"Actors\Dogmeat\Animations"],
    )],
    entrance: Some("g_RootInstant"),
    ..ANYTHING
};
const ROBOT: Actor<'static> = Actor {
    project: r"Actors\Robot\RobotProject.hkx",
    added: &[(
        r"Actors\Robot\Behaviors\HandyBehavior.hkx",
        &[r"Actors\Robot\Animations\Claw", r"Actors\Robot\Animations"],
    )],
    entrance: Some("g_instantInitializeGraphToBaseState"),
    events: WALKING_EVENTS,
    ..ANYTHING
};
const VERTIBIRD: Actor<'static> = Actor {
    project: r"Actors\Vertibird\VertibirdProject.hkx",
    added: &[(
        r"Actors\Vertibird\Behaviors\FlightBehavior.hkx",
        &[r"Actors\Vertibird\Animations", r"Actors\Vertibird\Animations\PrydwenPerch"],
    )],
    entrance: None,
    ..ANYTHING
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

/// How much happened in some runs, as nothing would be compared if nothing did.
#[derive(Debug, Default)]
struct Happened {
    steps: usize,
    /// Steps in which the character moved.
    moved: usize,
    /// Bones that were not at rest, over all steps.
    bent: usize,
    /// The classes of the active parts.
    classes: BTreeSet<&'static str>,
    /// The farthest that something was off.
    worst: f32,
    /// Bones on the other side of a jump.
    jumped: usize,
}

fn runs() -> u32 {
    env::var("F4_GRAPH_RUNS").map_or(1, |runs| runs.parse().expect("F4_GRAPH_RUNS is a number"))
}

/// The dice that the game gives the next character, and the behaviors to make it with.
fn start(game: &mut Game) -> (u32, Behaviors<'_>) {
    const SEED: u32 = 77;
    // What starts them for the first time may throw dice as well.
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

/// The same character in both, with the same dice, and its pose at rest. The game refuses some projects, for which there
/// is none.
fn load<'a>(dice: u32, behaviors: Behaviors<'a>, actor: &Actor) -> Option<(Graph, Pose, Character<'a>)> {
    let Actor { project, added, .. } = *actor;
    let mut theirs = behaviors.character(project)?;
    let files = &mut |path: &str| Ok(behaviors.file(&format!(r"Meshes\{path}")));
    let project = Project::load(project, files).unwrap_or_else(|error| panic!("{project}: {error}"));
    let mut ours = Graph::new(&project, dice);
    for (graph, folders) in added {
        assert!(theirs.add_graph(graph, folders).is_some(), "the game cannot add {graph}");
        assert!(ours.add(&Behavior::load(graph, folders, files).unwrap()), "we cannot add {graph}");
    }
    Some((ours, project.skeleton().rest_pose(), theirs))
}

/// How far two rotations are from each other. One and its opposite are the same.
fn angle(ours: Quat, theirs: Quat) -> f32 {
    (ours - if ours.dot(theirs) < 0.0 { -theirs } else { theirs }).length()
}

/// How far two placements are from each other, by the largest of the three parts.
fn distance(ours: &Placement, theirs: &Bone) -> f32 {
    let moved = ours.translation.distance(theirs.translation) / ours.translation.length().max(1.0);
    let parts = [moved, angle(ours.rotation, theirs.rotation), ours.scale.distance(theirs.scale)];
    assert!(parts.iter().all(|part| part.is_finite()), "{ours:?}, not {theirs:?}");
    parts.into_iter().fold(0.0, f32::max)
}

/// Sends the same events to both, and sets the same variables. Gives what was sent.
fn tell(ours: &mut Graph, theirs: &mut Character, actor: &Actor, random: &mut Random, is_first: bool) -> Vec<String> {
    let mut events = Vec::new();
    if is_first {
        events.extend(actor.entrance.map(str::to_owned));
    }
    if random.below(10) == 0 {
        let known: Vec<_> = if actor.events.is_empty() { ours.events().collect() } else { actor.events.to_vec() };
        let index = random.below(known.len() as u32) as usize;
        events.extend(known.get(index).map(|event| (*event).to_owned()));
    }
    for event in &events {
        assert_eq!(ours.send(event), theirs.send(event), "only one uses the event {event}");
    }
    if !actor.variables.is_empty() && random.below(4) == 0 {
        let (name, most) = actor.variables[random.below(actor.variables.len() as u32) as usize];
        let is_real = ours.variables().find(|(known, _)| known.eq_ignore_ascii_case(name)).map(|(_, is_real)| is_real);
        let are_set = if is_real.unwrap_or_else(|| panic!("there is no {name}")) {
            let value = random.between(-0.1, 1.0) * most;
            [ours.set_real(name, value), theirs.set_real(name, value)]
        } else {
            let value = random.below(most as u32) as i32;
            [ours.set_integer(name, value), theirs.set_integer(name, value)]
        };
        assert_eq!(are_set, [true; 2], "{name}");
    }
    events
}

/// Lets a character run in both, and compares its bones and how it moves after each step.
fn compare(ours: &mut Graph, rest: &Pose, theirs: &mut Character, actor: &Actor, seed: u32, happened: &mut Happened) {
    let mut random = Random::new(seed);
    let mut log = Vec::new();
    for step in 0..actor.steps {
        let events = tell(ours, theirs, actor, &mut random, step == 1);
        log.extend(events.into_iter().map(|event| format!("{step}: {event}")));
        let seconds =
            if random.below(20) == 0 { ODD_STEPS[random.below(ODD_STEPS.len() as u32) as usize] } else { STEP };
        let before = ours.clone();
        let (played, (_, motion)) = (ours.play(seconds), theirs.play(seconds));
        let pose = theirs.pose();
        let when = || {
            let last = &log[log.len().saturating_sub(4)..];
            format!("{}, seed {seed}, step {step}, after {last:?}\n{:#?}", actor.project, ours.clips())
        };
        let way = played.motion.translation;
        let is_same_way = way.distance(motion.translation) <= MOTION_TOLERANCE + TOLERANCE * way.length();
        let turn = angle(played.motion.rotation, motion.rotation);
        assert!(is_same_way && turn <= TOLERANCE, "{:?}, not {motion:?}\n{}", played.motion, when());
        assert_eq!((played.pose.bones.len(), rest.bones.len()), (pose.len(), pose.len()), "{}", actor.project);
        let mut nearby: Option<[Pose; 2]> = None;
        for (index, (our, their)) in played.pose.bones.iter().zip(&pose).enumerate() {
            let off = distance(our, their);
            if off <= TOLERANCE {
                happened.worst = happened.worst.max(off);
                continue;
            }
            let nearby = nearby.get_or_insert_with(|| {
                [-TIME_TOLERANCE, TIME_TOLERANCE].map(|later| before.clone().play((seconds + later).max(0.0)).pose)
            });
            let is_jump = nearby.iter().any(|pose| distance(&pose.bones[index], their) <= 4.0 * TOLERANCE);
            assert!(is_jump, "off by {off}: {our:?}, not {their:?}\n{}", when());
            happened.jumped += 1;
        }
        happened.steps += 1;
        happened.moved += usize::from(motion.translation.length() > 0.01);
        happened.bent += pose.iter().zip(&rest.bones).filter(|(bone, rest)| distance(rest, bone) > 0.01).count();
        happened.classes.extend(theirs.nodes().iter().map(|node| node.class));
    }
}

/// Compares runs of a character, each of which begins anew.
fn compare_runs(actor: &Actor) -> Happened {
    let game = &mut *game();
    let mut happened = Happened::default();
    for seed in actor.seed..actor.seed + runs() {
        let (dice, behaviors) = start(game);
        let (mut ours, rest, mut theirs) = load(dice, behaviors, actor).unwrap();
        compare(&mut ours, &rest, &mut theirs, actor, seed, &mut happened);
    }
    println!("{}: {happened:?}", actor.project);
    happened
}

#[test]
#[ignore = "needs the game's executable and files"]
fn people_on_foot_move_their_bones_as_in_the_game() {
    let happened = compare_runs(&PERSON_ON_FOOT);
    assert!(happened.moved > 100 && happened.bent > 10_000);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn people_with_a_weapon_move_their_bones_as_in_the_game() {
    let happened = compare_runs(&PERSON_WITH_WEAPON);
    assert!(happened.moved > 100 && happened.bent > 10_000);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn people_in_cover_move_their_bones_as_in_the_game() {
    let happened = compare_runs(&PERSON_IN_COVER);
    assert!(happened.classes.contains("hkbGeneratorTransitionEffect") && happened.bent > 10_000);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_arms_of_the_player_move_as_in_the_game() {
    let happened = compare_runs(&FIRST_PERSON);
    assert!(happened.classes.contains("BSBoneSwitchGenerator") && happened.bent > 10_000);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn creatures_move_their_bones_as_in_the_game() {
    for creature in [BRAHMIN, DOG] {
        let happened = compare_runs(&creature);
        assert!(happened.moved > 10 && happened.bent > 10_000, "{}", creature.project);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn machines_move_their_bones_as_in_the_game() {
    for machine in [ROBOT, VERTIBIRD] {
        let happened = compare_runs(&machine);
        assert!(happened.moved > 10 && happened.bent > 1000, "{}", machine.project);
    }
}

/// A door and a weapon only play animations of their meshes, so that their own bones stay at rest.
#[test]
#[ignore = "needs the game's executable and files"]
fn doors_and_weapons_leave_their_bones_at_rest() {
    for project in [r"GenericBehaviors\OpenClose\OpenClose.hkx", r"UniqueBehaviors\MinigunFX\MinigunFX.hkx"] {
        let happened = compare_runs(&Actor { project, entrance: None, ..ANYTHING });
        assert!(happened.classes.contains("BGSGamebryoSequenceGenerator"), "{project}");
        assert_eq!((happened.moved, happened.bent), (0, 0), "{project}");
    }
}

/// Every project that the game can load, for a short time.
#[test]
#[ignore = "needs the game's executable and files"]
fn every_project_moves_its_bones_as_in_the_game() {
    /// Left out as in `graph_steps.rs`: the game finds its animations in another way if a creature with the same graphs
    /// was there before.
    const SHARED: &str = r"actors\shared\_sharedproject.hkx";
    let game = &mut *game();
    let behaviors = game.behaviors();
    let files = behaviors.files().into_iter().filter(|path| !path.contains(r"\animations\"));
    let projects = files.filter(|path| path.ends_with(".hkx")).filter_map(|path| {
        let data = behaviors.file(path)?;
        let is_project = Packfile::read(&data).ok()?.objects().any(|object| object.class_name() == "hkbProjectData");
        path.strip_prefix(r"meshes\").filter(|path| is_project && *path != SHARED)
    });
    let projects: Vec<_> = projects.collect();
    let mut happened = Happened::default();
    let mut count = 0;
    for project in projects {
        let actor = Actor { project, entrance: None, steps: 60, ..ANYTHING };
        let (dice, behaviors) = start(game);
        let Some((mut ours, rest, mut theirs)) = load(dice, behaviors, &actor) else { continue };
        compare(&mut ours, &rest, &mut theirs, &actor, count + runs(), &mut happened);
        count += 1;
    }
    println!("{count} projects: {happened:?}");
    assert!(count > 200 && happened.bent > 10_000, "only {count} projects");
}
