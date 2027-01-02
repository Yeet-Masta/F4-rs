//! Our behavior graphs beside the game's own: both hear the same events, get the same variables and let the same time
//! pass, and then have to answer the same, bit for bit.
//!
//! What is sent and set is random, and starts from a fixed seed. To look further than a usual run does, set
//! `F4_GRAPH_RUNS` to how many runs there should be for each character, each with a seed of its own.
//!
//! Names are compared without their case, as the game keeps the spelling that it met first in the whole process.

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
};

use f4_animation::graph::{Behavior, Graph, PlayedSequence, Project, SequencePlace};
use f4_core::random::Random;
use f4_formats::hkx::{Object, Packfile, Value};
use f4_oracle::{
    game::{Game, game},
    havok::{Behaviors, Character},
};

/// The usual time between two steps.
const STEP: f32 = 1.0 / 30.0;

/// A graph that is added to a character: its file, and the folders of its animations.
type Added = (&'static str, &'static [&'static str]);

/// Walking, and firing an automatic rifle.
const PERSON: &[Added] = &[
    (
        r"Actors\Character\Behaviors\MTBehavior.hkx",
        &[
            r"Actors\Character\Animations\MT\Confident",
            r"Actors\Character\Animations\MT\Neutral",
            r"Actors\Character\Animations",
        ],
    ),
    (
        r"Actors\Character\Behaviors\WeaponBehavior.hkx",
        &[
            r"Actors\Character\Animations\Weapon\MachineGun",
            r"Actors\Character\Animations\Paired",
            r"Actors\Character\Animations",
        ],
    ),
];
const BRAHMIN: &[Added] = &[(
    r"Actors\Shared\Behaviors\BrahminSharedCoreWrappingBehavior.hkx",
    &[r"Actors\Brahmin\Animations", r"Actors\Brahmin\Animations\DynamicAnimation"],
)];
const ROBOT: &[Added] =
    &[(r"Actors\Robot\Behaviors\HandyBehavior.hkx", &[r"Actors\Robot\Animations\Claw", r"Actors\Robot\Animations"])];
const DOG: &[Added] = &[(
    r"Actors\Dogmeat\Behaviors\DogmeatDefault.hkx",
    &[
        r"Actors\ViciousDog\Animations\Injured\MobilityDown",
        r"Actors\ViciousDog\Animations",
        r"Actors\Dogmeat\Animations\Default\Neutral",
        r"Actors\Dogmeat\Animations",
    ],
)];
const ANGLER: &[Added] = &[(
    r"Actors\DLC03\Angler\Behaviors\AnglerEverything.hkx",
    &[r"Actors\DLC03\Angler\Animations\Crippled\Right", r"Actors\DLC03\Angler\Animations"],
)];
const VERTIBIRD: &[Added] = &[(
    r"Actors\Vertibird\Behaviors\FlightBehavior.hkx",
    &[r"Actors\Vertibird\Animations", r"Actors\Vertibird\Animations\PrydwenPerch"],
)];

/// Modifiers that move bones. Ours do so only for somebody who wants the pose, which is nobody here, and the game's reach
/// outside of the skeleton if a variable gives them the number of a bone that is not there.
const MOVE_BONES: [&str; 23] = [
    "BSDirectAtCapturePoseModifier",
    "BSDirectAtModifier",
    "BSLimbCycleModifier",
    "BSLookAtCapturePoseModifier",
    "BSLookAtModifier",
    "BSPassByTargetTriggerModifier",
    "BSRagdollContactListenerModifier",
    "BSReverseSpineTwistModifier",
    "BSRootTwistModifier",
    "BSTweenerModifier",
    "hkbFootIkControlsModifier",
    "hkbGetHandleOnBoneModifier",
    "hkbGetUpModifier",
    "hkbHandIkControlsModifier",
    "hkbJigglerModifier",
    "hkbKeyframeBonesModifier",
    "hkbMirrorModifier",
    "hkbPoweredRagdollControlsModifier",
    "hkbRigidBodyRagdollControlsModifier",
    "hkbTwistModifier",
    "BSBoneSwitchGeneratorBoneData",
    "hkbBoneIndexArray",
    "hkbBoneWeightArray",
];

/// How many runs there are for each character.
fn runs() -> u32 {
    env::var("F4_GRAPH_RUNS").map_or(1, |runs| runs.parse().expect("F4_GRAPH_RUNS is a number"))
}

fn read(behaviors: Behaviors, path: &str) -> Option<Vec<u8>> {
    behaviors.file(&format!(r"Meshes\{path}"))
}

/// The dice that the game gives the next character, and the behaviors to make it with.
fn start(game: &mut Game) -> (u32, Behaviors<'_>) {
    const SEED: u32 = 77;
    // What starts them for the first time may throw dice as well.
    game.behaviors();
    let dice = game.random(SEED).number();
    (dice, game.behaviors())
}

/// The same character in both, with the same dice. The game refuses some projects, for which there is none.
fn load<'a>(dice: u32, behaviors: Behaviors<'a>, project: &str, added: &[Added]) -> Option<(Graph, Character<'a>)> {
    let mut theirs = behaviors.character(project)?;
    let files = &mut |path: &str| Ok(read(behaviors, path));
    let ours = Project::load(project, files).unwrap_or_else(|error| panic!("{project}: {error}"));
    let mut ours = Graph::new(&ours, dice);
    for (graph, folders) in added {
        assert!(theirs.add_graph(graph, folders).is_some(), "the game cannot add {graph}");
        assert!(ours.add(&Behavior::load(graph, folders, files).unwrap()), "we cannot add {graph}");
    }
    Some((ours, theirs))
}

/// The paths of the files with graphs, projects and characters below `Meshes`.
fn paths(behaviors: Behaviors) -> impl Iterator<Item = &'static str> {
    let paths = behaviors.files().into_iter().filter(|path| path.ends_with(".hkx") && !path.contains(r"\animations\"));
    paths.filter_map(|path| path.strip_prefix(r"meshes\"))
}

fn first<'a>(file: &'a Packfile, class: &str) -> Option<Object<'a>> {
    file.objects().find(|object| object.class_name() == class)
}

fn objects<'a>(object: Object<'a>, member: &str) -> Vec<Object<'a>> {
    let list = object.get(member).unwrap().as_list().unwrap();
    list.iter().map(|item| item.as_object().unwrap()).collect()
}

/// The names of the events or variables in a file with a graph.
fn names(file: &Packfile, member: &str) -> Vec<String> {
    let Some(strings) = first(file, "hkbBehaviorGraphStringData") else { return Vec::new() };
    let names = strings.get(member).unwrap().as_list().unwrap();
    names.iter().map(|name| if let Value::Text(Some(name)) = name { name.to_string() } else { String::new() }).collect()
}

/// The variables that say something about bones, in any graph.
fn variables_of_bones(behaviors: Behaviors) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for path in paths(behaviors) {
        let data = read(behaviors, path).unwrap();
        let file = Packfile::read(&data).unwrap();
        let names = names(&file, "variableNames");
        for object in file.objects().filter(|object| MOVE_BONES.contains(&object.class_name())) {
            let Some(Value::Link(Some(set))) = object.get("variableBindingSet") else { continue };
            for binding in objects(set, "bindings") {
                let number = |member| binding.get(member).unwrap().as_integer().unwrap();
                if number("bindingType") == 0 {
                    let index = usize::try_from(number("variableIndex")).unwrap();
                    found.insert(names[index].to_ascii_lowercase());
                }
            }
        }
    }
    found
}

/// What makes people and creatures move, so that clips of walking and running have to keep step with each other.
#[derive(Clone, Copy)]
struct Movement {
    /// The event that leads into the graph for it.
    entrance: &'static str,
    events: &'static [&'static str],
    /// Variables with the highest value that they get. They get up to a tenth less than 0 too, if they have a fraction.
    variables: &'static [(&'static str, f32)],
}

/// What is sent and set during a run, and how much time passes.
struct Inputs {
    random: Random,
    /// Events that lead into added graphs.
    entrances: Vec<String>,
    events: Vec<String>,
    /// Variables, whether each has a fraction, and the highest value that it gets.
    variables: Vec<(String, bool, f32)>,
    /// Variables that have to stay the same. Those that say something about bones do not.
    compared: Vec<String>,
    /// One event in so many steps.
    rarity: u32,
    has_odd_steps: bool,
}

impl Inputs {
    /// Inputs for a character. Those that the added graphs know come more often than others.
    fn new(behaviors: Behaviors, seed: u32, ours: &Graph, added: &[Added], bones: &BTreeSet<String>) -> Self {
        let mut random = Random::new(seed);
        let events: Vec<_> = ours.events().map(str::to_owned).collect();
        let entrances = events.iter().filter(|event| event.starts_with("g_")).cloned().collect();
        let (mut known, mut known_variables) = (Vec::new(), BTreeSet::new());
        for (graph, _) in added {
            let data = read(behaviors, graph).unwrap();
            let file = Packfile::read(&data).unwrap();
            known.extend(names(&file, "eventNames"));
            known_variables.extend(names(&file, "variableNames").into_iter().map(|name| name.to_ascii_lowercase()));
        }
        known.retain(|event| events.iter().any(|other| other.eq_ignore_ascii_case(event)));
        let without_bones = || ours.variables().filter(|(name, _)| !bones.contains(&name.to_ascii_lowercase()));
        let variables = without_bones()
            .filter(|(name, _)| added.is_empty() || known_variables.contains(&name.to_ascii_lowercase()));
        Self {
            entrances,
            events: if known.is_empty() { events } else { known },
            variables: variables
                .map(|(name, is_real)| (name.to_owned(), is_real, if is_real { 1.5 } else { 4.0 }))
                .collect(),
            compared: without_bones().map(|(name, _)| name.to_owned()).collect(),
            rarity: [1, 3, 10][random.below(3) as usize],
            has_odd_steps: random.below(2) == 0,
            random,
        }
    }

    fn take<'a, T>(random: &mut Random, from: &'a [T]) -> Option<&'a T> {
        from.get(random.below(from.len() as u32) as usize)
    }

    /// The events before a step. The entrances come first, one after the other, and are rare after that.
    fn events(&mut self, step: usize) -> Vec<String> {
        let mut events = if step == 1 { self.entrances.clone() } else { Vec::new() };
        if self.random.below(self.rarity) == 0 {
            events.extend(Self::take(&mut self.random, &self.events).cloned());
        }
        if self.random.below(200) == 0 {
            events.extend(Self::take(&mut self.random, &self.entrances).cloned());
        }
        events
    }

    /// The same with only what makes somebody move.
    fn limit_to(&mut self, movement: Movement, ours: &Graph) {
        self.entrances = vec![movement.entrance.to_owned()];
        self.events = movement.events.iter().map(|event| (*event).to_owned()).collect();
        let find = |&(wanted, most): &(&str, f32)| {
            let mut all = ours.variables();
            let found = all.find(|(name, _)| name.eq_ignore_ascii_case(wanted));
            let (name, is_real) = found.unwrap_or_else(|| panic!("there is no {wanted}"));
            (name.to_owned(), is_real, most)
        };
        self.variables = movement.variables.iter().map(find).collect();
        (self.rarity, self.has_odd_steps) = (20, false);
    }

    /// A variable with the bits that it gets.
    fn variable(&mut self) -> Option<(String, bool, i32)> {
        if self.random.below(4) != 0 {
            return None;
        }
        let (name, is_real, most) = Self::take(&mut self.random, &self.variables)?.clone();
        let bits = if is_real {
            let scale = if self.random.below(3) == 0 { 100.0 } else { 1.0 };
            let value = self.random.between(-0.1, 1.0) * most;
            (if most < 2.0 { value * scale } else { value }).to_bits().cast_signed()
        } else {
            self.random.below(most as u32) as i32
        };
        Some((name, is_real, bits))
    }

    fn seconds(&mut self) -> f32 {
        const ODD: [f32; 6] = [STEP, 1.0 / 144.0, 0.016, 0.1, 0.7, 0.0];
        if self.has_odd_steps { ODD[self.random.below(6) as usize] } else { STEP }
    }
}

/// The name of a file without its folders. The game answers with different parts of the path.
fn file_name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or_default()
}

/// Everything that a graph says after a step, as text with all digits that tell numbers apart.
fn ours_after(graph: &mut Graph, seconds: f32) -> Vec<String> {
    let mut answer = Vec::new();
    answer.extend(graph.step(seconds).iter().map(|event| format!("event {} {}", event.name, event.payload)));
    answer.extend(graph.states().iter().map(|state| {
        format!("state {} {} {} {:?} {}", state.machine, state.id, state.name, state.time, state.transitions)
    }));
    answer.extend(graph.clips().iter().map(|clip| {
        let animation = file_name(&clip.animation);
        format!(
            "clip {} {animation} {:?} {:?} {:?} {:?}",
            clip.name, clip.speed, clip.weight, clip.motion_weight, clip.time
        )
    }));
    answer.push(format!("sequences {}", graph.sequences().len()));
    answer.into_iter().map(|line| line.to_ascii_lowercase()).collect()
}

fn theirs_after(character: &mut Character, seconds: f32) -> Vec<String> {
    let mut answer = Vec::new();
    answer.extend(character.step(seconds).iter().map(|event| format!("event {} {}", event.name, event.payload)));
    answer.extend(character.states().iter().map(|state| {
        format!("state {} {} {} {:?} {}", state.machine, state.id, state.name, state.time, state.transitions)
    }));
    answer.extend(character.clips().iter().map(|clip| {
        format!(
            "clip {} {} {:?} {:?} {:?} {:?}",
            clip.name,
            file_name(&clip.animation),
            clip.speed,
            clip.weight,
            clip.motion_weight,
            clip.time
        )
    }));
    let sequences = character.nodes().iter().filter(|node| node.class == "BGSGamebryoSequenceGenerator").count();
    answer.push(format!("sequences {sequences}"));
    answer.into_iter().map(|line| line.to_ascii_lowercase()).collect()
}

/// How much happened in some runs, as nothing would be compared if nothing did.
#[derive(Debug, Default)]
struct Happened {
    steps: usize,
    used_events: usize,
    events: usize,
    clips: usize,
    /// Clips that play beside others.
    blended: usize,
    states: BTreeSet<String>,
    /// The classes of the active parts.
    classes: BTreeSet<&'static str>,
}

/// Lets both graphs run with the same inputs, and compares what they say after each step.
fn compare(ours: &mut Graph, theirs: &mut Character, inputs: &mut Inputs, steps: usize, happened: &mut Happened) {
    let mut log = Vec::new();
    for step in 0..steps {
        for event in inputs.events(step) {
            let used = [ours.send(&event), theirs.send(&event)];
            log.push(format!("{step}: send {event}"));
            assert_eq!(used[0], used[1], "only one uses the event {event}\n{}", last(&log));
            happened.used_events += usize::from(used[0]);
        }
        if let Some((name, is_real, bits)) = inputs.variable() {
            log.push(format!("{step}: set {name} {bits:#x}"));
            let real = f32::from_bits(bits.cast_unsigned());
            let are_set = if is_real {
                [ours.set_real(&name, real), theirs.set_real(&name, real)]
            } else {
                [ours.set_integer(&name, bits), theirs.set_integer(&name, bits)]
            };
            assert_eq!(are_set, [true; 2], "{name}");
        }
        let seconds = inputs.seconds();
        log.push(format!("{step}: {seconds} seconds"));
        let (our_answer, their_answer) = (ours_after(ours, seconds), theirs_after(theirs, seconds));
        if our_answer != their_answer {
            let only = |these: &[String], others: &[String]| {
                these.iter().filter(|line| !others.contains(line)).cloned().collect::<Vec<_>>().join("\n")
            };
            let (ours, theirs) = (only(&our_answer, &their_answer), only(&their_answer, &our_answer));
            panic!("only ours:\n{ours}\nonly the game's:\n{theirs}\nafter\n{}", last(&log));
        }
        for name in &inputs.compared {
            assert_eq!(ours.integer(name), theirs.integer(name), "the variable {name} after\n{}", last(&log));
        }
        let count = |start: &str| our_answer.iter().filter(|line| line.starts_with(start)).count();
        happened.steps += 1;
        happened.classes.extend(theirs.nodes().iter().map(|node| node.class));
        happened.events += count("event");
        happened.clips += count("clip");
        happened.blended += if count("clip") > 1 { count("clip") } else { 0 };
        let states = our_answer.iter().filter(|line| line.starts_with("state"));
        happened.states.extend(states.filter_map(|line| Some(line.rsplitn(3, ' ').last()?.to_owned())));
    }
}

fn last(log: &[String]) -> String {
    const SHOWN: usize = 12;
    log[log.len().saturating_sub(SHOWN)..].join("\n")
}

/// Compares runs of a character, each of which begins anew.
fn compare_runs(project: &str, added: &[Added], steps: usize, movement: Option<Movement>) -> Happened {
    let game = &mut *game();
    let bones = variables_of_bones(game.behaviors());
    let mut happened = Happened::default();
    for seed in 1..=runs() {
        println!("{project}, seed {seed}");
        let (dice, behaviors) = start(game);
        let (mut ours, mut theirs) = load(dice, behaviors, project, added).unwrap();
        let mut inputs = Inputs::new(behaviors, seed, &ours, added, &bones);
        if let Some(movement) = movement {
            inputs.limit_to(movement, &ours);
        }
        compare(&mut ours, &mut theirs, &mut inputs, steps, &mut happened);
    }
    println!("{happened:?}");
    happened
}

#[test]
#[ignore = "needs the game's executable and files"]
fn a_person_with_a_weapon_acts_as_in_the_game() {
    let happened = compare_runs(r"Actors\Character\RaiderProject.hkx", PERSON, 900, None);
    assert!(happened.used_events > 20 && happened.blended > 500 && happened.states.len() > 30);
}

/// Walking, jogging and running, with and without a weapon. Feet have to meet the ground together when one turns into
/// another, or when somebody leans into a turn.
#[test]
#[ignore = "needs the game's executable and files"]
fn people_move_as_in_the_game() {
    const ON_FOOT: Movement = Movement {
        entrance: "g_archetypeBaseStateStartInstant",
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
    };
    const WITH_WEAPON: Movement = Movement {
        entrance: "g_weapForceEquipInstant",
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
    };
    for movement in [ON_FOOT, WITH_WEAPON] {
        let happened = compare_runs(r"Actors\Character\RaiderProject.hkx", PERSON, 1500, Some(movement));
        assert!(happened.used_events > 20 && happened.blended > 1500, "{}", movement.entrance);
    }
}

/// Going into cover, looking and shooting out of it, and leaving it. Only there something else often plays between two
/// states.
#[test]
#[ignore = "needs the game's executable and files"]
fn people_take_cover_as_in_the_game() {
    const IN_COVER: Movement = Movement {
        entrance: "g_weapForceEquipInstant",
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
    };
    let happened = compare_runs(r"Actors\Character\RaiderProject.hkx", PERSON, 3000, Some(IN_COVER));
    assert!(happened.classes.contains("hkbGeneratorTransitionEffect") && happened.used_events > 50);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn creatures_act_as_in_the_game() {
    let creatures = [
        (r"Actors\Brahmin\BrahminProject.hkx", BRAHMIN),
        (r"Actors\Dogmeat\Dogmeat.hkx", DOG),
        (r"Actors\DLC03\Angler\AnglerProject.hkx", ANGLER),
    ];
    for (project, added) in creatures {
        let happened = compare_runs(project, added, 600, None);
        assert!(happened.used_events > 10 && happened.blended > 100 && happened.states.len() > 10, "{project}");
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn machines_act_as_in_the_game() {
    for (project, added) in
        [(r"Actors\Robot\RobotProject.hkx", ROBOT), (r"Actors\Vertibird\VertibirdProject.hkx", VERTIBIRD)]
    {
        let happened = compare_runs(project, added, 600, None);
        assert!(happened.used_events > 10 && happened.blended > 100 && happened.states.len() > 10, "{project}");
    }
}

/// A door plays the animation of its mesh for as long as it is in a state.
#[test]
#[ignore = "needs the game's executable and files"]
fn a_door_opens_as_in_the_game() {
    const DOOR: &str = r"GenericBehaviors\OpenClose\OpenClose.hkx";
    /// The game adds up the steps, each of which is rounded.
    const TOLERANCE: f32 = 1e-5;
    const STEPS: u8 = 20;

    let happened = compare_runs(DOOR, &[], 900, None);
    assert!(happened.used_events > 20 && happened.states.len() == 3);

    let game = &mut *game();
    let (dice, behaviors) = start(game);
    let (mut door, _) = load(dice, behaviors, DOOR, &[]).unwrap();
    door.step(STEP);
    assert!(door.send("Open"));
    for _ in 0..STEPS {
        door.step(STEP);
    }
    let sequences = door.sequences();
    let [PlayedSequence { name, part, place: SequencePlace::Time(time) }] = sequences.as_slice() else {
        panic!("a door plays one sequence, and not {sequences:?}");
    };
    assert_eq!((name.as_str(), *part), ("openAnim", 1.0));
    // It starts with the first step after the event.
    assert!((time - f32::from(STEPS - 1) * STEP).abs() < TOLERANCE, "{time}");
}

/// Every project that the game can load, for a short time: doors, switches, effects, turrets and all creatures.
#[test]
#[ignore = "needs the game's executable and files"]
fn every_project_acts_as_in_the_game() {
    const STEPS: usize = 120;
    /// Its graphs are also those that are added to creatures. The game then finds their animations in another way, and
    /// goes on to do so for this project if such a creature was there before.
    const SHARED: &str = r"actors\shared\_sharedproject.hkx";
    let game = &mut *game();
    let bones = variables_of_bones(game.behaviors());
    let behaviors = game.behaviors();
    let projects: Vec<_> = paths(behaviors)
        .filter(|path| *path != SHARED)
        .filter(|path| {
            let data = read(behaviors, path).unwrap();
            first(&Packfile::read(&data).unwrap(), "hkbProjectData").is_some()
        })
        .collect();
    let mut happened = Happened::default();
    let mut count = 0;
    for project in projects {
        let (dice, behaviors) = start(game);
        let Some((mut ours, mut theirs)) = load(dice, behaviors, project, &[]) else { continue };
        println!("{project}");
        let mut inputs = Inputs::new(behaviors, count + runs(), &ours, &[], &bones);
        compare(&mut ours, &mut theirs, &mut inputs, STEPS, &mut happened);
        count += 1;
    }
    println!("{count} projects: {} steps, {} events used", happened.steps, happened.used_events);
    println!("{:?}", happened.classes);
    assert!(count > 200 && happened.used_events > 500, "only {count} projects");
}

/// The classes of all graphs of the owner are known, so that each file can be read. Prints in how many files each is,
/// for `notes/2-behavior-graph.md`.
#[test]
#[ignore = "needs the game's executable and files"]
fn every_graph_can_be_read() {
    let game = &mut *game();
    let behaviors = game.behaviors();
    let files = &mut |path: &str| Ok(read(behaviors, path));
    let mut classes = BTreeMap::<_, usize>::new();
    let mut graphs = 0;
    for path in paths(behaviors) {
        let data = read(behaviors, path).unwrap();
        let file = Packfile::read(&data).unwrap();
        let found: BTreeSet<_> = file.objects().map(|object| object.class_name().to_owned()).collect();
        if found.contains("hkbBehaviorGraph") {
            // Its animations do not matter here.
            Behavior::load(path, &[], files).unwrap_or_else(|error| panic!("{path}: {error}"));
            graphs += 1;
        }
        for class in found {
            *classes.entry(class).or_default() += 1;
        }
    }
    println!("{classes:#?}");
    assert!(graphs > 300, "only {graphs} graphs");
    assert!(MOVE_BONES.iter().all(|class| classes.contains_key(*class)), "a class that no file has");
}

/// Files that are cut off or changed give an error, or a graph that still runs.
#[test]
#[ignore = "needs the game's executable and files"]
fn damaged_files_do_no_harm() {
    const PROJECT: &str = r"Critters\Crow\CrowProject.hkx";
    /// One in twenty or so still runs, as a project has about ten files that can be damaged.
    const TRIES: u32 = 600;
    let game = &mut *game();
    let behaviors = game.behaviors();
    let mut random = Random::new(1);
    let (mut refused, mut ran, mut clips) = (0, 0, 0);
    for attempt in 0..TRIES {
        let files = &mut |path: &str| {
            let Some(mut data) = read(behaviors, path) else { return Ok(None) };
            if attempt % 8 == 0 {
                data.truncate(random.below(data.len() as u32) as usize);
            }
            // The first bytes say how the file is laid out. Without them nothing is read at all.
            const HEADER: u32 = 0x100;
            for _ in 0..random.below(4) {
                let place = HEADER + random.below((data.len() as u32).saturating_sub(HEADER));
                if let Some(byte) = data.get_mut(place as usize) {
                    *byte = random.number() as u8;
                }
            }
            Ok(Some(data))
        };
        let Ok(project) = Project::load(PROJECT, files) else {
            refused += 1;
            continue;
        };
        let mut graph = Graph::new(&project, attempt);
        let events: Vec<_> = graph.events().map(str::to_owned).collect();
        for event in &events {
            graph.send(event);
            graph.step(STEP);
            clips += graph.clips().len();
        }
        ran += 1;
    }
    println!("{refused} refused, {ran} ran, {clips} clips");
    assert!(refused > 20 && ran > 20 && clips > 0);
}
