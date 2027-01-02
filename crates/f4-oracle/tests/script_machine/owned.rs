//! The scripts of the owner's game: all are linked, and many of their functions run.

use std::collections::{HashMap, HashSet};

use f4_core::name::Name;
use f4_formats::script::{Access, Function, Object, Operation, Script, Value};
use f4_oracle::{
    data,
    game::{Game, game},
};

use super::both::{Argument, Both, files_by_name};

/// All compiled scripts in the archives, by class. What is in several archives is taken from the first one.
fn scripts() -> Vec<(String, Vec<u8>)> {
    let mut found = HashMap::new();
    for (_, archive) in data::archives() {
        for entry in archive.entries() {
            let path = data::path_of(entry).to_lowercase().replace('\\', "/");
            if path.ends_with(".pex") {
                let data = archive.read(entry).unwrap();
                let class = Script::read(&data).unwrap().objects[0].name.to_lowercase();
                found.entry(class).or_insert(data);
            }
        }
    }
    let mut found: Vec<_> = found.into_iter().collect();
    found.sort();
    assert!(found.len() > 3000, "only {} scripts", found.len());
    found
}

#[test]
#[ignore = "needs the game's executable and files"]
fn every_script_links() {
    let scripts = scripts();
    let mut game = game();
    let mut both = Both::new(&mut game, scripts.clone(), &[]);
    let (mut differences, mut unusable) = (Vec::new(), Vec::new());
    for (class, _) in &scripts {
        match both.link(class) {
            Ok(true) => {}
            Ok(false) => unusable.push(class),
            Err(difference) => differences.push(difference),
        }
    }
    println!("{} scripts; not usable: {unusable:#?}", scripts.len());
    assert!(differences.is_empty(), "{} differ:\n{}", differences.len(), differences.join("\n"));
}

/// What a function calls.
enum Called {
    /// Something of an object, by its name.
    OfObject(Name),
    /// A function of a class.
    Global(Name, Name),
}

/// What a function calls, or nothing if it has a loop. Without the game behind it, many loops never end.
fn calls(function: &Function) -> Option<Vec<Called>> {
    let mut called = Vec::new();
    for instruction in &function.code {
        let name = |index: usize| match instruction.arguments[index] {
            Value::Text(name) | Value::Variable(name) => name,
            ref other => panic!("{other:?} is no name"),
        };
        match instruction.operation {
            Operation::Jump | Operation::JumpIf | Operation::JumpUnless => {
                if let Some(Value::Int(..=0)) = instruction.arguments.last() {
                    return None;
                }
            }
            Operation::CallStatic => called.push(Called::Global(name(0), name(1))),
            Operation::CallMethod | Operation::CallParent | Operation::GetProperty | Operation::SetProperty => {
                called.push(Called::OfObject(name(0)));
            }
            _ => {}
        }
    }
    Some(called)
}

/// Finds functions that are sure to end: neither they nor what they call have a loop or call themselves.
///
/// The object that a test runs is the only one that there is. So whatever calls a function of an object calls one of
/// its class or of a parent, or none at all.
struct Ends<'a> {
    classes: &'a HashMap<Name, &'a Object>,
    /// The functions of the object, of all its parents and states, and those of properties, by name.
    of_object: HashMap<Name, Vec<&'a Function>>,
    /// What was found out. Nothing stands for a function that is being looked at.
    known: HashMap<*const Function, Option<bool>>,
}

impl<'a> Ends<'a> {
    fn new(classes: &'a HashMap<Name, &'a Object>, class: &'a Object) -> Self {
        let mut of_object: HashMap<_, Vec<_>> = HashMap::new();
        let family = std::iter::successors(Some(class), |class| classes.get(&class.parent).copied());
        for class in family.chain(classes.get(&Name::new("ScriptObject")).copied()) {
            for (name, function) in class.states.iter().flat_map(|state| &state.functions) {
                of_object.entry(*name).or_default().push(function);
            }
            for property in &class.properties {
                if let Access::Functions { get, set } = &property.access {
                    let functions = get.iter().chain(set).map(|function| &**function);
                    of_object.entry(property.name).or_default().extend(functions);
                }
            }
        }
        Self { classes, of_object, known: HashMap::new() }
    }

    fn does(&mut self, function: &'a Function) -> bool {
        if let Some(known) = self.known.insert(function, None) {
            self.known.insert(function, known);
            return known.unwrap_or(false);
        }
        let ends = calls(function).is_some_and(|called| {
            called.iter().all(|called| match called {
                Called::OfObject(name) => {
                    let functions = self.of_object.get(name).cloned().unwrap_or_default();
                    functions.into_iter().all(|function| self.does(function))
                }
                Called::Global(class, name) => {
                    let states = self.classes.get(class).map_or(&[][..], |class| &class.states);
                    let found = states.iter().flat_map(|state| &state.functions).find(|(found, _)| found == name);
                    found.is_none_or(|(_, function)| self.does(function))
                }
            })
        });
        self.known.insert(function, Some(ends));
        ends
    }
}

/// Values for all parameters. What is no plain value gets nothing.
fn arguments(function: &Function, round: usize) -> Vec<Argument> {
    const VALUES: [(i32, f32, bool, &str); 2] = [(1, 2.5, true, "3 dogs"), (0, -0.25, false, "")];
    let (integer, number, yes, text) = VALUES[round];
    let argument = |kind: &str| match &*kind.to_lowercase() {
        "int" => Argument::Integer(integer),
        "float" => Argument::Number(number),
        "bool" => Argument::Bool(yes),
        "string" => Argument::Text(text),
        _ => Argument::None,
    };
    function.parameters.iter().map(|parameter| argument(&parameter.kind)).collect()
}

/// Runs functions of every class whose place in the list divided by `parts` leaves `part`.
///
/// None of the game's functions is there, so all calls of them fail in both machines, and the script goes on.
fn run(game: &mut Game, files: &[(String, Vec<u8>)], part: usize, parts: usize) {
    let scripts: Vec<_> = files.iter().map(|(_, data)| Script::read(data).unwrap()).collect();
    let classes: HashMap<_, _> = scripts.iter().map(|script| (script.objects[0].name, &script.objects[0])).collect();
    let mut both = Both::new(game, files.to_vec(), &[]);
    both.add_listening();
    let (mut count, mut left, mut steps, mut differences) = (0, 0, HashSet::new(), Vec::new());
    for (form, script) in (0x800..).zip(&scripts).skip(part).step_by(parts) {
        let class = &script.objects[0];
        // On a form of its own, so that casts do not find the scripts that were there before.
        let object = both.object(&class.name, Some(form));
        let mut ends = Ends::new(&classes, class);
        for (name, function) in class.states.iter().flat_map(|state| &state.functions) {
            if function.is_native {
                continue;
            }
            if !ends.does(function) {
                left += 1;
                continue;
            }
            steps.extend(function.code.iter().map(|instruction| instruction.operation));
            for round in 0..2 {
                let object = (!function.is_global).then_some(object);
                let result = both.try_call(&class.name, object, name, &arguments(function, round));
                differences.extend(result.err());
                count += 1;
            }
        }
    }
    println!("{count} calls, {left} functions left out, {} operations: {steps:?}", steps.len());
    let shown = differences.iter().take(5).map(String::as_str).collect::<Vec<_>>().join("\n\n");
    assert!(differences.is_empty(), "{} of {count} differ:\n{shown}", differences.len());
}

/// Runs those that [`run`] leaves out, each for some frames in which a stack has one turn of 100 steps. Most of them wait
/// for something that only the game could change.
fn run_loops(game: &mut Game, files: &[(String, Vec<u8>)], part: usize, parts: usize) {
    const FRAMES: u32 = 40;

    let scripts: Vec<_> = files.iter().map(|(_, data)| Script::read(data).unwrap()).collect();
    let classes: HashMap<_, _> = scripts.iter().map(|script| (script.objects[0].name, &script.objects[0])).collect();
    let files = files_by_name(files.iter().cloned());
    let mut calls = Vec::new();
    for script in scripts.iter().skip(part).step_by(parts) {
        let class = &script.objects[0];
        let mut ends = Ends::new(&classes, class);
        for (name, function) in class.states.iter().flat_map(|state| &state.functions) {
            if !function.is_native && !ends.does(function) {
                calls.extend([0, 1].map(|round| (class, name, function, arguments(function, round))));
            }
        }
    }
    let count = calls.len();
    let (mut endless, mut differences) = (0, Vec::new());
    // Each object is on a form of its own, as a call from outside finds the first one there.
    let mut calls = (0x800..).zip(calls).peekable();
    while calls.peek().is_some() {
        // What never ends would get into the way of the next one, which gets machines of its own.
        let mut both = Both::with_files(game, files.clone(), &[]);
        both.add_listening();
        both.set_tick(1);
        for (form, (class, name, function, arguments)) in calls.by_ref() {
            let object = (!function.is_global).then(|| both.object(&class.name, Some(form)));
            match both.try_frames(&class.name, object, name, &arguments, FRAMES) {
                Ok(true) => continue,
                Ok(false) => endless += 1,
                Err(difference) => differences.push(difference),
            }
            break;
        }
    }
    println!("{count} calls, {endless} did not end");
    let shown = differences.iter().take(5).map(String::as_str).collect::<Vec<_>>().join("\n\n");
    assert!(differences.is_empty(), "{} of {count} differ:\n{shown}", differences.len());
}

/// In four parts, as one test at a time has the game in a process, and this takes the longest.
macro_rules! real_functions {
    ($run:ident: $($name:ident = $part:literal;)*) => {$(
        #[test]
        #[ignore = "needs the game's executable and files"]
        fn $name() {
            $run(&mut game(), &scripts(), $part, 4);
        }
    )*};
}
real_functions! {
    run:
    real_functions_do_the_same_0 = 0;
    real_functions_do_the_same_1 = 1;
    real_functions_do_the_same_2 = 2;
    real_functions_do_the_same_3 = 3;
}
real_functions! {
    run_loops:
    real_loops_do_the_same_0 = 0;
    real_loops_do_the_same_1 = 1;
    real_loops_do_the_same_2 = 2;
    real_loops_do_the_same_3 = 3;
}
