//! How long scripts take: the same scripts are measured by the game's own `GameScript::Profiler` and by the port.

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap},
    ffi::{c_char, c_void},
    time::Duration,
};

use f4_core::{name::Name, random::Random};
use f4_forms::FormId;
use f4_gameplay::scripts::{
    debug::{self, Logging},
    frame::{Host as _, Profiling},
};
use f4_oracle::game::{Game, game};
use f4_script::{
    Given, Handle, Value,
    profile::{Order, Profiler, Watched},
};

use super::{
    compiled::{Access, Class, Function, Property},
    deeds,
    game::Budgets,
    kitchen::Kitchen,
    original::make_text,
    pair::{Kind, Pair, Twin, files},
};

/// Where a `GameVM` has its `Profiler`, and a `VirtualMachine` a pointer to it.
const PROFILER: usize = 0x4f0;
const POLICY: usize = 0xb0;
/// The value of `bEnableProfiling:Papyrus`.
const IS_ON: usize = 0x1_4381_5110;

/// The functions of a `Profiler` that begin and end something. The first pair takes whether it begins.
const ALL: usize = 0x1_4134_2630;
const IS_MEASURING_ALL: usize = 0x1_4134_2760;
const STACK: [usize; 2] = [0x1_4134_27d0, 0x1_4134_2ad0];
const BEGUN: [usize; 2] = [0x1_4134_2cf0, 0x1_4134_2e30];
const CLASS: [usize; 2] = [0x1_4134_2f60, 0x1_4134_31d0];
const THING: [usize; 2] = [0x1_4134_3300, 0x1_4134_3680];
const MOVE: usize = 0x1_4134_3830;
const PAUSE: usize = 0x1_4134_3a10;
const DROP_ALL: usize = 0x1_4134_23b0;

/// How many ticks the clock of the original has in a second, and how many pass each time that somebody looks at it.
const TICKS_IN_SECOND: u64 = 3_000_000;
const TICKS: u64 = 1_234_567;

thread_local! {
    /// How often both have looked at their clocks.
    static LOOKS: [Cell<u64>; 2] = const { [Cell::new(0), Cell::new(0)] };
    /// The files of the original, the newest of each name last.
    static FILES: RefCell<BTreeMap<String, Vec<String>>> = RefCell::default();
    /// Which file a `BSLog` writes: its name, and its place among those with this name.
    static OPEN: RefCell<HashMap<usize, (String, usize)>> = RefCell::default();
}

/// Stands in for `BSTimer::GetHighPrecisionTime`.
extern "win64" fn time(_: usize) -> u64 {
    LOOKS.with(|[theirs, _]| theirs.replace(theirs.get() + 1)) * TICKS
}

/// The same time for the port, since its first look.
fn our_time() -> Duration {
    let looks = LOOKS.with(|[_, ours]| ours.replace(ours.get() + 1));
    Duration::from_micros(looks * TICKS * 1_000_000 / TICKS_IN_SECOND)
}

/// Stands in for the constructor of `BSLog`, whose files `script_frame` compares.
unsafe extern "win64" fn open(
    log: usize,
    name: *const c_char,
    folder: *const c_char,
    has_times: bool,
    kept: u32,
    _buffer: u32,
) -> usize {
    // SAFETY: the game passes two texts.
    let [name, folder] = [name, folder].map(|text| unsafe { f4_oracle::game::text(text.cast()) });
    assert_eq!((&*folder, has_times, kept), ("Logs/Script/Profiling", false, 4));
    let place = FILES.with_borrow_mut(|files| {
        let files = files.entry(name.to_lowercase()).or_default();
        files.push(format!("{name} log opened (PC-64)\n"));
        files.len() - 1
    });
    OPEN.with_borrow_mut(|open| open.insert(log, (name.to_lowercase(), place)));
    log
}

/// Stands in for `BSLog::WriteEntry`.
unsafe extern "win64" fn write(log: usize, text: *const c_char, _flushes: bool) -> bool {
    // SAFETY: the game passes a text.
    let text = unsafe { f4_oracle::game::text(text.cast()) };
    OPEN.with_borrow(|open| {
        let (name, place) = &open[&log];
        FILES.with_borrow_mut(|files| files.get_mut(name).unwrap()[*place] += &format!("{text}\n"));
    });
    true
}

/// Stands in for the destructor of `BSLog`.
extern "win64" fn close(log: usize) {
    assert!(OPEN.with_borrow_mut(|open| open.remove(&log)).is_some(), "a log is closed twice");
}

/// Both machines with what measures them.
struct Measured<'a> {
    pair: Pair<'a>,
    profiler: usize,
}

const LOGS: Logging = Logging { is_on: true, has_traces: true };
const BUDGETS: Budgets = Budgets { update: 9.9, scripts: 9.9, loading: 1.0 };

impl<'a> Measured<'a> {
    fn new(game: &'a mut Game, classes: Vec<Class>, is_on: bool) -> Self {
        /// The constructor of a `Profiler`, and `BSTimer::uiFrequency`.
        const MAKE: usize = 0x1_4137_dd60;
        const FREQUENCY: usize = 0x1_45b5_b6b0;
        /// `GameScript::BindDebugToScript`.
        const BIND_DEBUG: usize = 0x1_413b_a570;
        // SAFETY: the stand-ins have the signatures of the originals, and the places have a number and a flag.
        unsafe {
            game.replace(0x1_41b1_a1a0, time as _);
            game.replace(0x1_41cf_37f0, open as _);
            game.replace(0x1_41cf_3d20, write as _);
            game.replace(0x1_41cf_38f0, close as _);
            *game.global::<u64>(FREQUENCY) = TICKS_IN_SECOND;
        }
        LOOKS.with(|looks| looks.iter().for_each(|look| look.set(0)));
        FILES.take();
        OPEN.take();

        let classes = classes.into_iter().chain(deeds::classes()).chain([debug_class()]);
        let mut pair = Pair::new(game, &files(classes), BUDGETS, LOGS);
        let profiler = pair.original.keeper + PROFILER;
        call!(MAKE, profiler => usize);
        // SAFETY: the value of a setting.
        unsafe { *(IS_ON as *mut bool) = is_on };
        if is_on {
            // SAFETY: where the machine has who measures it. No stack was made yet.
            unsafe { *((pair.original.machine + POLICY) as *mut usize) = profiler };
            pair.scripts.machine.set_profiler(Some(Profiler::new(our_time)));
        }
        call!(BIND_DEBUG, &raw const pair.original.machine => usize);
        pair.original.class("Debug").unwrap();
        // It misses the other functions of the class.
        pair.original.log();
        pair.add(debug::add_to::<Kitchen>);
        Self { pair, profiler }
    }

    /// Gives both the same order from outside of scripts, as the console does it. The class has to exist.
    fn order(&mut self, order: Order) {
        let (watched, place) = match order {
            Order::Begin(watched) => (watched, 0),
            Order::End(watched) => (watched, 1),
        };
        let bits = |handle: Option<Handle>| handle.map_or(Handle::NONE, Handle::bits);
        match watched {
            Watched::Everything => call!(ALL, self.profiler, place == 0 => usize),
            Watched::Stack(stack) => call!(STACK[place], self.profiler, stack.0 => usize),
            Watched::Begun { class, on } => {
                let name = make_text(&class);
                call!(BEGUN[place], self.profiler, &raw const name, bits(on) => usize)
            }
            Watched::Class(class) => {
                let name = make_text(&class);
                call!(CLASS[place], self.profiler, &raw const name => usize)
            }
            Watched::Thing(handle) => call!(THING[place], self.profiler, handle.bits() => usize),
        };
        self.pair.scripts.machine.profile(&mut self.pair.kitchen, order).unwrap();
        let is_measuring = call!(IS_MEASURING_ALL, self.profiler => bool);
        let profiler = self.pair.scripts.machine.profiler().unwrap();
        assert_eq!(profiler.watches(Watched::Everything), is_measuring);
    }

    fn pause(&mut self, is_paused: bool) {
        call!(PAUSE, self.profiler, is_paused => usize);
        self.pair.scripts.machine.profile_pause(is_paused);
    }

    /// Compares all files that are kept, and returns how many lines they have and what is in them.
    fn compare_files(&mut self) -> String {
        /// So many files of a name are kept.
        const KEPT: usize = 4;
        self.pair.kitchen.logs().flush();
        let mut all = String::new();
        let theirs = FILES.with_borrow(Clone::clone);
        let names = self.pair.kitchen.files_in("Profiling");
        for (name, files) in &theirs {
            for (number, theirs) in files.iter().rev().enumerate() {
                let file = format!("{name}.{number}.log");
                let ours = names.iter().find(|name| name.to_lowercase() == file);
                assert_eq!(ours.is_some(), number < KEPT, "{file} is there: {names:?}");
                let Some(ours) = ours else { continue };
                let ours = self.pair.kitchen.file(&format!("Profiling/{ours}"));
                // Names are spelled as the program saw them first, which another test may have done.
                assert!(ours.to_lowercase() == theirs.to_lowercase(), "{file}:\n{ours}\ntheirs:\n{theirs}");
                all += &ours;
            }
        }
        let count: usize = theirs.values().map(|files| files.len().min(KEPT)).sum();
        assert_eq!(names.len(), count, "{names:?}");
        all
    }
}

impl Drop for Measured<'_> {
    fn drop(&mut self) {
        // SAFETY: the value of a setting, which gets its default back.
        unsafe { *(IS_ON as *mut bool) = false };
    }
}

/// The functions of `Debug` that measure, as the game's own script declares them.
fn debug_class() -> Class {
    const FUNCTIONS: [&str; 6] = [
        "None StartScriptProfiling(string name)",
        "None StopScriptProfiling(string name)",
        "None StartStackProfiling()",
        "None StopStackProfiling()",
        "None StartStackRootProfiling(string name, ScriptObject it)",
        "None StopStackRootProfiling(string name, ScriptObject it)",
    ];
    let functions = FUNCTIONS.map(|signature| Function { is_native: true, ..Function::global(signature, "", "") });
    Class { name: "Debug", states: vec![("", functions.into())], ..Class::default() }
}

/// Classes that call each other in all ways, and measure themselves.
fn classes() -> Vec<Class> {
    let functions = [
        ("int Count(string who, int to)", "int i, int n, bool b", COUNT),
        ("int Ask(string who, int number)", "int r", "CallStatic Game Ask r who number\nReturn r"),
        ("int Wait(string who, int number)", "int r", "CallStatic Game Wait r who number\nReturn r"),
        ("int WaitNow(string who, int number)", "int r", "CallStatic Game WaitNow r who number\nReturn r"),
        ("int Visit(string who, int number)", "int r", VISIT),
        ("int Hello(string who, int number)", "int n", "CallMethod Count self n who 60\nReturn n"),
        ("int Reach(string who, int number)", "int r", "CallMethod Touch self r who number\nReturn r"),
        ("int Fail(string who, int number)", "int r", FAIL),
        ("int Secret(string who, int number)", "int r", SECRET),
        (
            "int StartClass(string who, int number)",
            "int r, None n",
            "CallStatic Debug StartScriptProfiling n who\nReturn 1",
        ),
        (
            "int StopClass(string who, int number)",
            "int r, None n",
            "CallStatic Debug StopScriptProfiling n who\nReturn 1",
        ),
        ("int MeasureMe(string who, int number)", "int r, None n", MEASURE),
        ("int StartRoot(string who, int number)", ROOT_LOCALS, START_ROOT),
        ("int StopRoot(string who, int number)", ROOT_LOCALS, STOP_ROOT),
    ];
    let all = functions.map(|(signature, locals, code)| Function::new(signature, locals, code));
    let asleep = Function::new("int Ask(string who, int number)", "int r", "CallParent Ask r who number\nReturn r");
    let getter = Function::new("int get()", "int r", "AddInts r visits 5\nReturn r");
    let setter = Function::new("None set(int value)", "", "Assign visits value");
    vec![
        Class {
            name: "Worker",
            parent: "Pawn",
            variables: vec![("other", "Worker", ""), ("visits", "int", "0")],
            properties: vec![
                Property { name: "Other", kind: "Worker", access: Access::Variable("other", true, true) },
                Property { name: "Visits", kind: "int", access: Access::Variable("visits", true, true) },
                Property {
                    name: "Secret",
                    kind: "int",
                    access: Access::Functions(Some(Box::new(getter)), Some(Box::new(setter))),
                },
            ],
            states: vec![("", all.into())],
            ..Class::default()
        },
        // One whose name is longer than that of a file can be, and that begins in a state.
        Class {
            name: LONG,
            parent: "Worker",
            start_state: "Asleep",
            states: vec![("Asleep", vec![asleep])],
            ..Class::default()
        },
        // No object can have it.
        Class { name: "Broken", variables: vec![("other", "int", "\"text\"")], ..Class::default() },
    ]
}

const LONG: &str = "MyMod:Quests:AWorkerWithALongNameThatIsCut";

const COUNT: &str = "
    AddInts i i 1
    Less b i to
    JumpIf b -2
    Return i
";
const VISIT: &str = "
    CallMethod Hello other r who number
    CallStatic Game Tell r who r
    Return r
";
const FAIL: &str = "
    CallStatic Game Missing r who number
    CallStatic Game Refuse r who number
    Return r
";
const SECRET: &str = "
    SetProperty Secret other number
    GetProperty Secret other r
    SetProperty Visits other r
    GetProperty Visits other r
    Return r
";
const MEASURE: &str = "
    CallStatic Debug StartStackProfiling n
    CallStatic Debug StartStackProfiling n
    CallMethod Count self r who number
    CallStatic Debug StopStackProfiling n
    CallMethod Count self r who number
    CallStatic Debug StartStackProfiling n
    Return r
";
const ROOT_LOCALS: &str = "None n, ScriptObject it, bool b";
const START_ROOT: &str = "
    Equal b number 1
    JumpUnless b 2
    Cast it self
    CallStatic Debug StartStackRootProfiling n who it
    Return 1
";
const STOP_ROOT: &str = "
    Equal b number 1
    JumpUnless b 2
    Cast it self
    CallStatic Debug StopStackRootProfiling n who it
    Return 1
";

/// Workers in a circle. Each second one has the class with the long name.
fn workers(pair: &mut Pair<'_>) -> Vec<Twin> {
    let workers: Vec<_> =
        (0..4).map(|number| pair.object(["Worker", LONG][number as usize % 2], 0x801 + 2 * number)).collect();
    for (index, &worker) in workers.iter().enumerate() {
        pair.give(worker, "Other", workers[(index + 1) % workers.len()]);
    }
    workers
}

fn what(random: &mut Random, workers: &[Twin], first_stack: u32) -> Watched {
    let class = Name::new(["Worker", LONG, "Game", "Pawn"][random.below(4) as usize]);
    let on = workers[random.below(4) as usize].handle;
    match random.below(5) {
        0 => Watched::Everything,
        1 => Watched::Stack(f4_script::StackId(first_stack + random.below(6))),
        2 => Watched::Begun { class, on: (random.below(2) == 0).then_some(on) },
        3 => Watched::Class(class),
        _ => Watched::Thing(on),
    }
}

/// Scripts that run, wait and measure, and orders from outside at any moment: the same files, letter for letter.
#[test]
#[ignore = "needs the game's executable"]
fn scripts_are_measured_the_same() {
    const FUNCTIONS: [&str; 13] = [
        "Count",
        "Ask",
        "Wait",
        "WaitNow",
        "Visit",
        "Reach",
        "Fail",
        "Secret",
        "StartClass",
        "StopClass",
        "MeasureMe",
        "StartRoot",
        "StopRoot",
    ];
    /// What a script may want to measure.
    const CLASSES: [&str; 6] = ["Worker", LONG, "Game", "NoSuchClass", "Broken", ""];

    let mut game = game();
    let mut all = String::new();
    let mut log = String::new();
    for seed in 0..120 {
        let mut random = Random::new(seed);
        let mut measured = Measured::new(&mut game, classes(), true);
        let workers = workers(&mut measured.pair);
        for number in 0..60 {
            if random.below(4) == 0 {
                let watched = what(&mut random, &workers, number);
                let is_end = random.below(3) == 0;
                measured.order(if is_end { Order::End(watched) } else { Order::Begin(watched) });
            }
            if random.below(20) == 0 {
                measured.pause(random.below(2) == 0);
            }
            // The port gets these at the beginning of the frame, and the original at once.
            for part in 0..random.below(3) {
                let function = FUNCTIONS[random.below(13) as usize];
                let arguments = if function.starts_with('S') && function != "Secret" {
                    vec![Value::Text(CLASSES[random.below(6) as usize].into()), Value::Integer(random.below(2) as i32)]
                } else {
                    vec![Value::Text("ann".into()), Value::Integer(1 + random.below(150) as i32)]
                };
                let worker = workers[random.below(4) as usize];
                measured.pair.start(10 * number + part, "Worker", Some(worker), function, &arguments);
            }
            measured.pair.frame(Kind::Running, 0.016, 1.0);
        }
        log += &measured.pair.compare_logs();
        all += &measured.compare_files();
    }
    println!("{} lines", all.lines().count());
    for wanted in
        ["^QUEUE_PUSH^", "^PUSH^", "^QUEUE_POP^", "^POP^", "^START^", "^DONE^", "^VM_PAUSE", "^VM_RESUME", "^None^"]
    {
        let count = all.matches(wanted).count();
        assert!(count > 100, "{wanted} is there only {count} times");
    }
    assert!(log.matches("does not exist - ignoring profiling request").count() > 100);
}

/// A file belongs to a thing also when that gets another number, as an item does that somebody drops.
#[test]
#[ignore = "needs the game's executable"]
fn a_thing_is_followed() {
    let mut game = game();
    let mut measured = Measured::new(&mut game, classes(), true);
    let [from, to, gone] = [0x901, 0x903, 0x905].map(|number| Handle::Form(FormId(number)));
    for handle in [from, gone] {
        measured.order(Order::Begin(Watched::Thing(handle)));
    }
    call!(MOVE, measured.profiler, from.bits(), to.bits() => usize);
    call!(THING[1], measured.profiler, gone.bits() => usize);
    let machine = &mut measured.pair.scripts.machine;
    machine.move_scripts(from, to, Given::default());
    machine.forget(gone);
    let arguments = [Value::Text("ann".into()), Value::Integer(3)];
    for (number, form) in [0x901, 0x903, 0x905].into_iter().enumerate() {
        let worker = measured.pair.object("Worker", form);
        measured.pair.start(number as u32, "Worker", Some(worker), "Count", &arguments);
    }
    measured.pair.frame(Kind::Running, 0.016, 1.0);
    measured.pair.frame(Kind::Running, 0.016, 1.0);
    let all = measured.compare_files();
    assert_eq!(all.lines().filter(|line| line.contains("^FFFF00000903^Worker.")).count(), 4);
    assert_eq!(all.lines().count(), 2 + 4);

    // Another game begins.
    call!(DROP_ALL, measured.profiler => usize);
    assert!(OPEN.with_borrow(HashMap::is_empty));
    measured.pair.scripts.begin_anew(&mut measured.pair.kitchen);
    measured.compare_files();
    measured.order(Order::Begin(Watched::Everything));
    assert!(measured.pair.scripts.machine.profiler().is_some());
}

/// While the setting is off, scripts are told so, and there are no files.
#[test]
#[ignore = "needs the game's executable"]
fn nothing_is_measured_while_it_is_off() {
    let mut game = game();
    // Compares the name and the default of the setting.
    game.settings::<Profiling>(0);
    let mut measured = Measured::new(&mut game, classes(), false);
    let workers = workers(&mut measured.pair);
    for (number, function) in ["StartClass", "StopClass", "MeasureMe", "StartRoot", "StopRoot"].into_iter().enumerate()
    {
        let arguments = [Value::Text("NoSuchClass".into()), Value::Integer(1)];
        measured.pair.start(number as u32, "Worker", Some(workers[number % 4]), function, &arguments);
    }
    (0..4).for_each(|_| _ = measured.pair.frame(Kind::Running, 0.016, 1.0));
    let log = measured.pair.compare_logs();
    assert_eq!(log.matches("Script profiling is disabled - profiling request ignored").count(), 4 + 4, "{log}");
    assert_eq!(measured.compare_files(), "");
}
