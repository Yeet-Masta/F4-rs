//! Modifiers that turn and move bones, each alone in a graph, beside the game's own.
//!
//! Graphs of the owner are changed so that one modifier over one animation is all that they have. The game loads them like
//! any other, for the character that they belong to. Both sides get the same random events, variables, steps of time and
//! things to look at. After each step all bones, the way of the character, the events and the variables have to agree.
//!
//! Nobody owns the graphs here, so the game cannot find out what the character looks at. Stand-ins tell it, see
//! [`around`]. Whole graphs, with all modifiers together, are in `graph_poses.rs`.
//!
//! `F4_BONE_RUNS` says how often each modifier runs, each time with another seed. Without it, it is once. `F4_BONE_FILES`
//! leaves out all graphs whose path does not contain it.

mod around;
#[path = "../graph_rules/edited.rs"]
#[expect(dead_code, reason = "graph_rules uses more of it")]
mod edited;
mod exact;
mod ground;
mod ties;
mod whole;

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    sync::OnceLock,
};

use f4_animation::{
    Placement,
    graph::{Around, Feet, Graph, Hands, Passing, Played, Project},
};
use f4_core::{crc::crc32, random::Random};
use f4_formats::hkx::{Object, Packfile, Value};
use f4_oracle::{
    game::{Game, game},
    havok::{Behaviors, Bone, Character, Event},
};
use glam::{Quat, Vec3};

use self::edited::{Edited, NO_EVENT, first, linked, names, objects, place, text, walk};

/// How near the two have to be.
///
/// Without the estimates that [`exact`] takes out, and what [`ties`] decides, only the last digits differ. That adds up
/// from bone to bone, and for what goes on from the step before also from step to step.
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
const NEAR: Tolerance = Tolerance { turn: 5e-4, place: 1e-4, angle: 0.0 };
/// For modifiers that find the angle from directions, and go on from where they were in the step before. An angle that
/// comes from its cosine is off by 0.0003 if the cosine is off by its last digit, where the two directions are near.
const FOLLOWING: Tolerance = Tolerance { turn: 1e-3, place: 1e-3, angle: 2e-3 };
/// For bones that look at something. With a cone for a limit, one that is less than a quarter of a degree from straight
/// ahead does not turn at all. That makes 0.0022 in a rotation, and just there the last digit decides.
const LOOKING: Tolerance = Tolerance { turn: 3e-3, place: 3e-3, angle: 0.0 };
/// For bones on springs, whose places add up from step to step and along an arm.
const SWINGING: Tolerance = Tolerance { turn: 1e-2, place: 7.5e-3, angle: 0.0 };

/// How much the way of a character in a step may be off, in game units. It is the difference of two places in an
/// animation. Some that people die or get up with jump by 64 units from one frame to the next, and there the last digit of
/// where one is between the two is worth this much.
const WAY: f32 = 5e-4;

/// For legs and arms that bend, by an angle that comes from its cosine.
const HOLDING: Tolerance = Tolerance { turn: 2e-3, place: 2e-3, angle: 0.0 };
/// An ankle turns smoothly only if it turns by 0.01 or more, so that near this it is one way or the other.
const STANDING: Tolerance = Tolerance { turn: 2.5e-2, place: 1e-2, angle: 0.0 };

fn read(behaviors: Behaviors, path: &str) -> Option<Vec<u8>> {
    behaviors.file(&format!(r"Meshes\{path}"))
}

/// The modifier that is left in a graph, and what it works on. A node that shifts the bones of what it plays does too.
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
    silence(&mut edited, scene.clip);
    if scene.modifier.is_a("hkbGenerator") {
        edited.link(place(first(file, "hkbBehaviorGraph")?, "rootGenerator"), scene.modifier.place());
        edited.link(place(scene.modifier, "pDefaultGenerator"), scene.clip.place());
        return Some(edited);
    }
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
    Some(edited)
}

/// Leaves nothing in a graph but a clip.
fn only_clip(data: &[u8], file: &Packfile, clip: Object) -> Option<Vec<u8>> {
    let mut edited = Edited::new(data.to_vec());
    silence(&mut edited, clip);
    edited.link(place(first(file, "hkbBehaviorGraph")?, "rootGenerator"), clip.place());
    Some(edited.finish())
}

/// Takes the events of a clip away.
fn silence(edited: &mut Edited, clip: Object) {
    for trigger in linked(clip, "triggers").into_iter().flat_map(|list| objects(list, "triggers")) {
        let Some(Value::Struct(event)) = trigger.get("event") else { panic!("a trigger without an event") };
        edited.put(place(event, "id"), &NO_EVENT.to_le_bytes());
    }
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
fn load<'a>(game: &'a mut Game, project: &str, name: &str, graph: Vec<u8>) -> Option<(Ours, Character<'a>)> {
    const SEED: u32 = 77;
    let path = add_project(game.behaviors(), project, name, graph);
    let dice = game.random(SEED).number();
    let behaviors = game.behaviors();
    let theirs = behaviors.character(&path)?;
    Some((Ours::load(behaviors, &path, dice), theirs))
}

/// A character of ours, with what works on a pose after the graph.
#[derive(Clone, Debug)]
struct Ours {
    graph: Graph,
    feet: Option<Feet>,
    hands: Option<Hands>,
}

impl Ours {
    fn load(behaviors: Behaviors, path: &str, dice: u32) -> Self {
        let project = Project::load(path, &mut |path: &str| Ok(read(behaviors, path)));
        let project = project.unwrap_or_else(|error| panic!("{path}: {error}"));
        Self { graph: Graph::new(&project, dice), feet: Feet::new(&project), hands: Hands::new(&project) }
    }
}

/// What is sent and set during a run.
struct Inputs {
    random: Random,
    /// Events that the modifiers wait for.
    events: Vec<String>,
    /// Variables that the modifiers read, with what each means to them.
    variables: Vec<(String, String)>,
}

/// Whether a member is not changed in a run: places that a camera would give, and vectors
/// and objects, which a number cannot hold.
fn is_left_alone(path: &str) -> bool {
    ["Camera", "AxisLS", "Translat", "Rotat", "Handle"].iter().any(|part| path.contains(part))
}

impl Inputs {
    fn new(file: &Packfile, scene: Scene, ours: &Graph, seed: u32) -> Self {
        let (events, variables) = (names(file, "eventNames"), names(file, "variableNames"));
        let known: BTreeMap<_, _> =
            ours.variables().map(|(name, is_real)| (name.to_ascii_lowercase(), is_real)).collect();
        let (mut wanted, mut read) = (BTreeSet::new(), BTreeMap::new());
        for modifier in scene.before.into_iter().chain([scene.modifier]) {
            walk(modifier, &mut |part| {
                // Some events are parts with a number of their own.
                let is_event = |name: &str| name.ends_with("EventId") || name == "id";
                for (_, value) in part.members().filter(|(member, _)| is_event(member.name)) {
                    let number = value.as_integer().and_then(|number| usize::try_from(number).ok());
                    wanted.extend(number.and_then(|number| events.get(number)).cloned());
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

    /// Sends the same random event to both now and then, and sets the same variable. What ours got is in `given`.
    fn tell(
        &mut self,
        ours: &mut Graph,
        theirs: &mut Character,
        step: usize,
        log: &mut Vec<String>,
        given: &mut Vec<Input>,
    ) -> Result<(), String> {
        if self.random.below(8) == 0
            && let Some(event) = Inputs::take(&mut self.random, &self.events).cloned()
        {
            log.push(format!("{step}: send {event}"));
            given.push(Input::Event(event.clone()));
            let used = [ours.send(&event), theirs.send(&event)];
            if used[0] != used[1] {
                return Err(format!("used by us and by the game: {used:?}\n{}", log.join("\n")));
            }
        }
        if self.random.below(6) == 0
            && let Some((name, path)) = Inputs::take(&mut self.random, &self.variables).cloned()
        {
            let is_real = ours.variables().any(|(known, is_real)| is_real && known.eq_ignore_ascii_case(&name));
            let bits = if is_real { self.number(&path).to_bits() as i32 } else { i32::from(self.random.below(4) > 0) };
            let value = f32::from_bits(bits as u32);
            log.push(format!("{step}: set {name} for {path} to {value:?} or {bits}"));
            let is_set = if is_real { theirs.set_real(&name, value) } else { theirs.set_integer(&name, bits) };
            let input = if is_real { Input::Real(name, value) } else { Input::Integer(name, bits) };
            assert!(input.apply(ours) && is_set, "{input:?}");
            given.push(input);
        }
        Ok(())
    }

    fn point(&mut self, size: f32) -> Vec3 {
        let mut number = || self.random.between(-1.0, 1.0);
        Vec3::new(number(), number(), number()) * size
    }

    /// Something else around the character, which is at most so far from the middle of the world. Most targets are in
    /// front of it.
    fn look_around(&mut self, around: &mut Around, far: f32) {
        around.place = Placement {
            translation: self.point(far),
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
        let target = around.place.translation + self.point(200.0);
        let passing = Passing { target, direction: self.point(1.0) };
        around.passing = (self.random.below(5) > 0).then_some(passing);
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

/// A step that is hardly another one.
#[derive(Clone, Copy, Default)]
struct Nudge {
    /// How far everything around the character is turned, to the side and up, in radians.
    side: f32,
    up: f32,
    /// How much longer the step is, in seconds.
    later: f32,
}

/// The smallest ones come first.
fn nudges() -> impl Iterator<Item = Nudge> {
    /// The last digit of the time in an animation, from 2 seconds on.
    const LATER: f32 = 2.4e-7;
    const SIDES: [[f32; 2]; 8] =
        [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0], [1.0, 1.0], [-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0]];
    let times = [1.0, -1.0, 2.0, -2.0].map(|digits| Nudge { later: digits * LATER, ..Nudge::default() });
    let turns = [1e-3, 3e-3, 1e-2]
        .into_iter()
        .flat_map(|size| SIDES.map(|[side, up]| Nudge { side: side * size, up: up * size, ..Nudge::default() }));
    times.into_iter().chain(turns)
}

impl Nudge {
    fn apply(&self, around: Around) -> Around {
        let center = around.place.translation;
        let turn = Quat::from_rotation_z(self.side) * Quat::from_rotation_x(self.up);
        let moved = |target: Option<Vec3>| target.map(|target| center + turn * (target - center));
        let Around { look, aim, watched_weapon, appointed, .. } = around;
        let [look, aim, watched_weapon, appointed] = [look, aim, watched_weapon, appointed].map(moved);
        Around { look, aim, watched_weapon, appointed, ..around }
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
        let moved = distance(&played.motion, &self.motion, Tolerance { place: tolerance.place.max(WAY), ..tolerance });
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
                let both = ours.real(name).zip(theirs.real(name));
                both.map_or(f32::NAN, |(our, their)| if our == their { 0.0 } else { (our - their).abs() })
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

/// The variables of a graph, with whether each has a fraction.
///
/// What is left of a file here can name other graphs that nothing leads to any more. Ours reads them all the same, and the
/// game does not, so their variables are left out.
fn reals(graph: &Graph, theirs: &Character) -> BTreeMap<String, bool> {
    let known = graph.variables().filter(|(name, _)| theirs.integer(name).is_some());
    known.map(|(name, is_real)| (name.to_owned(), is_real)).collect()
}

/// What a graph gets before a step.
#[derive(Clone, Debug)]
enum Input {
    Event(String),
    Real(String, f32),
    Integer(String, i32),
}

impl Input {
    fn apply(&self, graph: &mut Graph) -> bool {
        match self {
            Self::Event(event) => graph.send(event),
            Self::Real(name, value) => graph.set_real(name, *value),
            Self::Integer(name, value) => graph.set_integer(name, *value),
        }
    }
}

/// A step of ours that can be done again.
struct Before {
    graph: Graph,
    around: Around,
    seconds: f32,
}

impl Before {
    /// What comes out if the step is hardly another one.
    fn again(&self, nudge: Nudge) -> (Graph, Played) {
        let mut graph = self.graph.clone();
        graph.set_around(nudge.apply(self.around));
        let played = graph.play((self.seconds + nudge.later).max(0.0));
        (graph, played)
    }
}

/// Lets both run with the same inputs, and gives what differs first. `plain` has the same graph without the modifier.
fn compare(
    [ours, plain]: [&mut Graph; 2],
    theirs: &mut Character,
    inputs: &mut Inputs,
    plan: &Plan,
    happened: &mut Happened,
) -> Result<(), String> {
    const SHOWN: usize = 14;
    let reals = reals(ours, theirs);
    let mut around = Around::default();
    let mut log = Vec::new();
    let mut last: Option<Before> = None;
    happened.modifiers += 1;
    for step in 0..plan.steps {
        let mut given = Vec::new();
        inputs.tell(ours, theirs, step, &mut log, &mut given)?;
        if step == 0 || inputs.random.below(12) == 0 {
            // What is active from the start takes the middle of the world for where the character is.
            let far = match (plan.is_in_world, step) {
                (true, 0) => 0.0,
                (true, _) => 50.0,
                (false, _) => 1000.0,
            };
            inputs.look_around(&mut around, far);
            if far == 0.0 {
                around.place = Placement::IDENTITY;
            }
            log.push(format!("{step}: {around:?}"));
        }
        ours.set_around(around);
        around::show(around);
        let seconds = inputs.seconds();
        log.push(format!("{step}: {seconds} seconds"));
        let without = plain.play(seconds).pose;
        let before = Before { graph: ours.clone(), around, seconds };
        let played = ours.play(seconds);
        let (events, motion) = if plan.is_in_world {
            let Placement { translation, rotation, .. } = around.place;
            let (events, place) = theirs.play_at(translation, rotation, seconds);
            let Bone { name, translation, rotation, scale } = place;
            let moved = around.place.inverse() * Placement { translation, rotation, scale };
            (events, Bone { name, translation: moved.translation, rotation: moved.rotation, scale })
        } else {
            theirs.play(seconds)
        };
        let step = Step { pose: theirs.pose(), motion, events };
        if let Err(problem) = step.check(ours, &played, theirs, &reals, happened) {
            // Where a small error is enough for the original to take another way, a step that is hardly another one does it
            // for ours too: this one, or the last one, which can show only now.
            let mut is_right =
                |graph: &Graph, played: &Played| step.check(graph, played, theirs, &reals, happened).is_ok();
            let now = nudges().map(|nudge| before.again(nudge)).find(|(graph, played)| is_right(graph, played));
            let nudged = now.or_else(|| {
                nudges().find_map(|nudge| {
                    let (mut graph, _) = last.as_ref()?.again(nudge);
                    given.iter().for_each(|input| _ = input.apply(&mut graph));
                    let (graph, played) = Before { graph, around, seconds }.again(Nudge::default());
                    is_right(&graph, &played).then_some((graph, played))
                })
            });
            let Some((nudged, _)) = nudged else {
                return Err(format!("{problem}\nafter\n{}", log[log.len().saturating_sub(SHOWN)..].join("\n")));
            };
            *ours = nudged;
            happened.nudged += 1;
        }
        last = Some(before);
        happened.steps += 1;
        happened.events += step.events.len();
        let bones = without.bones.iter().zip(&step.pose);
        happened.bent += bones.filter(|(rest, bone)| distance(rest, bone, BENT) > 1.0).count();
    }
    Ok(())
}

/// How many runs there are for each modifier, each with a seed of its own.
///
/// With 40, about one in 500 that look at something still differs: it stops a step sooner or later than the game's. The
/// original takes it that a bone has arrived from 0.004363 radians on, and there the last digit of a cosine is 0.00001.
fn runs() -> u32 {
    env::var("F4_BONE_RUNS").map_or(1, |runs| runs.parse().expect("F4_BONE_RUNS is a number"))
}

/// A seed that depends only on what runs, and not on which other files there are. So each owner sees the same.
fn seed_of(path: &str, modifier: usize, round: u32) -> u32 {
    crc32(0, format!("{path} {modifier} {round}").bytes())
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
    /// Whether the game has the character where it is in the world, for what depends on that. Otherwise it is in the
    /// middle, and only what is around it is told from there.
    is_in_world: bool,
    /// What works on the pose after the graph, if that is what is compared.
    limbs: Option<ground::Limbs>,
}

impl Default for Plan<'_> {
    fn default() -> Self {
        let (most_in_a_file, rounds, steps) = (3, 1, 100);
        Self {
            name: "",
            class: "",
            before: None,
            most_in_a_file,
            rounds,
            steps,
            tolerance: NEAR,
            is_in_world: false,
            limbs: None,
        }
    }
}

/// The graphs that have an object of a class, by their paths below `Meshes`. All files are read only once in a process, as
/// that takes some seconds.
fn graphs_with(behaviors: Behaviors, class: &str) -> Vec<&'static str> {
    static CLASSES: OnceLock<Vec<(&str, BTreeSet<String>)>> = OnceLock::new();
    let classes = CLASSES.get_or_init(|| {
        let paths = behaviors.files().into_iter().filter_map(|path| path.strip_prefix(r"meshes\"));
        let graphs = paths.filter(|path| path.ends_with(".hkx") && !path.contains(r"\animations\"));
        let classes = graphs.filter_map(|path| {
            let data = read(behaviors, path)?;
            let file = Packfile::read(&data).ok()?;
            Some((path, file.objects().map(|object| object.class_name().to_owned()).collect()))
        });
        classes.collect()
    });
    classes.iter().filter(|(_, classes)| classes.contains(class)).map(|(path, _)| *path).collect()
}

/// Runs modifiers of a class alone. `change` changes something more about each.
fn compare_modifiers(plan: &Plan, mut change: impl FnMut(&mut Edited, &Packfile, Object, &mut Random)) -> Happened {
    const SHOWN: usize = 5;
    let game = &mut *game();
    game.behaviors();
    game.leave_bones_alone();
    around::stand_in(game);
    exact::unpack_exactly(game);
    ties::decide(game);
    let mut happened = Happened::nothing(plan.tolerance);
    let mut problems = Vec::new();
    let wanted = env::var("F4_BONE_FILES").unwrap_or_default().to_ascii_lowercase();
    let paths = graphs_with(game.behaviors(), plan.class);
    for path in paths.into_iter().filter(|path| path.contains(&wanted)) {
        let data = read(game.behaviors(), path).unwrap();
        let Ok(file) = Packfile::read(&data) else { continue };
        let of_class =
            |class: &str| -> Vec<Object> { file.objects().filter(|object| object.class_name() == class).collect() };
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
            for round in 0..runs() * plan.rounds {
                let seed = seed_of(path, number, round);
                let mut random = Random::new(seed);
                let before = before.as_ref().map(|all| all[(number + round as usize) % all.len()]);
                let scene = Scene { modifier, before, clip: clips[random.below(clips.len() as u32) as usize] };
                let Some(mut edited) = only(&data, &file, scene) else { continue };
                change(&mut edited, &file, modifier, &mut random);
                let name = format!("{}{seed}", plan.name);
                let changed = edited.finish();
                let plain = only_clip(&data, &file, scene.clip).unwrap();
                let plain = add_project(game.behaviors(), &project, &format!("{name}p"), plain);
                let mut plain = Ours::load(game.behaviors(), &plain, 0).graph;
                let Some((mut ours, mut theirs)) = load(game, &project, &name, changed) else { continue };
                let mut inputs = Inputs::new(&file, scene, &ours.graph, seed);
                let result = match plan.limbs {
                    Some(limbs) => ground::compare(&mut ours, limbs, &mut theirs, &mut inputs, plan, &mut happened),
                    None => compare([&mut ours.graph, &mut plain], &mut theirs, &mut inputs, plan, &mut happened),
                };
                if let Err(problem) = result {
                    let (name, clip) = (text(modifier, "name"), text(scene.clip, "animationName"));
                    problems.push(format!("{path}, {name} over {clip}, seed {seed}: {problem}"));
                }
            }
        }
    }
    println!("{}: {happened:?}", plan.class);
    let count = problems.len();
    problems.truncate(SHOWN);
    assert!(count == 0, "{count} of {} differ:\n{}", happened.modifiers, problems.join("\n\n"));
    // So rare are steps that an error in the last digits decides. More of them would hide something else.
    assert!(happened.nudged <= 1 + happened.steps / 1000, "{happened:?}");
    happened
}

fn leave(_: &mut Edited, _: &Packfile, _: Object, _: &mut Random) {}

#[test]
#[ignore = "needs the game's executable and files"]
fn bodies_twist_as_in_the_game() {
    let classes = [
        ("zt", "hkbTwistModifier", 1, NEAR),
        ("zr", "BSRootTwistModifier", 1, NEAR),
        ("zs", "BSReverseSpineTwistModifier", 8, NEAR),
    ];
    for (name, class, rounds, tolerance) in classes {
        let plan = Plan { name, class, rounds, steps: 60, tolerance, ..Plan::default() };
        let happened = compare_modifiers(&plan, leave);
        assert!(happened.modifiers > 0 && happened.bent > 50, "{class}: {happened:?}");
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn heads_look_at_the_same_things_as_in_the_game() {
    let plan = Plan { name: "zl", class: "BSLookAtModifier", steps: 150, tolerance: LOOKING, ..Plan::default() };
    let happened = compare_modifiers(&plan, leave);
    assert!(happened.modifiers > 15 && happened.bent > 1000, "{happened:?}");
}

/// A pose that was kept is where the bones start from. The graphs that have both modifiers for heads have turned one off.
#[test]
#[ignore = "needs the game's executable and files"]
fn captured_poses_count_as_in_the_game() {
    let captures = [
        ("zcl", "BSLookAtModifier", "BSLookAtCapturePoseModifier", LOOKING),
        ("zcd", "BSDirectAtModifier", "BSDirectAtCapturePoseModifier", FOLLOWING),
    ];
    for (name, class, capture, tolerance) in captures {
        let plan = Plan { name, class, before: Some(capture), rounds: 6, tolerance, ..Plan::default() };
        let happened = compare_modifiers(&plan, |edited, _, modifier, random| {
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

/// Whether a bone has axes that nothing uses, as it has others by their numbers, and that are not at right angles. With
/// these, the next bone can be to the left or to the right by a large angle, and only rounding would say which.
fn has_odd_axes(bone: Object) -> bool {
    let [forward, up] = ["fwdAxisLS", "upAxisLS"].map(|member| match bone.get(member) {
        Some(Value::Vector(axis)) => axis.truncate().normalize_or_zero(),
        _ => panic!("no {member}"),
    });
    let Some(Value::Bool(has_others)) = bone.get("specifyAxesByColor") else { panic!("no kind of axes") };
    has_others && forward.dot(up).abs() > 1e-3
}

/// Settings that no file of the game has together.
#[test]
#[ignore = "needs the game's executable and files"]
fn other_settings_do_the_same_as_in_the_game() {
    let plan = |name, class, tolerance| Plan { name, class, most_in_a_file: 2, tolerance, ..Plan::default() };
    let happened = compare_modifiers(&plan("zot", "hkbTwistModifier", NEAR), |edited, _, twist, random| {
        flip(edited, twist, &["isAdditive"], random);
        edited.put(place(twist, "setAngleMethod"), &[random.below(2) as u8]);
        edited.put(place(twist, "rotationAxisCoordinates"), &[random.below(3) as u8]);
        edited.put(place(twist, "twistAngle"), &random.between(-90.0, 90.0).to_le_bytes());
    });
    assert!(happened.bent > 500, "{happened:?}");
    let happened = compare_modifiers(&plan("zol", "BSLookAtModifier", LOOKING), |edited, _, look, random| {
        let flags =
            ["useIndividualLimitAngles", "continueLookOutsideOfLimit", "useBoneGains", "clampAdditive", "additive"];
        flip(edited, look, &flags, random);
        flip(edited, look, &flags, random);
        edited.put(place(look, "characterType"), &[random.below(2) as u8]);
        for bone in objects(look, "bones") {
            let member = ["rotateAboutAxes", "specifyAxesByColor"][random.below(2) as usize];
            if member == "rotateAboutAxes" || !has_odd_axes(bone) {
                flip(edited, bone, &[member], random);
            }
            edited.put(place(bone, "limitAngleDegrees"), &random.between(5.0, 60.0).to_le_bytes());
        }
    });
    assert!(happened.bent > 500, "{happened:?}");
    let happened = compare_modifiers(&plan("zod", "BSDirectAtModifier", FOLLOWING), |edited, _, direct, random| {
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
    let plan = Plan { name: "zd", class: "BSDirectAtModifier", steps: 150, tolerance: FOLLOWING, ..Plan::default() };
    let happened = compare_modifiers(&plan, leave);
    assert!(happened.modifiers > 15 && happened.bent > 1000, "{happened:?}");
}

/// Loose bones, with the settings of the files and with others.
#[test]
#[ignore = "needs the game's executable and files"]
fn loose_bones_swing_as_in_the_game() {
    let class = "hkbJigglerModifier";
    let plan = Plan { name: "zj", class, rounds: 2, tolerance: SWINGING, is_in_world: true, ..Plan::default() };
    let happened = compare_modifiers(&plan, leave);
    assert!(happened.modifiers > 5 && happened.bent > 100, "{happened:?}");
    let plan = Plan { name: "zoj", rounds: 4, ..plan };
    let happened = compare_modifiers(&plan, |edited, _, jiggle, random| {
        for group in objects(jiggle, "jigglerGroups") {
            // Of people and the swarm, bones swing that are where their parent is. Only rounding would say where to turn it,
            // and no file of the game lets these turn.
            let can_turn = matches!(group.get("rotateBonesForSkinning"), Some(Value::Bool(true)));
            let flags = ["propagateToChildren", "affectSiblings", "rotateBonesForSkinning"];
            for flag in flags.into_iter().take(if can_turn { 3 } else { 2 }) {
                edited.put(place(group, flag), &[random.below(2) as u8]);
            }
            for (member, [low, high]) in [("maxElongation", [0.0, 1.0]), ("maxCompression", [0.0, 0.9])] {
                edited.put(place(group, member), &random.between(low, high).to_le_bytes());
            }
        }
    });
    assert!(happened.bent > 1000, "{happened:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn sides_and_limbs_are_swapped_as_in_the_game() {
    let plan = Plan { name: "zm", class: "hkbMirrorModifier", ..Plan::default() };
    let happened = compare_modifiers(&plan, |edited, _, mirror, random| {
        edited.put(place(mirror, "isAdditive"), &[random.below(2) as u8]);
    });
    assert!(happened.bent > 1000, "{happened:?}");
    let happened = compare_modifiers(&Plan { name: "zi", class: "BSLimbCycleModifier", rounds: 4, ..plan }, leave);
    assert!(happened.bent > 100, "{happened:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn what_flies_lands_and_passes_as_in_the_game() {
    let plan = Plan {
        name: "zw",
        class: "BSTweenerModifier",
        rounds: 6,
        tolerance: SWINGING,
        is_in_world: true,
        ..Plan::default()
    };
    let happened = compare_modifiers(&plan, |edited, file, _, random| {
        let values = first(file, "hkbVariableValueSet").unwrap();
        let count = values.get("quadVariableValues").unwrap().as_list().unwrap().iter().count();
        for index in 0..count {
            // Each can be a place or a rotation.
            let value = Quat::from_rotation_z(random.between(-3.0, 3.0)) * random.between(0.999, 1.001);
            let bytes: Vec<u8> = value.to_array().iter().flat_map(|number| number.to_le_bytes()).collect();
            edited.put(first_item(values, "quadVariableValues") + index * bytes.len(), &bytes);
        }
    });
    assert!(happened.modifiers > 0, "{happened:?}");
    let plan = Plan { name: "zp", class: "BSPassByTargetTriggerModifier", rounds: 24, ..plan };
    let happened = compare_modifiers(&plan, |edited, _, pass, _| {
        edited.put(place(pass, "radius"), &150.0_f32.to_le_bytes());
    });
    assert!(happened.events > 4, "{happened:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn bodies_are_shifted_as_in_the_game() {
    let plan = Plan { name: "zf", class: "BSOffsetAnimationGenerator", rounds: 3, ..Plan::default() };
    let happened = compare_modifiers(&plan, leave);
    assert!(happened.modifiers > 3 && happened.bent > 1000, "{happened:?}");
}

/// The modifiers only say how feet stand. That happens after the graph, on ground that is made up.
#[test]
#[ignore = "needs the game's executable and files"]
fn feet_stand_on_the_ground_as_in_the_game() {
    let plan = Plan {
        name: "zg",
        class: "hkbFootIkControlsModifier",
        rounds: 4,
        steps: 150,
        tolerance: STANDING,
        limbs: Some(ground::Limbs::Feet),
        ..Plan::default()
    };
    let happened = compare_modifiers(&plan, leave);
    assert!(happened.modifiers > 20 && happened.bent > 5000, "{happened:?}");
}

/// The modifier before the one for hands says which bone they can hold.
#[test]
#[ignore = "needs the game's executable and files"]
fn hands_hold_on_as_in_the_game() {
    let plan = Plan {
        name: "zh",
        class: "hkbHandIkControlsModifier",
        before: Some("hkbGetHandleOnBoneModifier"),
        rounds: 8,
        steps: 150,
        tolerance: HOLDING,
        limbs: Some(ground::Limbs::Hands),
        ..Plan::default()
    };
    let happened = compare_modifiers(&plan, leave);
    assert!(happened.modifiers > 8 && happened.bent > 1000, "{happened:?}");
}
