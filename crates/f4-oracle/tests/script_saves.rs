//! What saves say about scripts, against real saves and the game's own machine.

#[expect(dead_code, reason = "this program writes other scripts than `script_machine`, to which it belongs")]
#[path = "script_machine/compiled.rs"]
mod compiled;
#[path = "script_machine/deeds.rs"]
mod deeds;
#[expect(dead_code, reason = "this program asks the machine less than `script_machine`, to which it belongs")]
#[path = "script_machine/original.rs"]
mod original;
#[path = "script_saves/pair.rs"]
mod pair;
#[path = "script_saves/plain.rs"]
mod plain;

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use f4_core::random::Random;
use f4_formats::save::Save;
use f4_forms::FormId;
use f4_oracle::game::{Game, game};
use f4_save::{FormNumbers, Part, Reader, Writer, scripts::Scripts};
use f4_script::Handle;

use self::{
    compiled::{Access, Class, Function, Property},
    deeds::{OURS, THEIRS},
    original::Files,
    pair::{Pair, Twin, files_by_name, read_machine},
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
const FUNCTIONS: [&str; 15] = [
    "Count", "Ask", "Wait", "Refuse", "Visit", "Visit", "Hello", "Fetch", "Keep", "Give", "Turn", "Poke", "Change",
    "Where", "Long",
];

/// More milliseconds than anything needs.
const PLENTY: f32 = 1e6;
const KINDS: [&str; 1] = ["Pawn"];

fn files() -> Files {
    let base = Class { name: "ScriptObject", ..Class::default() };
    let classes = deeds::classes().into_iter().chain([base, helper(), worker()]);
    files_by_name(classes.map(|class| (class.name.to_owned(), class.file())))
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
                let [theirs, ours] = pair.save().map(|data| read_machine(&data));
                plain::compare(&plain::describe(&ours), &plain::describe(&theirs), &format!("the save after {what}"));
                stacks += theirs.stacks.len();
                returns += theirs.returns.0.len();
                // Now nothing is updated, so that these have to wait for that.
                end_waits(&mut pair, &mut random);
            }
        }
    }
    println!("{stacks} stacks and {returns} ends of waits in saves, {events} calls of the game");
    assert!(stacks > 100 && returns > 20 && events > 1000);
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
            stacks += read_machine(&bytes).stacks.len();

            let waiting = OURS.with_borrow(|diary| diary.waiting.clone());
            drop(pair);
            pair = if random.below(2) == 0 {
                Pair::new(&mut game, &files, &KINDS)
            } else {
                // The game can have put scripts on things before.
                workers(&mut game, &files, count).0
            };
            [&OURS, &THEIRS].map(|diary| diary.with_borrow_mut(|diary| diary.waiting.clone_from(&waiting)));
            let what = format!("load {load} of game {seed}");
            let loaded = pair.load(&bytes);
            assert!(loaded.problems.is_empty(), "{what}: {:?}", loaded.problems);
            let logs = pair.take_logs();
            assert_eq!(logs, [const { Vec::<String>::new() }; 2], "the log of {what}");

            let things = (0..count).map(|number| Handle::Form(FormId(form(number))));
            twins = things.map(|thing| pair.find("Worker", thing).unwrap()).collect();
            twins.iter().for_each(|&worker| pair.compare_object(worker, &what));
            let [theirs, ours] = pair.save().map(|data| plain::describe(&read_machine(&data)));
            plain::compare(&ours, &theirs, &format!("the save after {what}"));
            // Nothing got lost on the way either.
            plain::compare(&ours, &plain::describe(&read_machine(&bytes)), &format!("before and after {what}"));
            end_waits(&mut pair, &mut random);
        }
    }
    println!("{stacks} stacks were loaded, {events} calls of the game");
    assert!(stacks > 100 && events > 1000);
}
