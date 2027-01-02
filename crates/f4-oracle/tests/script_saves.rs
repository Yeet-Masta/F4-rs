//! What saves say about scripts, against real saves and the game's own machine.

#[macro_use]
#[expect(dead_code, reason = "this program asks the machine less than `script_machine`, to which it belongs")]
#[path = "script_machine/original.rs"]
mod original;

#[expect(dead_code, reason = "the tests of the machine itself use more of it")]
#[path = "script_machine/both.rs"]
mod both;
#[expect(dead_code, reason = "this program writes other scripts than `script_machine`, to which it belongs")]
#[path = "script_machine/compiled.rs"]
mod compiled;
#[path = "script_machine/deeds.rs"]
mod deeds;
#[path = "script_events/forms.rs"]
mod forms;
#[path = "script_events/lamps.rs"]
mod lamps;
#[path = "script_saves/lives.rs"]
mod lives;
#[path = "script_saves/pair.rs"]
mod pair;
#[path = "script_saves/plain.rs"]
mod plain;
#[path = "script_events/play.rs"]
mod play;
#[path = "script_saves/saver.rs"]
mod saver;
#[expect(dead_code, reason = "the tests of events use more of it")]
#[path = "script_events/world.rs"]
mod world;

use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
};

use f4_core::random::Random;
use f4_formats::{save::Save, script::Script};
use f4_forms::FormId;
use f4_oracle::{
    data,
    game::{Game, game},
};
use f4_save::{
    FormNumbers, Part, Reader, Writer,
    scripts::{self, ArrayNumber, ObjectFlags, ObjectNumber, Scripts, Value, Waiting},
};
use f4_script::{Handle, Machine, StackId};

use self::{
    compiled::{Access, Class, Function, Property},
    deeds::{OURS, THEIRS},
    original::Files,
    pair::{Pair, Twin, files_by_name},
    saver::{MOVED, read_scripts, write_scripts},
};

/// The saves in `private/saves`, or in the folder that `F4_SAVES` names. Tests only read them.
fn saves() -> Vec<Vec<u8>> {
    let folder = env::var_os("F4_SAVES")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/saves"), PathBuf::from);
    let files = fs::read_dir(&folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
    let mut files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
    files.retain(|path| path.extension().is_some_and(|extension| extension == "fos"));
    files.sort();
    assert!(!files.is_empty(), "no saves in {}", folder.display());
    files.iter().map(|path| fs::read(path).unwrap()).collect()
}

/// The part of a save about scripts, and the numbers of its forms.
fn script_part<'a>(save: &Save<'a>) -> (&'a [u8], FormNumbers) {
    let part = save.third.iter().find(|part| part.number == Part::Scripts as u32).unwrap();
    (part.contents, FormNumbers::new(save.form_numbers.iter().copied().map(FormId).collect()))
}

#[test]
#[ignore = "needs saves of the game"]
fn scripts_are_read_and_written_again() {
    for data in saves() {
        let save = Save::read(&data).unwrap();
        let (contents, mut numbers) = script_part(&save);
        let scripts = Scripts::read(Reader::new(contents, &numbers, save.layout)).unwrap();
        let mut writer = Writer::new(&mut numbers);
        scripts.write(&mut writer);
        assert!(writer.finish() == contents, "other bytes than in the file");

        let (machine, waiting) = (&scripts.machine, &scripts.waiting);
        println!(
            "{} bytes: {} texts, {} classes, {} types of structs, {} objects, {} structs, {} arrays, {} stacks, {} \
             relays, {} timers, {} registrations for hits",
            contents.len(),
            machine.texts.len(),
            machine.classes.len(),
            machine.struct_types.len(),
            machine.objects.len(),
            machine.structs.len(),
            machine.arrays.len(),
            machine.stacks.len(),
            machine.relays.0.len(),
            waiting.timers.0.len() + waiting.game_timers.0.len(),
            waiting.hits.0.len(),
        );
    }
}
/// A class with variables of all types, whose functions change them, call each other and wait.
fn worker() -> Class {
    let functions = [
        ("int Count(string who, int to)", "int i, int n, bool b", COUNT),
        ("int Ask(string who, int number)", "int r", "CallStatic Game Ask r who number\nAddInts r r 1\nReturn r"),
        ("int Wait(string who, int number)", "int r, float f", WAIT),
        ("int Refuse(string who, int number)", "int r", "CallStatic Game Refuse r who number\nReturn r"),
        ("int Visit(string who, int number)", "int r", VISIT),
        ("int Hello(string who, int number)", "int n, int r", HELLO),
        ("int Fetch(string who, int number)", "int[] found, int r", FETCH),
        ("int[] Make(int number)", "int[] made", "ArrayCreate made 3\nArraySet made 2 number\nReturn made"),
        ("int Keep(string who, int number)", "Worker#Note note, Worker#Note[] many, Var any, int r", KEEP),
        ("int Give(string who, int number)", "int[] given, Worker#Note note, int r", GIVE),
        ("int Take(string who, int[] given, Worker#Note note)", "int r", TAKE),
        ("int Turn(string who, int number)", "int r", TURN),
        ("int Poke(string who, int number)", "int r", "CallMethod Touch other r who number\nReturn r"),
        ("int Change(string who, int number)", "int r", CHANGE),
        ("int Where(string who, int number)", "int r", "CallStatic Game Wait r who 1\nReturn r"),
    ];
    let functions = functions.map(|(signature, locals, code)| Function::new(signature, locals, code));
    let busy = [
        ("int Where(string who, int number)", "int r", "CallStatic Game Wait r who 2\nReturn r"),
        ("int Count(string who, int to)", "int i, bool b", BUSY_COUNT),
    ];
    let busy = busy.map(|(signature, locals, code)| Function::new(signature, locals, code));
    let slow_get = Function::new("int Slow()", "int r", "CallStatic Game Wait r \"get\" visits\nReturn r");
    let slow_set =
        Function::new("None Slow(int value)", "int r", "CallStatic Game Wait r \"set\" value\nAssign visits value");
    Class {
        name: "Worker",
        parent: "Helper",
        variables: vec![
            ("other", "Worker", ""),
            ("visits", "int", "0"),
            ("weight", "float", "1.5"),
            ("is_busy", "bool", "false"),
            ("title", "string", "\"Worker\""),
            ("anything", "Var", ""),
            ("note", "Worker#Note", ""),
            ("notes", "Worker#Note[]", ""),
            ("numbers", "int[]", ""),
            ("others", "Worker[]", ""),
            ("anyone", "ScriptObject", ""),
            ("const fixed", "int", "7"),
        ],
        structs: vec![("Note", vec![("text", "string", "\"empty\""), ("number", "int", "3"), ("about", "Pawn", "")])],
        properties: vec![
            Property { name: "Other", kind: "Worker", access: Access::Variable("other", true, true) },
            Property { name: "Visits", kind: "int", access: Access::Variable("visits", true, true) },
            Property {
                name: "Slow",
                kind: "int",
                access: Access::Functions(Some(Box::new(slow_get)), Some(Box::new(slow_set))),
            },
        ],
        states: vec![("", functions.into()), ("Busy", busy.into())],
        ..Class::default()
    }
}

const GREET: &str = "CallStatic Game Ask r who number\nReturn r";

/// What the worker extends. It has a function that calls the one that takes its place, and one that it does not hide.
fn helper() -> Class {
    let functions = [
        ("int Turn(string who, int number)", "int r", "CallStatic Game Wait r who rank\nAddInts rank rank 1\nReturn r"),
        ("int Long(string who, int number)", "int i, bool b", HELPER_COUNT),
    ];
    Class {
        name: "Helper",
        parent: "Pawn",
        variables: vec![("rank", "int", "5"), ("visits", "string", "\"hidden\"")],
        states: vec![("", functions.map(|(signature, locals, code)| Function::new(signature, locals, code)).into())],
        ..Class::default()
    }
}

/// Has others in variables of their parents' types.
fn friend() -> Class {
    let property = |name, kind, variable| Property { name, kind, access: Access::Variable(variable, true, true) };
    Class {
        name: "Friend",
        parent: "Pawn",
        variables: vec![("best", "Pawn", ""), ("any", "ScriptObject", ""), ("worker", "Worker", "")],
        properties: vec![
            property("Best", "Pawn", "best"),
            property("Any", "ScriptObject", "any"),
            property("Worker", "Worker", "worker"),
        ],
        states: vec![("", vec![Function::new("int Greet(string who, int number)", "int r", GREET)])],
        ..Class::default()
    }
}

/// Counts slowly, and tells of every 20th number.
const COUNT: &str = r#"
    AddInts i i 1
    Remainder n i 20
    Equal b n 0
    JumpUnless b 2
    CallStatic Game Tell n who i
    Less b i to
    JumpIf b -6
    Return i
"#;
const BUSY_COUNT: &str = r#"
    AddInts i i 1
    AddInts visits visits 1
    Less b i to
    JumpIf b -3
    Return i
"#;
const HELPER_COUNT: &str = r#"
    AddInts i i 1
    AddInts rank rank 1
    Less b i number
    JumpIf b -3
    Return i
"#;
const WAIT: &str = r#"
    CallStatic Game Tell r who visits
    MultiplyFloats f weight 1.5
    Assign weight f
    CallStatic Game Wait r who number
    CallStatic Game Tell r who r
    CallMethod Stay self r who visits
    CallStatic Game Tell r who visits
    Return r
"#;
const VISIT: &str = r#"
    CallMethod Hello other r who number
    CallStatic Game Tell number who r
    GetProperty Visits other number
    SetProperty Visits other r
    GetProperty Slow other r
    SetProperty Slow self number
    CallStatic Game Tell number who number
    Return r
"#;
/// Changes something before it has finished, so that others could see it if they were let in.
const HELLO: &str = r#"
    AddInts visits visits 1
    CallMethod Count self n who 60
    CallMethod Touch self n who visits
    AddInts r visits number
    Return r
"#;
const FETCH: &str = r#"
    CallMethod Make other found number
    ArrayGet r found 2
    CallStatic Game Tell r who r
    Return r
"#;
/// Fills variables with things that are shared, also in a circle.
const KEEP: &str = r#"
    StructCreate note
    StructSet note text who
    StructSet note number number
    StructSet note about other
    ArrayCreate many 2
    ArraySet many 0 note
    ArrayAdd many note 1
    Assign notes many
    Cast anything note
    Cast anyone other
    CallStatic Game Wait r who number
    StructSet note number r
    Assign note None
    ArrayCreate others 3
    ArraySet others 1 other
    ArraySet others 2 self
    ArrayCreate numbers 4
    ArraySet numbers 3 number
    Cast anything number
    StructGet r note number
    Return r
"#;
/// Gives what only it has to a function that may have to wait.
const GIVE: &str = r#"
    ArrayCreate given 2
    ArraySet given 0 number
    StructCreate note
    StructSet note number 8
    CallMethod Take other r who given note
    ArrayGet number given 1
    CallStatic Game Tell r who number
    StructGet number note number
    CallStatic Game Tell r who number
    Return r
"#;
const TAKE: &str = r#"
    ArrayGet r given 0
    ArraySet given 1 visits
    StructSet note number r
    CallStatic Game Ask r who r
    Return r
"#;
const TURN: &str = r#"
    CallParent Turn r who number
    CallStatic Game Tell r who r
    Return r
"#;
const CHANGE: &str = r#"
    JumpUnless is_busy 4
    Assign ::State ""
    Assign is_busy false
    Jump 3
    Assign ::State "Busy"
    Assign is_busy true
    CallMethod Where self r who number
    Is is_busy self Worker
    JoinTexts title title who
    Return r
"#;
/// The last one is of the game, so that its stack has no function of a script.
const FUNCTIONS: [&str; 16] = [
    "Count", "Ask", "Wait", "Refuse", "Visit", "Visit", "Hello", "Fetch", "Keep", "Give", "Turn", "Poke", "Change",
    "Where", "Long", "Stay",
];

/// More milliseconds than anything needs.
const PLENTY: f32 = 1e6;
const KINDS: [&str; 1] = ["Pawn"];

fn classes() -> Vec<Class> {
    let base = Class { name: "ScriptObject", ..Class::default() };
    let mut classes = deeds::classes();
    // One of these is in a script.
    let signature = "int Scripted(string who, int number)";
    classes[0].states[0].1.push(Function::global(signature, "", "Return number"));
    classes.into_iter().chain([base, helper(), worker(), friend()]).collect()
}

fn files() -> Files {
    files_by_name(classes().iter().map(|class| (class.name.to_owned(), class.file())))
}

/// The form of a worker. All are of the kind that the game has.
fn form(number: u32) -> u32 {
    0x801 + 2 * number
}

/// Machines with some workers, each of which knows the next one.
fn workers<'a>(game: &'a mut Game, files: &Files, count: u32) -> (Pair<'a>, Vec<Twin>) {
    let mut pair = Pair::new(game, files, &KINDS);
    let workers: Vec<_> = (0..count).map(|number| pair.object("Worker", form(number))).collect();
    for (index, &worker) in workers.iter().enumerate() {
        pair.give(worker, "Other", workers[(index + 1) % workers.len()]);
    }
    if count == 3 {
        // One that is on nothing any more, but another one knows it.
        let gone = pair.object("Worker", form(count));
        pair.give(gone, "Other", workers[1]);
        pair.give(workers[0], "Other", gone);
        pair.unbind(gone);
    }
    pair.take_logs();
    (pair, workers)
}

/// Lets a frame go by in which anything can begin and waits can end. Returns what happened.
fn any_frame(pair: &mut Pair<'_>, workers: &[Twin], random: &mut Random, next: &mut u32, what: &str) -> usize {
    /// The parts of these are no whole milliseconds, as the two machines round them differently.
    const BUDGETS: [f32; 4] = [0.0, 0.5, 3.0, PLENTY];
    const WHO: [&str; 3] = ["ann", "ben", "cat"];

    for _ in 0..random.below(4) {
        let function = FUNCTIONS[random.below(FUNCTIONS.len() as u32) as usize];
        let worker = workers[random.below(workers.len() as u32) as usize];
        let amount = if ["Count", "Long"].contains(&function) { 70 } else { 9 };
        let given = (WHO[random.below(3) as usize], random.below(amount) as i32);
        pair.start(*next, "Worker", Some(worker), function, given);
        *next += 1;
    }
    let [scripts, update] = [(); 2].map(|()| BUDGETS[random.below(BUDGETS.len() as u32) as usize]);
    let events = pair.frame(scripts, update, what);
    end_waits(pair, random);
    workers.iter().for_each(|&worker| pair.compare_object(worker, what));
    events.len()
}

/// Ends some of the waits.
fn end_waits(pair: &mut Pair<'_>, random: &mut Random) {
    for stack in OURS.with_borrow(|diary| diary.waiting.clone()) {
        if random.below(3) == 0 {
            pair.end_wait(stack, random.below(100) as i32);
        }
    }
}

/// Both machines say the same about themselves at any time, and go on the same after that.
#[test]
#[ignore = "needs the game's executable"]
fn machines_are_saved_as_by_the_game() {
    let (mut game, files) = (game(), files());
    let (mut stacks, mut returns, mut events) = (0, 0, 0);
    for seed in 0..60 {
        let mut random = Random::new(seed);
        let (mut pair, workers) = workers(&mut game, &files, 1 + seed % 4);
        let mut next = 0;
        for frame in 0..24 {
            let what = format!("frame {frame} of game {seed}");
            events += any_frame(&mut pair, &workers, &mut random, &mut next, &what);
            // Also twice, so that the second save has the waits that ended after the first.
            for _ in 0..random.below(4).saturating_sub(1) {
                let [theirs, ours] = pair.save().map(|data| read_scripts(&data));
                plain::compare(&plain::describe(&ours), &plain::describe(&theirs), &format!("the save after {what}"));
                stacks += theirs.machine.stacks.len();
                returns += theirs.machine.returns.0.len();
                // Now nothing is updated, so that these have to wait for that.
                end_waits(&mut pair, &mut random);
            }
        }
    }
    println!("{stacks} stacks and {returns} ends of waits in saves, {events} calls of the game");
    assert!(stacks > 100 && returns > 20 && events > 1000);
}

/// Tells the made-up game which stacks wait for it, as a new one does not know that.
fn keep_waiting(waiting: &[u32]) {
    for diary in [&OURS, &THEIRS] {
        diary.with_borrow_mut(|diary| diary.waiting = waiting.to_vec());
    }
}

/// Both machines load the same bytes, which are the original's in one game and the port's in the next. Then they have the
/// same objects, variables and stacks, and go on the same.
#[test]
#[ignore = "needs the game's executable"]
fn machines_go_on_after_loading() {
    let (mut game, files) = (game(), files());
    let (mut stacks, mut events) = (0, 0);
    for seed in 0..60 {
        let mut random = Random::new(1000 + seed);
        let count = 1 + seed % 4;
        let (mut pair, mut twins) = workers(&mut game, &files, count);
        let mut next = 0;
        for load in 0..4 {
            for frame in 0..1 + random.below(8) {
                let what = format!("frame {frame} before load {load} of game {seed}");
                events += any_frame(&mut pair, &twins, &mut random, &mut next, &what);
            }
            let [theirs, ours] = pair.save();
            let bytes = if seed % 2 == 0 { theirs } else { ours };
            stacks += read_scripts(&bytes).machine.stacks.len();

            let waiting = OURS.with_borrow(|diary| diary.waiting.clone());
            drop(pair);
            pair = if random.below(2) == 0 {
                Pair::new(&mut game, &files, &KINDS)
            } else {
                // The game can have put scripts on things before.
                workers(&mut game, &files, count).0
            };
            keep_waiting(&waiting);
            let what = format!("load {load} of game {seed}");
            let loaded = pair.load(&bytes);
            assert!(loaded.problems.is_empty(), "{what}: {:?}", loaded.problems);
            let logs = pair.take_logs();
            assert_eq!(logs, [const { Vec::<String>::new() }; 2], "the log of {what}");

            let things = (0..count).map(|number| Handle::Form(FormId(form(number))));
            twins = things.map(|thing| pair.find("Worker", thing).unwrap()).collect();
            twins.iter().for_each(|&worker| pair.compare_object(worker, &what));
            let [theirs, ours] = pair.save().map(|data| plain::describe(&read_scripts(&data)));
            plain::compare(&ours, &theirs, &format!("the save after {what}"));
            // Nothing got lost on the way either.
            plain::compare(&ours, &plain::describe(&read_scripts(&bytes)), &format!("before and after {what}"));
            end_waits(&mut pair, &mut random);
        }
    }
    println!("{stacks} stacks were loaded, {events} calls of the game");
    assert!(stacks > 100 && events > 1000);
}

/// What a mod can do to its scripts. Each has a name for the report.
type Change = (&'static str, fn(&mut Vec<Class>));

fn class<'a>(classes: &'a mut [Class], name: &str) -> &'a mut Class {
    classes.iter_mut().find(|class| class.name == name).unwrap()
}

/// Gives a function of the worker another code.
fn rewrite(classes: &mut [Class], name: &str, locals: &str, code: &str) {
    let functions = &mut class(classes, "Worker").states[0].1;
    let function = functions.iter_mut().find(|function| function.name == name).unwrap();
    let signature = format!("{} {name}(string who, int number)", function.returns);
    *function = Function::new(&signature, locals, code);
}

fn remove_function(classes: &mut [Class], name: &str) {
    class(classes, "Worker").states[0].1.retain(|function| function.name != name);
}

fn remove_variable(classes: &mut [Class], owner: &str, name: &str) {
    class(classes, owner).variables.retain(|&(variable, ..)| variable != name);
}

fn retype_variable(classes: &mut [Class], name: &str, kind: &'static str, value: &'static str) {
    let variables = &mut class(classes, "Worker").variables;
    *variables.iter_mut().find(|(variable, ..)| *variable == name).unwrap() = (name.to_owned().leak(), kind, value);
}

/// Without the variable for notes and what uses it.
const KEEP_LESS: &str = "CallStatic Game Wait r who number\nReturn r";

const CHANGES: [Change; 20] = [
    ("nothing", |_| {}),
    ("the order of variables", |classes| class(classes, "Worker").variables.reverse()),
    ("one more variable", |classes| class(classes, "Worker").variables.insert(0, ("new", "float", "4.5"))),
    ("no variable of the parent", |classes| remove_variable(classes, "Helper", "visits")),
    ("no variable that a function had", |classes| {
        rewrite(classes, "Keep", "int r", KEEP_LESS);
        remove_variable(classes, "Worker", "notes");
    }),
    ("another type of a variable", |classes| {
        rewrite(classes, "Keep", "int r", KEEP_LESS);
        retype_variable(classes, "anything", "int", "12");
        retype_variable(classes, "others", "Helper[]", "");
    }),
    ("a variable that never changes", |classes| {
        class(classes, "Worker").variables.retain(|(name, ..)| *name != "numbers");
        class(classes, "Worker").variables.push(("const numbers", "int[]", ""));
        rewrite(classes, "Keep", "int r", KEEP_LESS);
    }),
    ("another function", |classes| rewrite(classes, "Visit", "int r", "CallStatic Game Tell r who 77\nReturn r")),
    ("other variables of a function", |classes| rewrite(classes, "Wait", "float f, int r", WAIT)),
    ("no function", |classes| remove_function(classes, "Visit")),
    ("no function that the game waits for", |classes| {
        let game = class(classes, "Game");
        game.states[0].1.retain(|function| function.name != "Wait");
    }),
    ("no state", |classes| class(classes, "Worker").states.truncate(1)),
    ("no property", |classes| class(classes, "Worker").properties.retain(|property| property.name != "Slow")),
    ("a member less", |classes| {
        class(classes, "Worker").structs[0].1.pop();
        rewrite(classes, "Keep", "int r", KEEP_LESS);
    }),
    ("another type of a member", |classes| class(classes, "Worker").structs[0].1[2] = ("about", "Helper", "")),
    ("another name of the struct", |classes| {
        let worker = class(classes, "Worker");
        worker.structs[0].0 = "Paper";
        worker.variables.retain(|(name, ..)| !["note", "notes"].contains(name));
        remove_function(classes, "Give");
        remove_function(classes, "Take");
        rewrite(classes, "Keep", "int r", KEEP_LESS);
    }),
    ("another parent", |classes| {
        class(classes, "Worker").parent = "Pawn";
        remove_function(classes, "Turn");
    }),
    ("no class", |classes| classes.retain(|class| class.name != "Worker")),
    ("a class with an error", |classes| class(classes, "Worker").variables.push(("bad", "Nowhere", ""))),
    ("no parent", |classes| classes.retain(|class| class.name != "Helper")),
];

/// Whether the stopped stack is lost that is to go on first. Then the original forgets all others, and the port does not.
fn has_lost_first(machine: &Machine, saved: &scripts::Machine) -> bool {
    saved.frozen.is_some_and(|(_, first)| !machine.is_running(StackId(first)))
}

/// The form that knows a worker. It is of the same kind.
const FRIEND: u32 = 0x1001;

/// Scripts can have changed since the game was saved. Both machines find the same problems, keep the same and go on the
/// same.
#[test]
#[ignore = "needs the game's executable"]
fn changed_scripts_keep_the_same() {
    let mut game = game();
    let files = files();
    let (mut stacks, mut problems) = (0, 0);
    for (index, (change, apply)) in (0..).zip(CHANGES) {
        let mut classes = classes();
        apply(&mut classes);
        let changed = files_by_name(classes.iter().map(|class| (class.name.to_owned(), class.file())));
        for seed in 0..6 {
            let mut random = Random::new(5000 + 100 * index + seed);
            let count = 1 + seed % 3;
            let (mut pair, twins) = workers(&mut game, &files, count);
            let friend = pair.object("Friend", FRIEND);
            for name in ["Best", "Any", "Worker"] {
                pair.give(friend, name, twins[0]);
            }
            let mut next = 0;
            for frame in 0..6 + seed {
                any_frame(&mut pair, &twins, &mut random, &mut next, &format!("frame {frame} before {change}"));
            }
            // The original writes classes in the order of addresses. If a parent is missing, it depends on that whether it
            // still makes objects, which then have no variables. The port writes parents first.
            let [theirs, ours] = pair.save();
            let bytes = if change == "no parent" || seed % 2 == 1 { ours } else { theirs };
            stacks += read_scripts(&bytes).machine.stacks.len();
            let waiting = OURS.with_borrow(|diary| diary.waiting.clone());
            drop(pair);

            let mut pair = Pair::new(&mut game, &changed, &KINDS);
            keep_waiting(&waiting);
            let what = format!("{change}, game {seed}");
            problems += pair.load_with_log(&bytes, &what);
            if has_lost_first(&pair.machine, &read_scripts(&bytes).machine) {
                continue;
            }
            let Some(saved) = pair.try_save() else {
                // A function of the former parent goes on. The original looks for the names of its variables in the class of
                // the object, and cannot save anything if they are not there.
                assert!(["no class", "another parent"].contains(&change), "{what}");
                continue;
            };
            let [theirs, ours] = saved.map(|data| plain::describe(&read_scripts(&data)));
            plain::compare(&ours, &theirs, &format!("the save after {what}"));

            let things = (0..count).map(|number| Handle::Form(FormId(form(number))));
            let workers: Vec<_> = things.filter_map(|thing| pair.find("Worker", thing)).collect();
            for frame in 0..4 {
                end_waits(&mut pair, &mut random);
                let what = format!("frame {frame} after {what}");
                pair.frame(PLENTY, PLENTY, &what);
                workers.iter().for_each(|&worker| pair.compare_object(worker, &what));
            }
        }
    }
    println!("{stacks} stacks, {problems} problems");
    assert!(stacks > 1000 && problems > 500);
}

/// Something that no game writes.
type Damage = (&'static str, fn(&mut scripts::Machine));

/// A number that nothing has.
const NOBODY: u64 = 0x1234_5678;

/// All values of variables, also of functions.
fn each_value(machine: &mut scripts::Machine, mut change: impl FnMut(&mut Value)) {
    let objects = machine.objects.iter_mut().flat_map(|object| &mut object.variables.0);
    let structs = machine.structs.iter_mut().flat_map(|one| &mut one.members.0);
    let arrays = machine.arrays.iter_mut().flat_map(|array| &mut array.items);
    let frames = machine.stacks.iter_mut().flat_map(|stack| &mut stack.frames.0);
    let frames = frames.flat_map(|frame| &mut frame.variables);
    objects.chain(structs).chain(arrays).chain(frames).for_each(&mut change);
}

/// Every third function that runs.
fn some_frames(machine: &mut scripts::Machine) -> impl Iterator<Item = &mut scripts::Frame> {
    machine.stacks.iter_mut().flat_map(|stack| &mut stack.frames.0).step_by(3)
}

const DAMAGES: [Damage; 16] = [
    ("objects that are not there", |machine| {
        let mut count = 0;
        each_value(machine, |value| {
            if let Value::Object { object, .. } = value {
                count += 1;
                if count % 4 == 0 {
                    *object = ObjectNumber(NOBODY);
                }
            }
        });
    }),
    ("structs and arrays that are not there", |machine| {
        machine.structs.truncate(1);
        machine.arrays.truncate(1);
    }),
    ("an object twice", |machine| machine.objects.extend(machine.objects.first().cloned())),
    ("an object twice, once on nothing", |machine| {
        // The original frees an array that has the object that has the array, if that is on nothing, whoever else needs it.
        let first = &mut machine.objects[0];
        for value in &mut first.variables.0 {
            if let Value::Array { array, .. } = value {
                *array = ArrayNumber(0);
            }
        }
        let again = scripts::Object { attached: None, ..first.clone() };
        machine.objects.push(again);
    }),
    ("a struct and an array twice", |machine| {
        machine.structs.extend(machine.structs.first().cloned());
        machine.arrays.extend(machine.arrays.first().cloned());
    }),
    ("a thing that is gone", |machine| {
        // The original makes one of two such objects, and forgets a stack for which there is no room in that.
        let attached = machine.objects.first_mut().and_then(|object| object.attached.as_mut());
        attached.unwrap().thing = scripts::Thing(Handle::NONE);
    }),
    ("a thing whose scripts have moved", |machine| {
        let attached = machine.objects.iter_mut().filter_map(|object| object.attached.as_mut());
        let first = attached.into_iter().find(|attached| attached.thing.0 == MOVED[0].bits());
        first.unwrap().thing = scripts::Thing(MOVED[1].bits());
    }),
    ("a stack in an object that is not there", |machine| {
        machine.objects.iter_mut().step_by(2).for_each(|object| object.inside = Some(NOBODY as u32));
    }),
    ("a broken object", |machine| {
        machine.objects.iter_mut().step_by(2).for_each(|object| object.flags.remove(ObjectFlags::VALID));
    }),
    ("a function of the game that is one of a script", |machine| {
        let name = machine.texts.add("Scripted");
        for frame in some_frames(machine).filter(|frame| frame.function.is_native && frame.function.is_global) {
            frame.name = name;
        }
    }),
    ("a function with a variable of another type", |machine| {
        some_frames(machine)
            .filter_map(|frame| frame.variables.last_mut())
            .for_each(|value| *value = Value::Bool(true));
    }),
    ("a function with too many variables", |machine| {
        some_frames(machine).for_each(|frame| frame.variables.push(Value::None));
    }),
    ("errands of stacks that are not there", |machine| {
        // One more each. The original does not load a save in which a stack is nowhere.
        let errand = machine.errands.0.first().cloned();
        machine.errands.0.extend(errand.map(|errand| scripts::Errand { stack: NOBODY as u32, ..errand }));
        let one = machine.waiting.0.first().cloned().map(|one| scripts::Suspended { stack: NOBODY as u32, ..one });
        machine.waiting.0.extend(one.clone());
        machine.left_over.0.extend(one);
    }),
    ("calls of a class that is not there", |machine| {
        let class = machine.texts.add("Nowhere");
        let calls = machine.errands.0.iter_mut().filter_map(|errand| errand.call.as_mut());
        let calls = calls.chain(machine.waiting.0.iter_mut().filter_map(|one| one.call.as_mut()));
        calls.step_by(2).for_each(|call| call.class = class);
    }),
    ("results of a type that is not there", |machine| {
        let class = machine.texts.add("Nowhere");
        for one in &mut machine.returns.0 {
            one.value = Value::Object { class, object: ObjectNumber(0) };
        }
    }),
    ("results for stacks that are not there", |machine| {
        let nowhere = scripts::Return { stack: NOBODY as u32, value: Value::None };
        machine.returns.0.iter_mut().for_each(|one| *one = nowhere.clone());
    }),
];

/// Damaged saves, and machines that already have something to do, do the same to both.
#[test]
#[ignore = "needs the game's executable"]
fn damaged_saves_do_the_same() {
    let (mut game, files) = (game(), files());
    let mut problems = 0;
    for (index, (damage, apply)) in (0..).zip(DAMAGES) {
        for seed in 0..8 {
            let mut random = Random::new(9000 + 100 * index + seed);
            let count = 1 + seed % 3;
            let (mut pair, twins) = workers(&mut game, &files, count);
            let mut next = 0;
            for frame in 0..6 + seed {
                any_frame(&mut pair, &twins, &mut random, &mut next, &format!("frame {frame} before {damage}"));
            }
            pair.save();
            end_waits(&mut pair, &mut random);
            let mut saved = read_scripts(&pair.save()[0]);
            if !damage.starts_with("results") {
                // The original forgets what comes out of them.
                saved.machine.returns.0.clear();
            }
            apply(&mut saved.machine);
            let bytes = write_scripts(&saved);
            let waiting = OURS.with_borrow(|diary| diary.waiting.clone());
            drop(pair);

            let (mut pair, twins) = workers(&mut game, &files, count);
            let friend = pair.object("Friend", FRIEND);
            keep_waiting(&waiting);
            let what = format!("{damage}, game {seed}");
            if seed % 2 == 1 {
                // Calls that nobody has made yet are dropped, unless the save does not know the object.
                pair.start(next, "Worker", Some(twins[0]), "Count", ("ann", 3));
                pair.start(next + 1, "Friend", Some(friend), "Greet", ("ben", 4));
            }
            let logs = pair.load_with_log(&bytes, &what);
            problems += logs;
            if has_lost_first(&pair.machine, &saved.machine) {
                continue;
            }
            let [theirs, ours] = pair.save().map(|data| plain::describe(&read_scripts(&data)));
            plain::compare(&ours, &theirs, &format!("the save after {what}"));
            if damage == "a broken object" {
                // In a game, none breaks while a stack waits for it. The machines do not do the same then.
                continue;
            }
            for frame in 0..4 {
                end_waits(&mut pair, &mut random);
                pair.frame(PLENTY, PLENTY, &format!("frame {frame} after {what}"));
            }
        }
    }
    println!("{problems} problems");
    assert!(problems > 300);
}

/// All compiled scripts in the archives, by class. What is in several archives is taken from the first one.
fn real_scripts() -> Files {
    let mut found = HashMap::new();
    for (_, archive) in data::archives() {
        for entry in archive.entries() {
            if data::path_of(entry).to_lowercase().ends_with(".pex") {
                let data = archive.read(entry).unwrap();
                let class = Script::read(&data).unwrap().objects[0].name.to_lowercase();
                found.entry(class).or_insert(data);
            }
        }
    }
    files_by_name(found)
}

/// Both machines make the same of a real save, with the real scripts. Those of mods can be missing.
///
/// The largest save takes longer, so it only is there if `F4_ALL_SAVES` is set.
#[test]
#[ignore = "needs the game's executable and files, and saves"]
fn real_saves_are_loaded_as_by_the_game() {
    const LARGE: usize = 10_000_000;
    let (mut game, files) = (game(), real_scripts());
    let is_everything = env::var_os("F4_ALL_SAVES").is_some();
    for data in saves() {
        let save = Save::read(&data).unwrap();
        let (contents, numbers) = script_part(&save);
        if contents.len() > LARGE && !is_everything {
            continue;
        }
        let Scripts { machine, waiting } = Scripts::read(Reader::new(contents, &numbers, save.layout)).unwrap();
        // The port gives all others to whoever deals with them.
        let waiting = Waiting { custom_events: waiting.custom_events, ..Waiting::default() };
        saver::set_forms(numbers);
        let bytes = write_scripts(&Scripts { machine: machine.clone(), waiting });
        let mut pair = Pair::listening(&mut game, &files);
        let problems = pair.load_with_log(&bytes, "a real save");
        let [theirs, ours] = pair.save().map(|data| read_scripts(&data));
        println!(
            "{problems} problems; {} of {} objects, {} of {} structs, {} of {} arrays, {} of {} stacks",
            ours.machine.objects.len(),
            machine.objects.len(),
            ours.machine.structs.len(),
            machine.structs.len(),
            ours.machine.arrays.len(),
            machine.arrays.len(),
            ours.machine.stacks.len(),
            machine.stacks.len(),
        );
        plain::compare(&plain::describe(&ours), &plain::describe(&theirs), "a real save");
    }
}
