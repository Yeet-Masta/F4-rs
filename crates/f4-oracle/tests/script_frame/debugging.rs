//! The functions of `Debug`: the game's own and those of the port, called by the same scripts.

use std::{cell::RefCell, collections::BTreeMap, ffi::c_void};

use f4_core::{name::Name, random::Random};
use f4_gameplay::scripts::{
    debug::{self, DebugHost as _, Logging},
    frame::Host as _,
};
use f4_oracle::game::{Game, game};
use f4_script::Value;

use super::{
    compiled::{Class, Function},
    deeds::{OURS, THEIRS},
    game::Budgets,
    kitchen::{Kitchen, Switches, now},
    original::{get, memory, text},
    pair::{Kind, Pair, files},
};

/// The functions as the game's own script declares them, and whether they return something.
const FUNCTIONS: [(&str, &str); 29] = [
    ("None CenterOnCell(string name)", "a"),
    ("float CenterOnCellAndWait(string name)", "a"),
    ("float PlayerMoveToAndWait(string name)", "a"),
    ("None CloseUserLog(string name)", "log"),
    ("None DumpAliasData(Quest it)", "None"),
    ("None DumpEventRegistrations(ScriptObject it)", "someone"),
    ("None EnableAI(bool on)", "on"),
    ("None EnableCollisions(bool on)", "on"),
    ("None EnableDetection(bool on)", "on"),
    ("None EnableMenus(bool on)", "on"),
    ("string GetConfigName()", ""),
    ("string GetPlatformName()", ""),
    ("string GetVersionNumber()", ""),
    ("None MessageBox(string text)", "a"),
    ("None Notification(string text)", "a"),
    ("bool OpenUserLog(string name)", "log"),
    ("None QuitGame()", ""),
    ("None SetGodMode(bool on)", "on"),
    ("None ShowRefPosition(ObjectReference it)", "None"),
    ("None StartScriptProfiling(string name)", "a"),
    ("None StartStackProfiling()", ""),
    ("None StartStackRootProfiling(string name, ScriptObject it)", "a someone"),
    ("None StopScriptProfiling(string name)", "a"),
    ("None StopStackProfiling()", ""),
    ("None StopStackRootProfiling(string name, ScriptObject it)", "a someone"),
    ("None Trace(string text, int severity)", "a severity"),
    ("None TraceFunction(string text, int severity)", "a severity"),
    ("None TraceStack(string text, int severity)", "a severity"),
    ("bool TraceUser(string log, string text, int severity)", "log a severity"),
];

fn name_of(signature: &str) -> &str {
    signature.split(['(', ' ']).nth(1).unwrap()
}

/// A class that declares them, one that calls each, and those that they name.
fn classes() -> Vec<Class> {
    let class = |name, parent, functions: Vec<Function>| Class {
        name,
        parent,
        states: vec![("", functions)],
        ..Class::default()
    };
    let declared = FUNCTIONS.map(|(signature, _)| Function { is_native: true, ..Function::global(signature, "", "") });
    let callers = FUNCTIONS.map(|(signature, given)| {
        let (kind, name) = (signature.split(' ').next().unwrap(), name_of(signature));
        // A variable of the compiler with a long value, one with a short value, and one with a long name.
        let locals = format!(
            "{kind} r, string ::temp0, int ::temp1, float aNameThatIsLongerThanTheLogHasRoomFor, ScriptObject someone, int[] list"
        );
        let code = format!(
            "
            Assign ::temp0 \"hidden\"
            Assign ::temp1 7
            ArrayCreate list 2
            JumpUnless on 2
            Cast someone self
            CallStatic Debug {name} r {given}
            Return r
            "
        );
        let signature = format!("{kind} Do{name}(string a, string log, bool on, int severity)");
        Function::new(&signature, &locals, &code)
    });
    vec![
        class("Debug", "", declared.into()),
        class("Tester", "ScriptObject", callers.into()),
        class("Quest", "ScriptObject", Vec::new()),
        class("ObjectReference", "ScriptObject", Vec::new()),
    ]
}

thread_local! {
    /// What the original wrote into logs of users, by their names.
    static USER_LOGS: RefCell<BTreeMap<String, String>> = RefCell::default();
}

fn note(text: String) {
    THEIRS.with_borrow_mut(|diary| diary.events.push(text));
}

/// # Safety
///
/// It has to be text that ends with a zero.
unsafe fn plain(text: *const u8) -> String {
    // SAFETY: the caller vouches for it.
    unsafe { f4_oracle::game::text(text) }
}

/// Stands in for `GameScript::Logger::PostErrorImpl`.
extern "win64" fn write_user(logger: usize, message: usize, _severity: u32) {
    /// Where an `ErrorLogger` has its name.
    const NAME: usize = 0x60;
    let mut told = 0_usize;
    call!(get::<usize>(get(message, 0), 8), message, &raw mut told => usize);
    let (name, told) = (text((logger + NAME) as _), text(&raw const told));
    USER_LOGS.with_borrow_mut(|logs| *logs.entry(name).or_default() += &format!("{}\n", told.trim_end_matches('\n')));
}

/// Stands in for `PlayerCharacter::CenterOnCell`.
unsafe extern "win64" fn center(_: usize, name: *const u8, _: usize) -> bool {
    // SAFETY: the game passes a name.
    note(format!("cell {}", unsafe { plain(name) }));
    true
}

/// Stands in for `ProcessLists::EnableAI`.
extern "win64" fn enable_minds(_: usize, is_on: bool) {
    note(format!("minds {is_on}"));
}

/// Stands in for `TES::SetCollisionState`.
extern "win64" fn disable_collisions(_: usize, is_off: bool) {
    note(format!("collisions {}", !is_off));
}

/// Stands in for `ProcessLists::ForHighProcessArray`, which lets all actors near the player forget whom they noticed.
extern "win64" fn forget_all(_: usize, _: usize) {
    note("forget all".into());
}

/// Stands in for `PlayerCharacter::SetGodMode`.
extern "win64" fn set_god_mode(is_on: bool) {
    note(format!("god {is_on}"));
}

/// Stands in for `MessageMenuManager::CreateOKMessage`.
unsafe extern "win64" fn show_box(_: usize, _title: *const u8, text: *const u8) {
    // SAFETY: the game passes texts.
    note(format!("box {}", unsafe { plain(text) }));
}

/// Stands in for `SendHUDMessage::ShowHUDMessage`.
unsafe extern "win64" fn notify(text: *const u8) {
    // SAFETY: as above.
    note(format!("notice {}", unsafe { plain(text) }));
}

extern "win64" fn nothing() -> usize {
    0
}

/// Stands in for `VirtualMachine::DumpEventRelayInformationToLog`, with the lines that the port gets from its game.
extern "win64" fn list_registrations(_: usize) {
    /// `GameVM::LogMessage`, and the only `GameVM`.
    const LOG: usize = 0x1_413b_dec0;
    const KEEPER: usize = 0x1_458d_3308;
    for line in [c"\tone", c"\tanother"] {
        call!(LOG, get::<usize>(KEEPER, 0), line.as_ptr(), 0 => usize);
    }
}

/// Where the game has the addresses of its only `ProcessLists`, `UI`, `TES` and player.
const ACTORS: usize = 0x1_458c_ee98;
const MENUS: usize = 0x1_458d_0898;
const WORLD: usize = 0x1_45aa_4288;
const PLAYER: usize = 0x1_45aa_4388;
const PROGRAM: usize = 0x1_45aa_4278;

fn prepare(game: &mut Game) {
    /// What parts of `DumpEventRegistrationsToLog` say about timers, distances and the like.
    const LISTS: [usize; 12] = [
        0x1_412c_bbf0,
        0x1_412e_c210,
        0x1_4131_39b0,
        0x1_4147_b100,
        0x1_4132_8a50,
        0x1_4133_0eb0,
        0x1_4133_7860,
        0x1_4135_3f60,
        0x1_4146_c220,
        0x1_4146_e7c0,
        0x1_4147_4f60,
        0x1_4147_fc40,
    ];
    /// `RegisterSink` and `UnregisterSink` for who comes into a cell, and the search for a form by its name.
    const OTHERS: [usize; 3] = [0x1_40c2_ed60, 0x1_40c3_0000, 0x1_4015_2d40];
    let replaced: [(usize, *const c_void); 10] = [
        (0x1_4131_bba0, write_user as _),
        (0x1_40e9_a990, center as _),
        (0x1_40f0_70d0, enable_minds as _),
        (0x1_400f_bfe0, disable_collisions as _),
        (0x1_413b_c0c0, forget_all as _),
        (0x1_40ea_3b90, set_god_mode as _),
        (0x1_412a_da10, show_box as _),
        (0x1_40ae_1e90, notify as _),
        (0x1_4273_d430, list_registrations as _),
        (0x1_412e_3de0, nothing as _),
    ];
    // SAFETY: the stand-ins have the signatures of the originals, as far as they use it. The objects are as large as the
    // functions of `Debug` need them, and the player has a process without knowledge.
    unsafe {
        replaced.into_iter().for_each(|(address, function)| game.replace(address, function));
        LISTS.into_iter().chain(OTHERS).for_each(|address| game.replace(address, nothing as _));
        [ACTORS, MENUS, WORLD, PLAYER].into_iter().for_each(|place| *game.global::<usize>(place) = memory(0x2000));
        *((*game.global::<usize>(PLAYER) + 0x300) as *mut usize) = memory(0x20);
    }
}

const BUDGETS: Budgets = Budgets { update: 9.9, scripts: 9.9, loading: 1.0 };

/// Both with the functions of `Debug`.
fn pair(game: &mut Game, logging: Logging) -> Pair<'_> {
    prepare(game);
    USER_LOGS.take();
    let mut pair = Pair::new(game, &files(classes().into_iter().chain(super::deeds::classes())), BUDGETS, logging);
    // The game knows its classes by these numbers.
    pair.original.register(0x50, "Quest");
    pair.original.register(0x40, "ObjectReference");
    /// `GameScript::BindDebugToScript`.
    const BIND: usize = 0x1_413b_a570;
    call!(BIND, &raw const pair.original.machine => usize);
    assert_eq!(pair.original.log(), [], "the scripts declare what the game has");
    pair.add(debug::add_to::<Kitchen>);
    pair
}

/// Every function with any arguments, called by a script, and some by the game itself. The original only takes them if the
/// script declares what it has, and the port too. When they are called shows whether that happens at once.
#[test]
#[ignore = "needs the game's executable"]
fn scripts_debug_the_same() {
    const TEXTS: [&str; 5] = ["", "Sanctuary", "two\nlines", "100 %s", "ends with a line\n"];
    const LOGS: [&str; 5] = ["Mine", "mine", "Her Log_2", "no/way", ""];

    let mut game = game();
    let (mut events, mut ended) = (0, 0);
    let mut all = String::new();
    let mut user_lines = 0;
    for seed in 0..60 {
        let mut random = Random::new(seed);
        let logging = Logging { is_on: true, has_traces: seed % 6 != 0 };
        let mut pair = pair(&mut game, logging);
        // Each call has an object of its own, so that none waits for another.
        let testers: Vec<_> = (0..120).map(|number| pair.object("Tester", 0x801 + 2 * number)).collect();
        for number in 0..120 {
            let name = match random.below(3) {
                0 => ["OpenUserLog", "TraceUser", "TraceUser", "CloseUserLog"][random.below(4) as usize],
                _ => name_of(FUNCTIONS[random.below(29) as usize].0),
            };
            let arguments = [
                Value::Text(TEXTS[random.below(5) as usize].into()),
                Value::Text(LOGS[random.below(5) as usize].into()),
                Value::Bool(random.below(2) == 0),
                Value::Integer(random.below(6) as i32 - 1),
            ];
            pair.start(number, "Tester", Some(testers[number as usize]), &format!("Do{name}"), &arguments);
            if random.below(8) == 0 {
                let arguments = [arguments[0].clone(), arguments[3].clone()];
                let name = ["Trace", "TraceStack", "TraceFunction"][random.below(3) as usize];
                pair.start(1000 + number, "Debug", None, name, &arguments);
            }
            // Time passes only between frames.
            for diary in [&OURS, &THEIRS] {
                diary.with_borrow_mut(|diary| diary.act("Spend", 0, "time", 700));
            }
            if random.below(6) == 0 {
                arrive(&mut pair);
            }
            let happened = pair.frame(Kind::Running, 0.016, 1.0);
            events += happened.events;
            ended += happened.ended;
            compare_switches(&pair);
        }
        // The original has one traveller for all machines.
        arrive(&mut pair);
        all += &pair.compare_logs();
        for (name, theirs) in USER_LOGS.take() {
            let ours = user_log(&mut pair.kitchen, &name);
            user_lines += ours.lines().count();
            assert!(!ours.is_empty() && theirs.ends_with(&ours), "the log {name}: ours {ours}, theirs {theirs}");
        }
    }
    println!("{events} events, {ended} ended, {} lines, {user_lines} in logs of users", all.lines().count());
    assert!(events > 7_000 && ended > 5_000 && user_lines > 200);
    for wanted in [
        "out of range: 3",
        "does not exist on stack",
        "profiling request ignored",
        "with no name",
        "already teleporting",
        "could not find destination",
        "None quest's aliases",
        "None script's event",
        "[aNameThatIsLongerThanTheLogHa]",
    ] {
        let count = all.to_lowercase().matches(&wanted.to_lowercase()).count();
        assert!(count >= 5, "{wanted} is there only {count} times");
    }
    assert!(!all.contains("hidden"), "variables of the compiler are not shown");
}

/// The player comes into a cell: `LatentPlayerMover::ProcessEvent`.
fn arrive(pair: &mut Pair<'_>) {
    const MOVER: usize = 0x1_413b_ea10;
    // What has happened is a number behind another one, and 0 if somebody comes.
    let event = [0_usize; 2];
    let mover = call!(MOVER, 0 => usize);
    call!(0x1_413b_e920, mover, &raw const event, 0 => usize);
    let request = pair.kitchen.travel().arrive(now());
    pair.kitchen.requests().extend(request);
}

/// The files of a user's log that are kept, from the oldest one, without the first lines. Their names are spelled as the
/// program saw them first, which another test may have done.
fn user_log(kitchen: &mut Kitchen, name: &str) -> String {
    let name = Name::new(name);
    (0..4).rev().map(|number| kitchen.log(&format!("User/{name}.{number}.log"))).collect()
}

fn compare_switches(pair: &Pair<'_>) {
    let flag = |object: usize, place: usize| get::<bool>(get(object, 0), place);
    let theirs =
        Switches { has_menus: flag(MENUS, 0x248), has_detection: flag(ACTORS, 0x30), is_over: flag(PROGRAM, 0x24) };
    assert_eq!(pair.kitchen.switches, theirs);
}
