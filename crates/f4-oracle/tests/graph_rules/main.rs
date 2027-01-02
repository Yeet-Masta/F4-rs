//! Modifiers that set variables and send events, each alone in a graph, beside the game's own.
//!
//! Graphs of the owner are changed so that one modifier is all that they have. The game loads them like any other, and
//! both sides get the same random events, variables and steps of time. After each step, the events that came out and all
//! variables have to be the same, bit for bit.
//!
//! What is sampled can be compared in full with `F4_ALL_RULES`.

mod edited;
mod tween;

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
};

use f4_animation::graph::{Graph, Project};
use f4_core::random::Random;
use f4_formats::hkx::{Object, Packfile, Value};
use f4_oracle::{
    game::{Game, game},
    havok::{Behaviors, Character},
};

use self::edited::{Edited, Holder, driven, first, linked, names, objects, only, place, text, walk};

/// The modifiers that set variables or send events.
const RULES: [&str; 16] = [
    "BSAssignVariablesModifier",
    "BSEventEveryNEventsModifier",
    "BSEventOnDeactivateModifier",
    "BSEventOnFalseToTrueModifier",
    "BSGetTimeStepModifier",
    "BSInterpValueModifier",
    "BSIsActiveModifier",
    "BSModifyOnceModifier",
    "BSRandomAlarmModifier",
    "BSSpeedSamplerModifier",
    "BSTimerModifier",
    "hkbDampingModifier",
    "hkbEvaluateExpressionModifier",
    "hkbEventDrivenModifier",
    "hkbEventsFromRangeModifier",
    "hkbTimerModifier",
];

/// The character that all graphs are for.
const CHARACTER: &str = r"Actors\Character";

fn read(behaviors: Behaviors, path: &str) -> Option<Vec<u8>> {
    behaviors.file(&format!(r"Meshes\{path}"))
}

/// Puts the same character into a folder of its own, with another graph.
fn add_project(behaviors: Behaviors, folder: &str, graph: Vec<u8>) -> String {
    let project = read(behaviors, &format!(r"{CHARACTER}\RaiderProject.hkx")).unwrap();
    let parsed = Packfile::read(&project).unwrap();
    let characters = first(&parsed, "hkbProjectStringData").unwrap().get("characterFilenames").unwrap();
    let Some(Value::Text(Some(character))) = characters.as_list().unwrap().get(0) else { panic!("no character") };
    let data = read(behaviors, &format!(r"{CHARACTER}\{character}")).unwrap();
    let parsed = Packfile::read(&data).unwrap();
    let strings = first(&parsed, "hkbCharacterStringData").unwrap();
    let add = |path: &str, contents| behaviors.add_file(&format!(r"Meshes\{folder}\{path}"), contents);
    // The file names what the skeleton was made from, which ends with `.HKT`.
    let rig = format!("{}.hkx", text(strings, "rigName").rsplit_once('.').unwrap().0);
    add(&rig, read(behaviors, &format!(r"{CHARACTER}\{rig}")).unwrap());
    add(&text(strings, "behaviorFilename"), graph);
    add(&character, data.clone());
    let path = format!(r"{folder}\Project.hkx");
    add("Project.hkx", project.clone());
    path
}

/// What is sent and set during a run.
struct Inputs {
    random: Random,
    /// All events of the graph, and those that the modifier waits for.
    events: Vec<String>,
    wanted: Vec<String>,
    /// The variables that the modifier reads, and whether each has a fraction.
    variables: Vec<(String, bool)>,
}

impl Inputs {
    fn take<'a, T>(random: &mut Random, from: &'a [T]) -> Option<&'a T> {
        if from.is_empty() { None } else { from.get(random.below(from.len() as u32) as usize) }
    }

    fn event(&mut self) -> Option<String> {
        match self.random.below(6) {
            0 => Self::take(&mut self.random, &self.events).cloned(),
            1 | 2 => Self::take(&mut self.random, &self.wanted).cloned(),
            _ => None,
        }
    }

    /// The bits of a number, most of them in the range that graphs use, and some far outside of it.
    fn real(&mut self) -> f32 {
        const SPECIAL: [f32; 10] = [0.0, -0.0, 1.0, -1.0, 0.5, 20.0, 1e-9, -3e9, 1e20, 128.0];
        match self.random.below(5) {
            0 => SPECIAL[self.random.below(SPECIAL.len() as u32) as usize],
            1 => self.random.between(-200.0, 200.0),
            2 => self.random.between(-20.0, 20.0),
            _ => self.random.between(-2.0, 2.0),
        }
    }

    fn integer(&mut self) -> i32 {
        const SPECIAL: [i32; 7] = [-1, 127, 128, 255, 40_000, i32::MIN, i32::MAX];
        match self.random.below(6) {
            0 => SPECIAL[self.random.below(SPECIAL.len() as u32) as usize],
            _ => self.random.below(5) as i32,
        }
    }

    fn seconds(&mut self) -> f32 {
        const STEPS: [f32; 6] = [1.0 / 30.0, 1.0 / 60.0, 1.0 / 144.0, 0.1, 0.7, 0.0];
        STEPS[self.random.below(STEPS.len() as u32) as usize]
    }
}

/// Whether all modifiers in it set variables or send events.
fn is_rule(object: Object) -> bool {
    let mut is_rule = RULES.contains(&object.class_name());
    walk(object, &mut |part| is_rule &= !part.is_a("hkbNode") || RULES.contains(&part.class_name()));
    is_rule
}

/// The events and variables that an object names by their numbers, and those in its expressions.
fn inputs(file: &Packfile, modifier: Object, holder: Holder, ours: &Graph, seed: u32) -> Inputs {
    let (events, variables) = (names(file, "eventNames"), names(file, "variableNames"));
    let (mut wanted, mut read) = (BTreeSet::new(), BTreeSet::new());
    if holder == Holder::Events {
        let driven = driven(file).unwrap();
        for member in ["activateEventId", "deactivateEventId"] {
            let event = driven.get(member).unwrap().as_integer().unwrap();
            wanted.insert(events[usize::try_from(event).unwrap()].clone());
        }
    }
    walk(modifier, &mut |part| {
        for (member, value) in part.members() {
            let name = member.name.to_ascii_lowercase();
            if (name == "id" || name.ends_with("eventid"))
                && let Some(event) = value.as_integer().and_then(|number| events.get(usize::try_from(number).ok()?))
            {
                wanted.insert(event.clone());
            }
        }
        if part.class_name() == "hkbVariableBindingSetBinding"
            && let Some(number) = part.get("variableIndex").unwrap().as_integer()
            && let Some(name) = variables.get(number as usize)
        {
            read.insert(name.clone());
        }
        if part.class_name() == "hkbExpressionData" {
            let expression = text(part, "expression");
            read.extend(variables.iter().filter(|name| !name.is_empty() && expression.contains(*name)).cloned());
        }
    });
    let reals: BTreeMap<_, _> = ours.variables().map(|(name, is_real)| (name.to_ascii_lowercase(), is_real)).collect();
    let variables = read.into_iter().filter_map(|name| Some((name.clone(), *reals.get(&name.to_ascii_lowercase())?)));
    Inputs { random: Random::new(seed), variables: variables.collect(), wanted: wanted.into_iter().collect(), events }
}

/// How much was compared, as nothing would be shown if nothing happened.
#[derive(Debug, Default)]
struct Happened {
    modifiers: usize,
    events: usize,
    changes: usize,
    /// Variables that an expression set to something outside of the limits that the file has for them.
    beyond_limits: usize,
}

/// How many variables that the expressions of a modifier have just set are outside of their limits in the file.
fn beyond_limits(file: &Packfile, modifier: Object, graph: &Graph) -> usize {
    let limits = objects(first(file, "hkbBehaviorGraphData").unwrap(), "variableBounds").into_iter().map(|limits| {
        ["min", "max"].map(|member| {
            let Some(Value::Struct(value)) = limits.get(member) else { panic!("no {member}") };
            f32::from_bits(value.get("value").unwrap().as_integer().unwrap() as u32)
        })
    });
    let limits: BTreeMap<_, _> = names(file, "variableNames").into_iter().zip(limits).collect();
    let texts = linked(modifier, "expressions").map(|list| objects(list, "expressionsData")).unwrap_or_default();
    let targets =
        texts.into_iter().filter_map(|data| Some(text(data, "expression").split_once('=')?.0.trim().to_owned()));
    let is_real = |name: &String| graph.variables().any(|(other, is_real)| is_real && other.eq_ignore_ascii_case(name));
    let is_beyond = |name: &String| {
        let value = graph.real(name).unwrap();
        limits.get(name).is_some_and(|[low, high]| value < *low || value > *high)
    };
    targets.filter(|name| is_real(name) && is_beyond(name)).count()
}

/// Lets both graphs run with the same inputs, and gives what differs first.
fn compare(
    ours: &mut Graph,
    theirs: &mut Character,
    inputs: &mut Inputs,
    steps: usize,
    happened: &mut Happened,
) -> Result<(), String> {
    const SHOWN: usize = 12;
    let variables: Vec<_> = ours.variables().map(|(name, _)| name.to_owned()).collect();
    let mut values: Vec<_> = variables.iter().map(|name| ours.integer(name)).collect();
    let mut log = Vec::new();
    happened.modifiers += 1;
    for step in 0..steps {
        if let Some(event) = inputs.event() {
            log.push(format!("{step}: send {event}"));
            let used = [ours.send(&event), theirs.send(&event)];
            if used[0] != used[1] {
                return Err(format!("used by us and by the game: {used:?}\n{}", log.join("\n")));
            }
        }
        for _ in 0..inputs.random.below(3) {
            let Some((name, is_real)) = Inputs::take(&mut inputs.random, &inputs.variables).cloned() else { break };
            let are_set = if is_real {
                let value = inputs.real();
                log.push(format!("{step}: set {name} {value:?}"));
                [ours.set_real(&name, value), theirs.set_real(&name, value)]
            } else {
                let value = inputs.integer();
                log.push(format!("{step}: set {name} {value}"));
                [ours.set_integer(&name, value), theirs.set_integer(&name, value)]
            };
            assert_eq!(are_set, [true; 2], "{name}");
        }
        let seconds = inputs.seconds();
        log.push(format!("{step}: {seconds} seconds"));
        let our_events: Vec<_> = ours.step(seconds).into_iter().map(|event| (event.name, event.payload)).collect();
        let their_events: Vec<_> = theirs.step(seconds).into_iter().map(|event| (event.name, event.payload)).collect();
        let lower = |events: &[(String, String)]| format!("{events:?}").to_ascii_lowercase();
        let mut problem = None;
        if lower(&our_events) != lower(&their_events) {
            problem = Some(format!("events: {our_events:?} instead of {their_events:?}"));
        }
        for (name, value) in variables.iter().zip(&mut values) {
            let (our_value, their_value) = (ours.integer(name), theirs.integer(name));
            if our_value != their_value {
                let real = [ours.real(name), theirs.real(name)];
                problem.get_or_insert(format!("{name}: {our_value:?} instead of {their_value:?}, or {real:?}"));
            }
            happened.changes += usize::from(std::mem::replace(value, our_value) != our_value);
        }
        happened.events += our_events.len();
        if let Some(problem) = problem {
            return Err(format!("{problem}\nafter\n{}", log[log.len().saturating_sub(SHOWN)..].join("\n")));
        }
    }
    Ok(())
}

/// Loads a changed graph in both, with the same dice.
fn load<'a>(game: &'a mut Game, folder: &str, graph: Vec<u8>) -> (Graph, Character<'a>) {
    const SEED: u32 = 77;
    // What starts them for the first time may throw dice as well.
    let path = add_project(game.behaviors(), folder, graph);
    let dice = game.random(SEED).number();
    let behaviors = game.behaviors();
    let theirs = behaviors.character(&path).unwrap_or_else(|| panic!("the game refuses {folder}"));
    let ours = Project::load(&path, &mut |path: &str| Ok(read(behaviors, path)));
    (Graph::new(&ours.unwrap_or_else(|error| panic!("{folder}: {error}")), dice), theirs)
}

/// The paths of all graphs below `Meshes`.
fn graphs(behaviors: Behaviors) -> Vec<&'static str> {
    let paths = behaviors.files().into_iter().filter(|path| path.ends_with(".hkx") && !path.contains(r"\animations\"));
    paths.filter_map(|path| path.strip_prefix(r"meshes\")).collect()
}

fn compares_all() -> bool {
    env::var_os("F4_ALL_RULES").is_some()
}

/// Which modifiers to run, and how.
struct Plan<'a> {
    /// What the folders of the changed files begin with.
    name: &'a str,
    classes: &'a [&'a str],
    /// How many modifiers of each class there are at most, in all files and in each, and how often each of them runs.
    most: usize,
    most_in_a_file: usize,
    rounds: usize,
    steps: usize,
    holder: Holder,
}

const SAMPLE: Plan =
    Plan { name: "", classes: &RULES, most: 16, most_in_a_file: 2, rounds: 1, steps: 200, holder: Holder::Graph };

/// Runs modifiers alone. `change` changes something more about each.
fn compare_rules(
    plan: &Plan,
    mut change: impl FnMut(&mut Edited, &Packfile, Object, &mut Random),
) -> BTreeMap<&'static str, Happened> {
    const SHOWN: usize = 6;
    let game = &mut *game();
    let mut happened: BTreeMap<&str, Happened> = BTreeMap::new();
    let mut problems = Vec::new();
    let mut seed = 0;
    for path in graphs(game.behaviors()) {
        let data = read(game.behaviors(), path).unwrap();
        let file = Packfile::read(&data).unwrap();
        let mut in_this_file: BTreeMap<&str, usize> = BTreeMap::new();
        let wanted = file.objects().filter(|object| plan.classes.contains(&object.class_name()) && is_rule(*object));
        for modifier in wanted.flat_map(|modifier| std::iter::repeat_n(modifier, plan.rounds)) {
            let class = modifier.class().unwrap().name;
            let of_class = happened.entry(class).or_default();
            let in_this_file = in_this_file.entry(class).or_default();
            let is_enough = of_class.modifiers >= plan.most || *in_this_file >= plan.most_in_a_file;
            if is_enough && !compares_all() {
                continue;
            }
            let Some(mut edited) = only(&data, &file, modifier, plan.holder) else { continue };
            *in_this_file += 1;
            seed += 1;
            change(&mut edited, &file, modifier, &mut Random::new(seed));
            let data = edited.finish();
            let (mut ours, mut theirs) = load(game, &format!("{}{seed}", plan.name), data.clone());
            let file = Packfile::read(&data).unwrap();
            let modifier = file.objects().find(|object| object.place() == modifier.place()).unwrap();
            let mut inputs = inputs(&file, modifier, plan.holder, &ours, seed);
            if let Err(problem) = compare(&mut ours, &mut theirs, &mut inputs, plan.steps, of_class) {
                let texts = linked(modifier, "expressions").map(|list| objects(list, "expressionsData"));
                let texts: Vec<_> = texts.into_iter().flatten().map(|data| text(data, "expression")).collect();
                problems.push(format!("{path}, {class} {} {texts:?}: {problem}", text(modifier, "name")));
            }
            of_class.beyond_limits += beyond_limits(&file, modifier, &ours);
        }
    }
    for (class, happened) in &happened {
        println!("{class}: {happened:?}");
    }
    let shown = problems.iter().take(SHOWN).cloned().collect::<Vec<_>>().join("\n\n");
    assert!(problems.is_empty(), "{} differ:\n{shown}", problems.len());
    happened
}

#[test]
#[ignore = "needs the game's executable and files"]
fn each_modifier_alone_acts_as_in_the_game() {
    let happened = compare_rules(&Plan { name: "Alone", ..SAMPLE }, |_, _, _, _| {});
    assert_eq!(happened.len(), RULES.len());
}

/// Two alarms that a variable turns on and off. Only one of them rings again.
#[test]
#[ignore = "needs the game's executable and files"]
fn alarms_that_were_off_ring_again_as_in_the_game() {
    const ALARMS: [(&str, &str, &str, [usize; 4]); 2] = [
        (r"actors\dogmeat\behaviors\dogmeatdefault.hkx", "SignalWalkChangeMod", "bWalkForwardRandomize", [1, 0, 0, 0]),
        (
            r"actors\character\behaviors\weaponbehavior.hkx",
            "StaggerExitAnimationDriven_TimerMod",
            "IsPlayer",
            [1, 0, 1, 0],
        ),
    ];
    /// Longer than either alarm takes.
    const SECONDS: f32 = 5.0;
    let game = &mut *game();
    for (number, (path, name, switch, expected)) in ALARMS.into_iter().enumerate() {
        let data = read(game.behaviors(), path).unwrap();
        let file = Packfile::read(&data).unwrap();
        let alarm = file.objects().find(|object| is_rule(*object) && text(*object, "name") == name).unwrap();
        let graph = only(&data, &file, alarm, Holder::Graph).unwrap().finish();
        let (mut ours, mut theirs) = load(game, &format!("Alarm{number}"), graph);
        let rings = [1, 0, 1, 1].map(|is_on| {
            assert!(ours.set_integer(switch, is_on) && theirs.set_integer(switch, is_on));
            [ours.step(SECONDS).len(), theirs.step(SECONDS).len()]
        });
        assert_eq!(rings, expected.map(|count| [count; 2]), "{name}");
    }
}

/// What a modifier does when it ends, and that it forgets what it knew.
#[test]
#[ignore = "needs the game's executable and files"]
fn modifiers_begin_and_end_as_in_the_game() {
    let happened = compare_rules(&Plan { name: "Driven", most: 12, holder: Holder::Events, ..SAMPLE }, |_, _, _, _| {});
    assert!(happened["BSEventOnDeactivateModifier"].events > 50);
}

/// Gives the numbers of a modifier other values, also some that make no sense.
fn change_numbers(edited: &mut Edited, object: Object, random: &mut Random) {
    for (member, value) in object.members() {
        let at = place(object, member.name);
        match value {
            Value::Real(_) => {
                let limits = if random.below(2) == 0 { (-0.2, 2.0) } else { (-20.0, 20.0) };
                edited.put(at, &random.between(limits.0, limits.1).to_le_bytes());
            }
            Value::Bool(_) => edited.put(at, &[random.below(2) as u8]),
            Value::Signed(_) if member.name == "eventMode" => {
                let modes = if object.class_name() == "hkbExpressionData" { 4 } else { 2 };
                edited.put(at, &[random.below(modes) as u8]);
            }
            Value::Signed(_) if member.name.contains("umberOfEvents") => {
                edited.put(at, &(random.below(9) as i8 - 2).to_le_bytes());
            }
            Value::Signed(_) if member.name.starts_with("int") => edited.put(at, &random.number().to_le_bytes()),
            Value::Link(Some(list)) if ["eventRanges", "expressions"].contains(&member.name) => {
                change_numbers(edited, list, random);
            }
            Value::List(list) => {
                for item in
                    list.iter().filter_map(|item| if let Value::Struct(part) = item { Some(part) } else { None })
                {
                    change_numbers(edited, item, random);
                }
            }
            _ => {}
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn modifiers_with_made_up_numbers_act_as_in_the_game() {
    compare_rules(&Plan { name: "Numbers", ..SAMPLE }, |edited, _, modifier, random| {
        change_numbers(edited, modifier, random);
    });
}

/// Makes up expressions from the names of variables.
struct Author<'a> {
    random: &'a mut Random,
    names: &'a [String],
}

impl Author<'_> {
    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.random.below(from.len() as u32) as usize]
    }

    fn operand(&mut self, depth: u32) -> String {
        const NUMBERS: [&str; 10] = ["0", "1", "2.5", ".5", "30", "0.0", "100.25", "3.", "7", "1000"];
        const FUNCTIONS: [(&str, u32); 27] = [
            ("rand01", 0),
            ("sin", 1),
            ("sind", 1),
            ("cos", 1),
            ("cosd", 1),
            ("asin", 1),
            ("asind", 1),
            ("acos", 1),
            ("acosd", 1),
            ("sqrt", 1),
            ("fabs", 1),
            ("ceil", 1),
            ("floor", 1),
            ("sqrtInverse", 1),
            ("deg2rad", 1),
            ("rad2deg", 1),
            ("sign", 1),
            ("pow", 2),
            ("max", 2),
            ("min", 2),
            ("randRange", 2),
            ("atan2", 2),
            ("atan2d", 2),
            ("clamp", 3),
            ("lerp", 3),
            ("cond", 3),
            ("clerp", 5),
        ];
        let sign = self.pick(&["", "", "", "-", "!", "+", "- "]);
        let operand = match self.random.below(if depth == 0 { 4 } else { 8 }) {
            0 | 1 => self.pick(&NUMBERS).to_owned(),
            2 | 3 => self.names[self.random.below(self.names.len() as u32) as usize].clone(),
            4 | 5 => {
                let (name, count) = FUNCTIONS[self.random.below(FUNCTIONS.len() as u32) as usize];
                if count == 0 && self.random.below(2) == 0 {
                    return format!("{sign}{name}");
                }
                let arguments: Vec<_> = (0..count).map(|_| self.expression(depth - 1)).collect();
                format!("{name}{}{})", self.pick(&["(", "( ", " ("]), arguments.join(self.pick(&[",", ", ", " , "])))
            }
            _ => format!("({})", self.expression(depth - 1)),
        };
        format!("{sign}{operand}")
    }

    fn expression(&mut self, depth: u32) -> String {
        const OPERATORS: [&str; 13] = ["+", "-", "*", "/", "%", "<", ">", "<=", ">=", "==", "!=", "&&", "||"];
        let mut text = self.operand(depth);
        for _ in 0..self.random.below(3) {
            let space = self.pick(&["", " "]);
            let operator = self.pick(&OPERATORS);
            // The game crashes if the rest is that of a division by 0.
            let operand =
                if operator == "%" { self.pick(&["1", "2", "7.9", "360"]).to_owned() } else { self.operand(depth) };
            text += &format!("{space}{operator}{space}{operand}");
        }
        text
    }

    /// An expression with a mistake now and then.
    fn write(&mut self) -> String {
        let mut text = self.expression(3);
        // A mistake beside a `%` could make a 0 of what comes after it.
        if self.random.below(8) == 0 && !text.contains('%') {
            let place = self.random.below(text.len() as u32) as usize;
            if text.is_char_boundary(place) {
                text.insert_str(place, self.pick(&["(", ")", ",", "=", "&", " ", "x", "5", "!", "."]));
            }
        }
        text
    }
}

/// The number that stands for variables with a fraction. Higher ones are no numbers.
const REAL: i64 = 4;

/// The variables of a file that are numbers, each with its kind.
fn numbers(file: &Packfile) -> Vec<(String, i64)> {
    let infos = objects(first(file, "hkbBehaviorGraphData").unwrap(), "variableInfos");
    let kinds = infos.into_iter().map(|info| {
        let Some(Value::Struct(kind)) = info.get("type") else {
            return info.get("type").unwrap().as_integer().unwrap();
        };
        kind.get("type").unwrap().as_integer().unwrap()
    });
    let all = names(file, "variableNames").into_iter().zip(kinds);
    all.filter(|(name, kind)| *kind <= REAL && !name.is_empty()).collect()
}

const EXPRESSIONS: Plan =
    Plan { classes: &["hkbEvaluateExpressionModifier"], most: usize::MAX, most_in_a_file: usize::MAX, ..SAMPLE };

/// Gives a modifier other expressions.
fn change_expressions(edited: &mut Edited, modifier: Object, mut write: impl FnMut() -> String) {
    for data in objects(linked(modifier, "expressions").unwrap(), "expressionsData") {
        edited.set_text(place(data, "expression"), &write());
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn all_expressions_of_the_files_act_as_in_the_game() {
    let happened = compare_rules(&Plan { name: "Expressions", ..EXPRESSIONS }, |_, _, _, _| {});
    // Files have limits for variables, but they do not count.
    assert!(happened[EXPRESSIONS.classes[0]].beyond_limits > 20);
}

/// The conditions of transitions in all files, with the variables in each and their kinds.
fn conditions(behaviors: Behaviors) -> Vec<(String, Vec<(String, i64)>)> {
    let mut all = Vec::new();
    for path in graphs(behaviors) {
        let data = read(behaviors, path).unwrap();
        let file = Packfile::read(&data).unwrap();
        for condition in file.objects().filter(|object| object.class_name() == "hkbExpressionCondition") {
            let text = text(condition, "expression");
            let mut used: Vec<_> = numbers(&file).into_iter().filter(|(name, _)| text.contains(name)).collect();
            used.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
            all.push((text, used));
        }
    }
    all
}

/// Conditions are in graphs that do not always get to them, so modifiers work them out here, with other variables of the
/// same kinds.
#[test]
#[ignore = "needs the game's executable and files"]
fn all_conditions_of_the_files_are_true_when_they_are_in_the_game() {
    let conditions = conditions(game().behaviors());
    assert!(conditions.len() >= 40, "only {} conditions", conditions.len());
    let mut left = conditions.iter();
    let plan = Plan { name: "Conditions", most: conditions.len(), ..EXPRESSIONS };
    compare_rules(&plan, |edited, file, modifier, _| {
        let mut numbers = numbers(file);
        // Names that are a part of others come after them.
        numbers.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
        let target = numbers.iter().find(|(_, kind)| *kind == REAL).unwrap();
        change_expressions(edited, modifier, || {
            let Some((text, used)) = left.next() else { return "nothing".into() };
            let mut text = text.clone();
            let mut others = numbers.iter().filter(|other| *other != target);
            for (name, kind) in used {
                let (other, _) = others.find(|(_, other)| other == kind).expect("there are enough variables");
                text = text.replace(name, &other.to_ascii_uppercase());
            }
            for (other, _) in &numbers {
                text = text.replace(&other.to_ascii_uppercase(), other);
            }
            format!("{} = {text}", target.0)
        });
    });
    assert!(left.next().is_none(), "some conditions are left");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn made_up_expressions_have_the_same_value_as_in_the_game() {
    compare_rules(&Plan { name: "MadeUp", rounds: 3, steps: 40, ..EXPRESSIONS }, |edited, file, modifier, random| {
        let names: Vec<_> = numbers(file).into_iter().map(|(name, _)| name).collect();
        let events = names_of_events(file);
        let mut author = Author { random, names: &names };
        change_expressions(edited, modifier, || {
            if author.random.below(4) == 0 {
                let event = &events[author.random.below(events.len() as u32) as usize];
                return format!("{event} if ({})", author.write());
            }
            let target = &names[author.random.below(names.len() as u32) as usize];
            format!("{target} = {}", author.write())
        });
    });
}

fn names_of_events(file: &Packfile) -> Vec<String> {
    names(file, "eventNames").into_iter().filter(|name| !name.is_empty()).collect()
}
