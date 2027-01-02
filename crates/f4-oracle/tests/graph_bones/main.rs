//! Modifiers that turn and move bones, each alone in a graph, beside the game's own.
//!
//! Graphs of the owner are changed so that one modifier over one animation is all that they have. The game loads them like
//! any other, for the character that they belong to. Both sides get the same random events, variables, steps of time and
//! things to look at. After each step all bones, the way of the character, the events and the variables have to agree.
//!
//! Nobody owns the graphs here, so the game cannot find out what the character looks at. Stand-ins tell it, see
//! [`around`]. Whole graphs, with all modifiers together, are in `graph_poses.rs`.
//!
//! `F4_BONE_RUNS` says how often each modifier runs, each time with another seed. Without it, it is once.

mod around;
#[path = "../graph_rules/edited.rs"]
#[expect(dead_code, reason = "graph_rules uses more of it")]
mod edited;

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
};

use f4_animation::{
    Placement,
    graph::{Around, Graph, Played, Project},
};
use f4_core::random::Random;
use f4_formats::hkx::{Object, Packfile, Value};
use f4_oracle::{
    game::{Game, game},
    havok::{Behaviors, Bone, Character, Event},
};
use glam::{Quat, Vec3};

use self::edited::{Edited, NO_EVENT, first, linked, names, objects, place, text, walk};

/// How near the two have to be.
///
/// The original makes directions as long as 1 by way of an estimate of the processor that is off by up to 4 parts in
/// 10,000, and turns bones about them. So its rotations are a little too long or too short. They still turn by the right
/// angle, but what hangs from them is a little too near or too far. This adds up from bone to bone.
#[derive(Clone, Copy, Debug)]
struct Tolerance {
    /// For rotations and sizes.
    turn: f32,
    /// For places, as a part of their distance, or in game units if it is less than one of them.
    place: f32,
    /// For angles that a modifier tells variables, in radians. They are less exact the more something points up or down.
    angle: f32,
}

/// For modifiers that turn bones by an angle that is given.
const NEAR: Tolerance = Tolerance { turn: 1e-3, place: 3e-4, angle: 0.0 };
/// For modifiers that find the angle from directions, and go on from where they were in the step before. An angle that
/// comes from its cosine is off by 0.0003 if the cosine is off by its last digit, where the two directions are near.
const FOLLOWING: Tolerance = Tolerance { turn: 8e-3, place: 1e-2, angle: 2e-2 };
/// For a spine whose upper end stays. The original goes from the model to a bone and back a dozen times there.
const SPINE: Tolerance = Tolerance { turn: 5e-3, place: 0.05, angle: 0.0 };

fn read(behaviors: Behaviors, path: &str) -> Option<Vec<u8>> {
    behaviors.file(&format!(r"Meshes\{path}"))
}

/// The modifier that is left in a graph, and what it works on.
#[derive(Clone, Copy)]
struct Scene<'a> {
    modifier: Object<'a>,
    /// A modifier that works before it, such as one that keeps the pose.
    before: Option<Object<'a>>,
    clip: Object<'a>,
}

/// Leaves nothing in a graph but a scene. There is nothing if the file has too little to hold it.
fn only(data: &[u8], file: &Packfile, scene: Scene) -> Option<Edited> {
    let mut holders = file.objects().filter(|object| object.class_name() == "hkbModifierGenerator");
    let mut edited = Edited::new(data.to_vec());
    let holder = holders.next()?;
    edited.link(place(first(file, "hkbBehaviorGraph")?, "rootGenerator"), holder.place());
    edited.link(place(holder, "modifier"), scene.modifier.place());
    let mut holder = holder;
    if let Some(before) = scene.before {
        let inner = holders.next()?;
        edited.link(place(holder, "generator"), inner.place());
        edited.link(place(inner, "modifier"), before.place());
        holder = inner;
    }
    edited.link(place(holder, "generator"), scene.clip.place());
    for trigger in linked(scene.clip, "triggers").into_iter().flat_map(|list| objects(list, "triggers")) {
        let Some(Value::Struct(event)) = trigger.get("event") else { panic!("a trigger without an event") };
        edited.put(place(event, "id"), &NO_EVENT.to_le_bytes());
    }
    Some(edited)
}

/// The project that a graph belongs to: one in the folder above that of the graph.
fn project_of(behaviors: Behaviors, graph: &str) -> Option<String> {
    let (folder, _) = graph.split_once(r"\behaviors\")?;
    // These are named after the creature that has them.
    let shared = graph.rsplit_once('\\')?.1.split_once("shared").map(|(creature, _)| format!(r"actors\{creature}"));
    let folder = shared.as_deref().unwrap_or(folder);
    let paths = behaviors.files().into_iter().filter_map(|path| path.strip_prefix(r"meshes\"));
    let mut projects = paths.filter(|path| {
        path.strip_prefix(folder).and_then(|rest| rest.strip_prefix('\\')).is_some_and(|name| !name.contains('\\'))
            && path.ends_with(".hkx")
            && read(behaviors, path).is_some_and(|data| {
                Packfile::read(&data).is_ok_and(|file| first(&file, "hkbProjectStringData").is_some())
            })
    });
    let first = projects.next()?;
    Some(projects.find(|path| path.ends_with("raiderproject.hkx")).unwrap_or(first).to_owned())
}

/// Where the first item of a list is, counted as [`place`] counts.
fn first_item(object: Object, list: &str) -> usize {
    let items = object.get(list).unwrap().as_list().unwrap().bytes().as_ptr().addr();
    object.place() + items - object.bytes().as_ptr().addr()
}

/// Puts a project beside one of the owner that differs only in its graph. So it finds the same skeleton and animations.
fn add_project(behaviors: Behaviors, project: &str, name: &str, graph: Vec<u8>) -> String {
    let folder = project.rsplit_once('\\').unwrap().0;
    let add = |path: &str, contents| behaviors.add_file(&format!(r"Meshes\{folder}\{path}"), contents);
    let data = read(behaviors, project).unwrap();
    let file = Packfile::read(&data).unwrap();
    let strings = first(&file, "hkbProjectStringData").unwrap();
    let Some(Value::Text(Some(character))) = strings.get("characterFilenames").unwrap().as_list().unwrap().get(0)
    else {
        panic!("{project} has no character")
    };
    let new_character = format!(r"Characters\{name}.hkx");
    let mut edited = Edited::new(data.clone());
    edited.set_text(first_item(strings, "characterFilenames"), &new_character);
    add(&format!("{name}.hkx"), edited.finish());

    let data = read(behaviors, &format!(r"{folder}\{character}")).unwrap();
    let file = Packfile::read(&data).unwrap();
    let new_graph = format!(r"Behaviors\{name}.hkx");
    let mut edited = Edited::new(data.clone());
    edited.set_text(place(first(&file, "hkbCharacterStringData").unwrap(), "behaviorFilename"), &new_graph);
    add(&new_character, edited.finish());
    add(&new_graph, graph);
    format!(r"{folder}\{name}.hkx")
}

/// Loads a changed graph in both.
fn load<'a>(game: &'a mut Game, project: &str, name: &str, graph: Vec<u8>) -> Option<(Graph, Character<'a>)> {
    const SEED: u32 = 77;
    let path = add_project(game.behaviors(), project, name, graph);
    let dice = game.random(SEED).number();
    let behaviors = game.behaviors();
    let theirs = behaviors.character(&path)?;
    let ours = Project::load(&path, &mut |path: &str| Ok(read(behaviors, path)));
    Some((Graph::new(&ours.unwrap_or_else(|error| panic!("{path}: {error}")), dice), theirs))
}

/// What is sent and set during a run.
struct Inputs {
    random: Random,
    /// Events that the modifiers wait for.
    events: Vec<String>,
    /// Variables that the modifiers read, with what each means to them.
    variables: Vec<(String, String)>,
}

/// Whether a member is not changed in a run: places that a camera would give, and vectors, which a number cannot hold.
fn is_left_alone(path: &str) -> bool {
    ["Camera", "AxisLS", "Translate", "Rotate"].iter().any(|part| path.contains(part))
}

impl Inputs {
    fn new(file: &Packfile, scene: Scene, ours: &Graph, seed: u32) -> Self {
        let (events, variables) = (names(file, "eventNames"), names(file, "variableNames"));
        let known: BTreeMap<_, _> =
            ours.variables().map(|(name, is_real)| (name.to_ascii_lowercase(), is_real)).collect();
        let (mut wanted, mut read) = (BTreeSet::new(), BTreeMap::new());
        for modifier in scene.before.into_iter().chain([scene.modifier]) {
            walk(modifier, &mut |part| {
                for (member, value) in part.members().filter(|(member, _)| member.name.ends_with("EventId")) {
                    let number = value.as_integer().and_then(|number| usize::try_from(number).ok());
                    wanted.extend(number.and_then(|number| events.get(number)).cloned());
                    assert!(value.as_integer().is_some(), "{} is an event", member.name);
                }
                let Some(Value::Text(Some(path))) = part.get("memberPath") else { return };
                let number = part.get("variableIndex").and_then(|number| number.as_integer());
                let is_variable = part.get("bindingType").and_then(|kind| kind.as_integer()) == Some(0);
                if let Some(name) = variables.get(number.unwrap_or(-1) as usize).filter(|_| is_variable)
                    && known.contains_key(&name.to_ascii_lowercase())
                {
                    read.insert(name.clone(), path.to_string());
                }
            });
        }
        let variables = read.into_iter().filter(|(_, path)| !is_left_alone(path));
        Self { random: Random::new(seed), events: wanted.into_iter().collect(), variables: variables.collect() }
    }

    fn take<'a, T>(random: &mut Random, from: &'a [T]) -> Option<&'a T> {
        if from.is_empty() { None } else { from.get(random.below(from.len() as u32) as usize) }
    }

    fn seconds(&mut self) -> f32 {
        const STEPS: [f32; 6] = [1.0 / 30.0, 1.0 / 30.0, 1.0 / 60.0, 1.0 / 144.0, 0.1, 0.0];
        STEPS[self.random.below(STEPS.len() as u32) as usize]
    }

    /// A number in the range that makes sense for a member.
    fn number(&mut self, path: &str) -> f32 {
        let path = path.to_ascii_lowercase();
        let [low, high] = match &*path {
            _ if path.contains("gain") || path.contains("leadin") || path.contains("offsetvariable") => [0.0, 1.0],
            _ if path.contains("degrees") => [0.0, 200.0],
            _ if path.contains("angle") || path.contains("turn") || path.contains("smooth") => [-120.0, 120.0],
            _ if path.contains("speed") => [0.0, 500.0],
            _ if path.contains("initial") => [-1.0, 1.0],
            _ => [0.0, 100.0],
        };
        self.random.between(low, high)
    }

    fn point(&mut self, size: f32) -> Vec3 {
        let mut number = || self.random.between(-1.0, 1.0);
        Vec3::new(number(), number(), number()) * size
    }

    /// Something else around the character. Most targets are in front of it.
    fn look_around(&mut self, around: &mut Around) {
        around.place = Placement {
            translation: self.point(1000.0),
            rotation: Quat::from_rotation_z(self.random.between(-3.1, 3.1)),
            ..Placement::IDENTITY
        };
        let mut target = || {
            let way = match self.random.below(4) {
                0 => self.point(300.0),
                _ => self.point(150.0) + Vec3::new(0.0, 250.0, 100.0),
            };
            let is_there = self.random.below(5) > 0;
            is_there.then(|| around.place.translation + around.place.rotation * way)
        };
        let targets = [target(), target(), target(), target()];
        [around.look, around.aim, around.watched_weapon, around.appointed] = targets;
    }
}

/// What counts as another place for a bone than the animation has it.
const BENT: Tolerance = Tolerance { turn: 0.01, place: 0.01, angle: 0.0 };

/// How much happened, as nothing would be compared if nothing did.
#[derive(Clone, Copy, Debug)]
struct Happened {
    tolerance: Tolerance,
    modifiers: usize,
    /// Bones that were not where the animation alone has them, over all steps.
    bent: usize,
    events: usize,
    steps: usize,
    /// Steps in which ours needed a [`Nudge`].
    nudged: usize,
    /// The largest difference of a bone as a part of what is allowed, and that of an angle in radians.
    worst: f32,
    worst_angle: f32,
}

impl Happened {
    fn nothing(tolerance: Tolerance) -> Self {
        let (modifiers, bent, events, steps, nudged) = (0, 0, 0, 0, 0);
        Self { tolerance, modifiers, bent, events, steps, nudged, worst: 0.0, worst_angle: 0.0 }
    }
}

/// How far two rotations are from each other. One and its opposite are the same.
fn angle(ours: Quat, theirs: Quat) -> f32 {
    (ours - if ours.dot(theirs) < 0.0 { -theirs } else { theirs }).length()
}

/// How far two placements are from each other, compared with what is allowed: 1 is just near enough.
fn distance(ours: &Placement, theirs: &Bone, tolerance: Tolerance) -> f32 {
    let moved = ours.translation.distance(theirs.translation) / ours.translation.length().max(1.0);
    let turned = angle(ours.rotation, theirs.rotation).max(ours.scale.distance(theirs.scale));
    let parts = [moved / tolerance.place, turned / tolerance.turn];
    if parts.iter().all(|part| part.is_finite()) { parts.into_iter().fold(0.0, f32::max) } else { f32::INFINITY }
}

/// Turns everything around a character a little: to the side and up, in radians.
#[derive(Clone, Copy)]
struct Nudge(f32, f32);

/// The smallest ones come first.
fn nudges() -> impl Iterator<Item = Nudge> {
    const SIDES: [[f32; 2]; 8] =
        [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0], [1.0, 1.0], [-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0]];
    [1e-3, 3e-3, 1e-2].into_iter().flat_map(|size| SIDES.map(|[side, up]| Nudge(side * size, up * size)))
}

impl Nudge {
    fn apply(&self, around: Around) -> Around {
        let center = around.place.translation;
        let turn = Quat::from_rotation_z(self.0) * Quat::from_rotation_x(self.1);
        let moved = |target: Option<Vec3>| target.map(|target| center + turn * (target - center));
        let Around { look, aim, watched_weapon, appointed, place } = around;
        let [look, aim, watched_weapon, appointed] = [look, aim, watched_weapon, appointed].map(moved);
        Around { look, aim, watched_weapon, appointed, place }
    }
}

/// What came out of the game in a step.
struct Step {
    pose: Vec<Bone>,
    motion: Bone,
    events: Vec<Event>,
}

impl Step {
    /// Says what differs in ours, if something does.
    fn check(
        &self,
        ours: &Graph,
        played: &Played,
        theirs: &Character,
        reals: &BTreeMap<String, bool>,
        happened: &mut Happened,
    ) -> Result<(), String> {
        let tolerance = happened.tolerance;
        let moved = distance(&played.motion, &self.motion, tolerance);
        if moved > 1.0 {
            return Err(format!("the way is off by {moved}: {:?}, not {:?}", played.motion, self.motion));
        }
        let mut worst = 0.0_f32;
        for (index, (our, their)) in played.pose.bones.iter().zip(&self.pose).enumerate() {
            let off = distance(our, their, tolerance);
            if off > 1.0 {
                return Err(format!("bone {index} is off by {off}: {our:?}, not {their:?}"));
            }
            worst = worst.max(off);
        }
        let heard: Vec<_> = played.events.iter().map(|event| event.name.to_ascii_lowercase()).collect();
        let theirs_heard: Vec<_> = self.events.iter().map(|event| event.name.to_ascii_lowercase()).collect();
        if heard != theirs_heard {
            return Err(format!("events: {heard:?} instead of {theirs_heard:?}"));
        }
        for (name, is_real) in reals {
            let off = if *is_real {
                let [our, their] = [ours.real(name), theirs.real(name)].map(Option::unwrap);
                if our == their { 0.0 } else { (our - their).abs() }
            } else {
                f32::from(ours.integer(name) != theirs.integer(name))
            };
            if off.is_nan() || off > tolerance.angle {
                return Err(format!("{name}: {:?} instead of {:?}", ours.real(name), theirs.real(name)));
            }
            happened.worst_angle = happened.worst_angle.max(off);
        }
        happened.worst = happened.worst.max(worst);
        Ok(())
    }
}

/// Lets both run with the same inputs, and gives what differs first. `plain` has the same graph without the modifier.
fn compare(
    [ours, plain]: [&mut Graph; 2],
    theirs: &mut Character,
    inputs: &mut Inputs,
    steps: usize,
    happened: &mut Happened,
) -> Result<(), String> {
    const SHOWN: usize = 14;
    let reals: BTreeMap<_, _> = ours.variables().map(|(name, is_real)| (name.to_owned(), is_real)).collect();
    let mut around = Around::default();
    let mut log = Vec::new();
    happened.modifiers += 1;
    for step in 0..steps {
        if inputs.random.below(8) == 0
            && let Some(event) = Inputs::take(&mut inputs.random, &inputs.events).cloned()
        {
            log.push(format!("{step}: send {event}"));
            let used = [ours.send(&event), theirs.send(&event)];
            if used[0] != used[1] {
                return Err(format!("used by us and by the game: {used:?}\n{}", log.join("\n")));
            }
        }
        if inputs.random.below(6) == 0
            && let Some((name, path)) = Inputs::take(&mut inputs.random, &inputs.variables).cloned()
        {
            let is_real = reals.iter().any(|(known, is_real)| *is_real && known.eq_ignore_ascii_case(&name));
            let bits =
                if is_real { inputs.number(&path).to_bits() as i32 } else { i32::from(inputs.random.below(4) > 0) };
            let value = f32::from_bits(bits as u32);
            log.push(format!("{step}: set {name} for {path} to {value:?} or {bits}"));
            if is_real {
                assert!(ours.set_real(&name, value) && theirs.set_real(&name, value), "{name}");
            } else {
                assert!(ours.set_integer(&name, bits) && theirs.set_integer(&name, bits), "{name}");
            }
        }
        if step == 0 || inputs.random.below(12) == 0 {
            inputs.look_around(&mut around);
            log.push(format!("{step}: {around:?}"));
        }
        ours.set_around(around);
        around::show(around);
        let seconds = inputs.seconds();
        log.push(format!("{step}: {seconds} seconds"));
        let without = plain.play(seconds).pose;
        let before = ours.clone();
        let played = ours.play(seconds);
        let (events, motion) = theirs.play(seconds);
        let step = Step { pose: theirs.pose(), motion, events };
        if let Err(problem) = step.check(ours, &played, theirs, &reals, happened) {
            // Where a small error is enough for the original to take another way, a target that is hardly elsewhere does it
            // for ours too.
            let nudged = nudges().find_map(|nudge| {
                let mut other = before.clone();
                other.set_around(nudge.apply(around));
                let played = other.play(seconds);
                step.check(&other, &played, theirs, &reals, happened).is_ok().then_some(other)
            });
            let Some(nudged) = nudged else {
                return Err(format!("{problem}\nafter\n{}", log[log.len().saturating_sub(SHOWN)..].join("\n")));
            };
            *ours = nudged;
            happened.nudged += 1;
        }
        happened.steps += 1;
        happened.events += step.events.len();
        let bones = without.bones.iter().zip(&step.pose);
        happened.bent += bones.filter(|(rest, bone)| distance(rest, bone, BENT) > 1.0).count();
    }
    Ok(())
}

/// This lamp points straight down in its animation, so its heading means nothing, and is half a turn or none by rounding.
const STRAIGHT_DOWN: &str = r"lights\spotlightdetect01\";
/// In the neck of super mutants, the angles at rest are 0 but for rounding, whose sign decides in the original whether a
/// limit counts. With ours it does, as it does for people in the game.
const ROUNDED: &str = r"actors\supermutant\";
const ROUNDED_TOLERANCE: Tolerance = Tolerance { turn: 0.03, ..FOLLOWING };

fn runs() -> u32 {
    env::var("F4_BONE_RUNS").map_or(1, |runs| runs.parse().expect("F4_BONE_RUNS is a number"))
}

/// Which modifiers run.
struct Plan<'a> {
    /// What the names of the changed files begin with.
    name: &'a str,
    class: &'a str,
    /// A class that works before it.
    before: Option<&'a str>,
    most_in_a_file: usize,
    /// How often each of them runs.
    rounds: u32,
    steps: usize,
    tolerance: Tolerance,
}

/// Runs modifiers of a class alone. `change` changes something more about each.
fn compare_modifiers(plan: &Plan, mut change: impl FnMut(&mut Edited, Object, &mut Random)) -> Happened {
    const SHOWN: usize = 5;
    let game = &mut *game();
    game.behaviors();
    game.leave_bones_alone();
    around::stand_in(game);
    let mut happened = Happened::nothing(plan.tolerance);
    let mut problems = Vec::new();
    let mut seed = 0;
    let paths = game.behaviors().files();
    for path in paths.into_iter().filter_map(|path| path.strip_prefix(r"meshes\")) {
        if !path.ends_with(".hkx") || path.contains(r"\animations\") || path.starts_with(STRAIGHT_DOWN) {
            continue;
        }
        let data = read(game.behaviors(), path).unwrap();
        let Ok(file) = Packfile::read(&data) else { continue };
        let of_class =
            |class: &str| -> Vec<Object> { file.objects().filter(|object| object.class_name() == class).collect() };
        happened.tolerance = plan.tolerance;
        if path.starts_with(ROUNDED) && plan.class == "BSLookAtModifier" {
            happened.tolerance = ROUNDED_TOLERANCE;
        }
        // These get their animation from elsewhere.
        let chosen = of_class("DynamicAnimationTaggingGenerator").into_iter();
        let chosen: Vec<_> = chosen.filter_map(|holder| Some(linked(holder, "pDefaultGenerator")?.place())).collect();
        let mut clips = of_class("hkbClipGenerator");
        clips.retain(|clip| !chosen.contains(&clip.place()));
        let before = plan.before.map(of_class);
        if clips.is_empty() || before.as_ref().is_some_and(Vec::is_empty) {
            continue;
        }
        let Some(project) = project_of(game.behaviors(), path) else { continue };
        for (number, modifier) in of_class(plan.class).into_iter().take(plan.most_in_a_file).enumerate() {
            for _ in 0..runs() * plan.rounds {
                seed += 1;
                let mut random = Random::new(seed);
                let before = before.as_ref().map(|all| all[number % all.len()]);
                let scene = Scene { modifier, before, clip: clips[random.below(clips.len() as u32) as usize] };
                let Some(mut edited) = only(&data, &file, scene) else { continue };
                change(&mut edited, modifier, &mut random);
                let name = format!("{}{seed}", plan.name);
                let changed = edited.finish();
                let Some((mut ours, mut theirs)) = load(game, &project, &name, changed) else { continue };
                let mut inputs = Inputs::new(&file, scene, &ours, seed);
                let mut plain = ours.clone();
                let graphs = [&mut ours, &mut plain];
                if let Err(problem) = compare(graphs, &mut theirs, &mut inputs, plan.steps, &mut happened) {
                    let (name, clip) = (text(modifier, "name"), text(scene.clip, "animationName"));
                    problems.push(format!("{path}, {name} over {clip}, seed {seed}: {problem}"));
                }
            }
        }
    }
    println!("{}: {happened:?}", plan.class);
    let count = problems.len();
    problems.truncate(SHOWN);
    assert!(problems.is_empty(), "{count} of {} differ:\n{}", happened.modifiers, problems.join("\n\n"));
    happened
}

fn leave(_: &mut Edited, _: Object, _: &mut Random) {}

#[test]
#[ignore = "needs the game's executable and files"]
fn bodies_twist_as_in_the_game() {
    let classes = [
        ("zt", "hkbTwistModifier", 1, NEAR),
        ("zr", "BSRootTwistModifier", 1, NEAR),
        ("zs", "BSReverseSpineTwistModifier", 8, SPINE),
    ];
    for (name, class, rounds, tolerance) in classes {
        let plan = Plan { name, class, before: None, most_in_a_file: 3, rounds, steps: 60, tolerance };
        let happened = compare_modifiers(&plan, leave);
        assert!(happened.modifiers > 0 && happened.bent > 50, "{class}: {happened:?}");
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn heads_look_at_the_same_things_as_in_the_game() {
    let plan = Plan {
        name: "zl",
        class: "BSLookAtModifier",
        before: None,
        most_in_a_file: 3,
        rounds: 1,
        steps: 150,
        tolerance: FOLLOWING,
    };
    let happened = compare_modifiers(&plan, leave);
    assert!(happened.modifiers > 15 && happened.bent > 1000, "{happened:?}");
}

/// A pose that was kept is where the bones start from. The graphs that have both modifiers for heads have turned one off.
#[test]
#[ignore = "needs the game's executable and files"]
fn captured_poses_count_as_in_the_game() {
    let captures = [
        ("zcl", "BSLookAtModifier", "BSLookAtCapturePoseModifier"),
        ("zcd", "BSDirectAtModifier", "BSDirectAtCapturePoseModifier"),
    ];
    for (name, class, capture) in captures {
        let plan =
            Plan { name, class, before: Some(capture), most_in_a_file: 4, rounds: 6, steps: 100, tolerance: FOLLOWING };
        let happened = compare_modifiers(&plan, |edited, modifier, random| {
            edited.put(place(modifier, "enable"), &[1]);
            if class == "BSLookAtModifier" {
                edited.put(place(modifier, "additive"), &[1]);
                edited.put(place(modifier, "clampAdditive"), &[random.below(2) as u8]);
                edited.put(place(modifier, "useIndividualLimitAngles"), &[1]);
            }
        });
        assert!(happened.modifiers > 2 && happened.bent > 500, "{happened:?}");
    }
}

/// Changes one of the members that say yes or no.
fn flip(edited: &mut Edited, object: Object, members: &[&str], random: &mut Random) {
    let member = members[random.below(members.len() as u32) as usize];
    let Some(Value::Bool(value)) = object.get(member) else { panic!("no {member}") };
    edited.put(place(object, member), &[u8::from(!value)]);
}

/// Settings that no file of the game has together.
#[test]
#[ignore = "needs the game's executable and files"]
fn other_settings_do_the_same_as_in_the_game() {
    let plan = |name, class, tolerance| Plan {
        name,
        class,
        before: None,
        most_in_a_file: 2,
        rounds: 1,
        steps: 100,
        tolerance,
    };
    let happened = compare_modifiers(&plan("zot", "hkbTwistModifier", NEAR), |edited, twist, random| {
        flip(edited, twist, &["isAdditive"], random);
        edited.put(place(twist, "setAngleMethod"), &[random.below(2) as u8]);
        edited.put(place(twist, "rotationAxisCoordinates"), &[random.below(3) as u8]);
        edited.put(place(twist, "twistAngle"), &random.between(-90.0, 90.0).to_le_bytes());
    });
    assert!(happened.bent > 500, "{happened:?}");
    let happened = compare_modifiers(&plan("zol", "BSLookAtModifier", FOLLOWING), |edited, look, random| {
        let flags =
            ["useIndividualLimitAngles", "continueLookOutsideOfLimit", "useBoneGains", "clampAdditive", "additive"];
        flip(edited, look, &flags, random);
        flip(edited, look, &flags, random);
        edited.put(place(look, "characterType"), &[random.below(2) as u8]);
        for bone in objects(look, "bones") {
            flip(edited, bone, &["rotateAboutAxes", "specifyAxesByColor"], random);
            edited.put(place(bone, "limitAngleDegrees"), &random.between(5.0, 60.0).to_le_bytes());
        }
    });
    assert!(happened.bent > 500, "{happened:?}");
    let happened = compare_modifiers(&plan("zod", "BSDirectAtModifier", FOLLOWING), |edited, direct, random| {
        let flags = ["counteractSourceBoneWorldSpaceDelta", "offsetsCharacterRelative"];
        flip(edited, direct, &flags, random);
        edited.put(place(direct, "context"), &[random.below(5) as u8]);
        for limit in ["limitHeadingDegreesCCW", "limitHeadingDegreesCW"] {
            edited.put(place(direct, limit), &[90.0_f32, 180.0][random.below(2) as usize].to_le_bytes());
        }
        edited.put(place(direct, "onLeadIn"), &random.between(0.1, 1.0).to_le_bytes());
    });
    assert!(happened.bent > 500, "{happened:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn weapons_point_at_the_same_things_as_in_the_game() {
    let plan = Plan {
        name: "zd",
        class: "BSDirectAtModifier",
        before: None,
        most_in_a_file: 3,
        rounds: 1,
        steps: 150,
        tolerance: FOLLOWING,
    };
    let happened = compare_modifiers(&plan, leave);
    assert!(happened.modifiers > 15 && happened.bent > 1000, "{happened:?}");
}
