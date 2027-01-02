//! Lines about scripts change both machines in the same way, and print the same.

use std::{cell::RefCell, collections::HashMap, ffi::c_void, sync::Arc};

use f4_core::{name::Name, random::Random};
use f4_formats::script::Script;
use f4_forms::{FormId, Forms};
use f4_gameplay::{
    Engine,
    commands::{
        Files as OtherFiles, Running,
        scripts::{Together, printing},
    },
    scripts::{
        debug::Logs,
        frame::{Clocks, Host, Loading, Scripts},
        later::{Done, Later},
    },
};
use f4_oracle::game::{Game, game, text};
use f4_script::{
    Finished, Handle, Limits, Natives, NoScript, ObjectId, Request, StackId, Surroundings, Time, Value,
    console::{Answer, Argument, World as _},
};
use f4_world::Reference;

use super::{
    asking::{Asked, Typed, replace_reader},
    made_up::{field, forms, record, words},
    printed::{replace_console, take_lines},
};
use crate::{
    compiled::{Access, Class, Function, Property},
    game::Keeper,
    original::{self, Files, Object, Original, get, make_text, memory},
};

/// The quest, the thing that has all scripts, and somebody else.
const FEAST: u32 = 0x800;
const TABLE: u32 = 0xff00_0802;
const GUEST: u32 = 0xff00_0803;
const PLAYER: u32 = 0x14;

/// What one can call forms of the plugin: their names, numbers and types in the game.
const NAMED: [(&str, u32, u8); 3] = [("Feast", FEAST, QUEST), ("Spoon", 0x811, 0x23), ("Ladle", 0x812, 0x23)];
/// The type of quests, and what scripts count as the type of aliases.
const QUEST: u8 = 0x50;
const ALIAS: u32 = 0xa0;
/// The class of the game for things with odd numbers.
const ACTOR: u32 = 0x41;
/// The aliases of the quest.
const ALIASES: [(&str, u32); 2] = [("Cook", 3), ("Waiter", 7)];

/// Whether something is of a class of the game.
fn is_kind(handle: Handle, class: &str) -> Option<bool> {
    match class.to_ascii_lowercase().as_str() {
        "scriptobject" => Some(true),
        "form" => Some(matches!(handle, Handle::Form(_))),
        "alias" => Some(matches!(handle, Handle::Alias { .. })),
        "actor" => Some(matches!(handle, Handle::Form(FormId(id)) if id % 2 == 1)),
        _ => None,
    }
}

// The game's side.

thread_local! {
    /// The made-up forms of the game, by their numbers. They are never freed.
    static FORMS: RefCell<HashMap<u32, usize>> = RefCell::default();
}

fn form(id: u32, kind: u8) -> usize {
    FORMS.with_borrow_mut(|forms| {
        *forms.entry(id).or_insert_with(|| {
            let form = memory(0x300);
            // SAFETY: the fields for the number and the type of a form.
            unsafe {
                *((form + 0x14) as *mut u32) = id;
                *((form + 0x1a) as *mut u8) = kind;
            }
            form
        })
    })
}

/// Stands in for `TESForm::GetFormByEditorID`.
unsafe extern "win64" fn form_by_name(name: *const u8) -> usize {
    // SAFETY: the game passes a name.
    let name = unsafe { text(name) };
    let found = NAMED.iter().find(|(other, ..)| other.eq_ignore_ascii_case(&name));
    found.map_or(0, |&(_, id, kind)| form(id, kind))
}

/// Stands in for `TESForm::GetFormByNumericID`.
extern "win64" fn form_by_number(id: u32) -> usize {
    let named = NAMED.iter().find(|(_, other, _)| *other == id);
    match (id, named) {
        (_, Some(&(_, _, kind))) => form(id, kind),
        (TABLE | GUEST | PLAYER, _) => form(id, 0x40),
        _ => 0,
    }
}

/// Stands in for `TESQuest::GetAlias`.
extern "win64" fn alias(_quest: usize, name: *const usize) -> usize {
    let name = original::text(name);
    let found = ALIASES.iter().find(|(other, _)| other.eq_ignore_ascii_case(&name));
    found.map_or(0, |&(_, number)| form(ALIAS << 16 | number, 0))
}

/// Stands in for `IObjectHandlePolicy::GetHandleForObject`.
extern "win64" fn handle_of(_: usize, kind: u32, object: usize) -> u64 {
    if object == 0 {
        return Handle::NONE;
    }
    let number: u32 = get(object, 0x14);
    let handle = if kind == ALIAS {
        Handle::Alias { quest: FormId(FEAST), alias: number as u16 }
    } else {
        Handle::Form(FormId(number))
    };
    handle.bits()
}

/// Stands in for `IObjectHandlePolicy::HandleIsType` and `HandleObjectAvailable`.
extern "win64" fn is_type(_: usize, kind: u32, handle: u64) -> bool {
    let class = match kind {
        0 => "Form",
        ALIAS => "Alias",
        ACTOR => "Actor",
        _ => return handle != Handle::NONE,
    };
    Handle::from_bits(handle).is_some_and(|handle| is_kind(handle, class).unwrap())
}

extern "win64" fn nothing() -> usize {
    0
}

/// Stands in for `VirtualMachine::IsCompletelyFrozen`. Only one thread runs here, so nobody has to be waited for.
extern "win64" fn stands_still(_: usize) -> bool {
    true
}

/// Lets the game find the made-up forms.
fn prepare(game: &mut Game) {
    crate::game::prepare(game);
    replace_reader(game);
    replace_console(game);
    // SAFETY: the stand-ins have the signatures of the originals. For those that do nothing, it does not matter. They go
    // through the timers of a script, and print the aliases of a quest.
    unsafe {
        game.replace(0x1_4015_2eb0, form_by_name as *const c_void);
        game.replace(0x1_4015_2c90, form_by_number as *const c_void);
        game.replace(0x1_405d_9930, alias as *const c_void);
        for address in [0x1_4146_e560, 0x1_4146_e680, 0x1_405d_ca50] {
            game.replace(address, nothing as *const c_void);
        }
        game.replace(0x1_4273_2090, stands_still as *const c_void);
        // The player.
        *game.global::<usize>(0x1_45aa_4388) = form(PLAYER, 0x40);
    }
}

/// Chooses what is selected, and the quest whose aliases need no quest in front.
fn choose(game: &Game, selected: u32, quest: Option<u32>) {
    const SELECTED: usize = 0x878;
    const QUEST_OF_SCOPE: usize = 0x1_45ad_b408;
    // SAFETY: both have the address of a form, or nothing.
    unsafe {
        *game.thread_local(SELECTED) = if selected == 0 { 0 } else { form(selected, 0x40) };
        *game.global(QUEST_OF_SCOPE) = quest.map_or(0, |quest| form(quest, QUEST));
    }
}

// Our side.

/// A game that only has scripts.
struct Home {
    files: Files,
    requests: Vec<Request>,
    later: Later<()>,
    logs: Logs,
}

impl Surroundings for Home {
    fn script(&mut self, class: Name) -> Result<Script, NoScript> {
        let file = self.files.get(&class.to_lowercase()).ok_or(NoScript::Missing)?;
        Ok(Script::read(file).unwrap())
    }

    fn describe(&self, handle: Option<Handle>) -> String {
        format!("{:08X}", handle.map_or(Handle::NONE, Handle::bits))
    }

    fn is_kind(&self, handle: Handle, class: Name) -> Option<bool> {
        is_kind(handle, &class)
    }
}

impl Host for Home {
    type Deed = ();

    fn requests(&mut self) -> &mut Vec<Request> {
        &mut self.requests
    }

    fn later(&mut self) -> &mut Later<()> {
        &mut self.later
    }

    fn logs(&mut self) -> &mut Logs {
        &mut self.logs
    }

    fn add_what_is_due(&mut self, _: &Clocks) {}

    fn carry_out(&mut self, _: StackId, (): &mut ()) -> Done {
        Done::Unnoticed
    }

    fn finished(&mut self, _: Finished) {}
}

struct NoFiles;

impl OtherFiles for NoFiles {
    fn ini_setting(&self, _: &str) -> Answer {
        0.0.into()
    }

    fn set_ini_setting(&mut self, _: &str, _: &str) -> Vec<String> {
        Vec::new()
    }

    fn batch_file(&mut self, _: &str) -> Option<String> {
        None
    }
}

fn plugin() -> Forms {
    let aliases = ALIASES.iter().flat_map(|(name, number)| {
        [field(b"ALST", &number.to_le_bytes()), words(b"ALID", name), field(b"FNAM", &[0; 4]), field(b"ALED", &[])]
    });
    let quest: Vec<_> = [words(b"EDID", "Feast"), field(b"DNAM", &[0; 12])].into_iter().chain(aliases).collect();
    forms(&[
        record(b"QUST", FEAST, 0, &quest),
        record(b"MISC", 0x811, 0, &[words(b"EDID", "Spoon")]),
        record(b"MISC", 0x812, 0, &[words(b"EDID", "Ladle")]),
    ])
}

/// Both machines with the same scripts.
struct Both<'a> {
    original: Original<'a>,
    scripts: Scripts<Home>,
    home: Home,
    engine: Engine,
    /// The commands that the test has asked for so far.
    asked: HashMap<&'static str, Asked>,
}

impl<'a> Both<'a> {
    fn new(game: &'a mut Game, files: &Files) -> Self {
        prepare(game);
        let names = ["SetPapyrusVar", "SetPapyrusQuestVar", "CallFunction", "CallQuestFunction", "CallGlobalFunction"];
        let others = [
            "AttachPapyrusScript",
            "DumpPapyrusStacks",
            "ShowQuestVars",
            "StartPapyrusScriptProfile",
            "StopPapyrusScriptProfile",
            "StartPapyrusFormProfile",
            "StopPapyrusFormProfile",
            "StartPapyrusStackRootProfile",
            "StopPapyrusStackRootProfile",
            "TogglePapyrusGlobalProfiler",
        ];
        let asked = names.into_iter().chain(others).map(|name| (name, Asked::named(game, name))).collect();
        let original = Original::new(game, Files::clone(files));
        for (number, class) in [(0, "Form"), (ALIAS, "Alias"), (ACTOR, "Actor")] {
            original.register(number, class);
        }
        Keeper::new(&original);
        // Who knows what things are. The test wants more of it than the tests of the machine.
        const THINGS: usize = 0x90;
        let functions: usize = get(get(original.machine, THINGS), 0);
        for (place, function) in [(1, is_type as *const c_void), (3, is_type as _), (7, handle_of as _)] {
            // SAFETY: the table belongs to this machine alone, and has room for 24 functions.
            unsafe { *((functions + place * 8) as *mut *const c_void) = function };
        }
        let mut engine = Engine { forms: Arc::new(plugin()), ..Engine::default() };
        for id in [TABLE, GUEST, PLAYER] {
            engine.references.add(Reference::object(FormId(id))).unwrap();
        }
        Self {
            original,
            scripts: Scripts::new(Limits::default(), &Loading::default(), Natives::default()),
            home: Home {
                files: Files::clone(files),
                requests: Vec::new(),
                later: Later::default(),
                logs: Logs::default(),
            },
            engine,
            asked,
        }
    }

    /// Puts a script of a class on something in both.
    fn bind(&mut self, class: &str, handle: Handle) -> (Object, ObjectId) {
        let theirs = self.original.object(class).unwrap_or_else(|| panic!("{class}: {:?}", self.original.log()));
        self.original.bind(theirs, handle.bits());
        let ours = self.scripts.machine.create(&mut self.home, Name::new(class)).unwrap();
        self.scripts.machine.bind(ours, handle);
        (theirs, ours)
    }

    /// Carries out a command with both, and gives back what the game printed.
    fn carry_out(
        &mut self,
        game: &GamePlace,
        name: &str,
        about: u32,
        typed: &[Typed],
        scope: Option<u32>,
    ) -> Vec<String> {
        let asked = &self.asked[name];
        game.with(|game| choose(game, about, scope));
        let theirs = game.with(|game| asked.carry_out(game, if about == 0 { 0 } else { form(about, 0x40) }, typed));
        let printed = take_lines();

        let arguments: Vec<Argument> = typed.iter().map(|typed| typed.ours.clone()).collect();
        let (mut files, mut quest) = (NoFiles, scope.map(FormId));
        let mut together = Together { scripts: &mut self.scripts, engine: &mut self.home };
        let mut running = Running::new(&mut self.engine, &mut files);
        running.lent.scripts = Some(&mut together);
        running.lent.scope_quest = Some(&mut quest);
        let ours = running.change_scripts(&asked.call(about, &arguments));
        let what = format!("{name} about {about:x} with {arguments:?}");
        let small = |lines: &[String]| lines.join("\n").to_lowercase();
        assert_eq!(small(&running.lines), small(&printed), "{what}");
        assert_eq!(ours.is_some(), theirs.is_some(), "{what}");
        printed
    }

    /// Lets both machines do what they were asked for.
    fn settle(&mut self) {
        const BUDGET: f32 = 1e6;
        for _ in 0..4 {
            self.original.update(BUDGET);
            self.original.run_scripts(BUDGET);
            let mut clock = || std::time::Duration::ZERO;
            let Scripts { machine, natives, .. } = &mut self.scripts;
            machine.update(natives, &mut self.home, Time::new(std::time::Duration::from_secs(1), &mut clock));
            machine.run_scripts(natives, &mut self.home, Time::new(std::time::Duration::ZERO, &mut clock));
        }
    }

    fn assert_same(&self, objects: &[(Object, ObjectId)], what: &str) -> Vec<Value> {
        let mut all = Vec::new();
        for &(theirs, ours) in objects {
            let (names, ours): (Vec<_>, Vec<_>) = self.scripts.machine.variables(ours).into_iter().unzip();
            let original = self.original.variables(theirs);
            // The game has them in the order of a hash table.
            let theirs: Vec<_> = names.iter().map(|name| original[place_of(theirs, name)].clone()).collect();
            // The game keeps each text in the case in which it has seen it first.
            let small =
                |values: &[Value]| values.iter().map(|value| format!("{value:?}").to_lowercase()).collect::<Vec<_>>();
            assert_eq!(small(&ours), small(&theirs), "{what}: {names:?}");
            all.extend(ours);
        }
        all
    }
}

/// Where the game has a variable of an object.
fn place_of(object: Object, name: &str) -> usize {
    /// `ObjectTypeInfo::GetVariableIndex`.
    const PLACE: usize = 0x1_426f_4780;
    let name = make_text(name);
    call!(PLACE, get::<usize>(object.0, 8), &raw const name => u32) as usize
}

/// The game, which the machine has borrowed already. The commands only call its functions, as the stand-ins do.
struct GamePlace(*const Game);

impl GamePlace {
    fn with<R>(&self, act: impl FnOnce(&Game) -> R) -> R {
        // SAFETY: the guard of the test lives longer, and nobody replaces a function while a command runs.
        act(unsafe { &*self.0 })
    }
}

fn variable(name: &'static str, kind: &'static str, value: &'static str) -> (&'static str, &'static str, &'static str) {
    (name, kind, value)
}

fn automatic(name: &'static str, kind: &'static str, variable: &'static str) -> Property {
    Property { name, kind, access: Access::Variable(variable, true, true) }
}

/// The classes of the game, and scripts with functions that note down what they get.
fn classes() -> Vec<Class> {
    let native = |name, parent| Class { name, parent, ..Class::default() };
    let take = || {
        Function::new(
            "Take(int a, float b, bool c, string d, Form e, Actor f, Cook g, Alias h, ScriptObject i)",
            "",
            "Assign count a\nAssign weight b\nAssign ready c\nAssign word d\nAssign thing e\nAssign who f\n\
             Assign cook g\nAssign role h\nAssign any i",
        )
    };
    vec![
        native("ScriptObject", ""),
        native("Form", "ScriptObject"),
        native("Actor", "Form"),
        native("Alias", "ScriptObject"),
        Class {
            name: "Cook",
            parent: "Form",
            variables: vec![
                variable("count", "Int", "4"),
                variable("weight", "Float", "1.5"),
                variable("ready", "Bool", "true"),
                variable("word", "String", "\"salt\""),
                variable("thing", "Form", "None"),
                variable("who", "Actor", "None"),
                variable("cook", "Cook", "None"),
                variable("role", "Alias", "None"),
                variable("any", "ScriptObject", "None"),
                variable("const limit", "Int", "12"),
                variable("list", "Int[]", "None"),
                variable("::Spice_var", "String", "\"pepper\""),
                variable("::Heat_var", "Float", "0.015625"),
                variable("::Pots_var", "Int", "-3"),
                variable("::Open_var", "Bool", "false"),
                variable("::Helper_var", "Form", "None"),
            ],
            properties: vec![
                automatic("Spice", "String", "::Spice_var"),
                automatic("Heat", "Float", "::Heat_var"),
                automatic("Pots", "Int", "::Pots_var"),
                automatic("Open", "Bool", "::Open_var"),
                automatic("Helper", "Form", "::Helper_var"),
            ],
            states: vec![(
                "",
                vec![
                    take(),
                    Function::new("Boil(int a)", "", "Assign count a"),
                    Function::new("OnlyStruct(int[] a)", "", "Assign list a"),
                    Function::new("Nothing()", "", "Assign count 99"),
                ],
            )],
            ..Class::default()
        },
        Class {
            name: "Chef",
            parent: "Cook",
            variables: vec![variable("hat", "Int", "1"), variable("::Stars_var", "Int", "2")],
            properties: vec![automatic("Stars", "Int", "::Stars_var")],
            states: vec![("", vec![Function::new("Wear(int a)", "", "Assign hat a")])],
            ..Class::default()
        },
        Class {
            name: "Eater",
            parent: "Form",
            variables: vec![variable("meals", "Int", "0")],
            states: vec![(
                "",
                vec![
                    Function::new("Eat(int a)", "", "Assign meals a"),
                    Function::new("Boil(int a)", "", "Assign meals a"),
                    Function::global("int Total(int a, Form b)", "", "Return a"),
                ],
            )],
            ..Class::default()
        },
        native("Empty", "Form"),
        // The properties of the parent are in no group.
        Class {
            name: "Plain",
            parent: "Form",
            variables: vec![variable("::Salt_var", "Int", "1")],
            properties: vec![automatic("Salt", "Int", "::Salt_var")],
            ..Class::default()
        },
        Class {
            name: "Host",
            parent: "Plain",
            variables: vec![variable("::Door_var", "Int", "2")],
            properties: vec![automatic("Door", "Int", "::Door_var")],
            ..Class::default()
        },
    ]
}

/// Puts the properties of a class into groups. The made-up files have none.
fn with_groups(file: &[u8], class: &str, groups: &[(&str, &[&str])]) -> Vec<u8> {
    /// What stands before the names, and what comes behind the debug information of a class without groups and structs:
    /// no groups, no structs, no flags, and one class whose name is the first one.
    const START: usize = 8 + 8 + 3 * 2;
    const BEHIND: [u8; 10] = [0, 0, 0, 0, 0, 0, 1, 0, 0, 0];

    let count = usize::from(u16::from_le_bytes([file[START], file[START + 1]]));
    let (mut names, mut place) = (Vec::new(), START + 2);
    for _ in 0..count {
        let length = usize::from(u16::from_le_bytes([file[place], file[place + 1]]));
        names.push(String::from_utf8(file[place + 2..][..length].to_vec()).unwrap());
        place += 2 + length;
    }
    let end = place + file[place..].windows(BEHIND.len()).position(|bytes| bytes == BEHIND).unwrap();
    let mut made = Vec::new();
    let mut number = |name: &str| {
        let index = names.iter().position(|other| other == name).unwrap_or_else(|| {
            names.push(name.to_owned());
            names.len() - 1
        });
        (index as u16).to_le_bytes()
    };
    made.extend((groups.len() as u16).to_le_bytes());
    for (name, properties) in groups {
        for name in [class, name, ""] {
            made.extend(number(name));
        }
        made.extend([0; 4]);
        made.extend((properties.len() as u16).to_le_bytes());
        for property in *properties {
            made.extend(number(property));
        }
    }
    let mut new = file[..START].to_vec();
    new.extend((names.len() as u16).to_le_bytes());
    for name in &names {
        new.extend((name.len() as u16).to_le_bytes());
        new.extend(name.as_bytes());
    }
    new.extend(&file[place..end]);
    new.extend(made);
    new.extend(&file[end + 2..]);
    new
}

fn files() -> Files {
    let bytes = |class: Class| {
        let file = class.file();
        let file = match class.name {
            "Cook" => with_groups(&file, "Cook", &[("Kitchen", &["Pots", "Heat"]), ("Doors", &["Open"])]),
            "Host" => with_groups(&file, "Host", &[("Doors", &["Door"])]),
            _ => file,
        };
        (class.name.to_lowercase(), file)
    };
    Files::new(classes().into_iter().map(bytes).collect())
}

/// All words that lines are made of.
const WORDS: [&str; 28] = [
    "",
    "1",
    "-7",
    "2.5",
    "1e3",
    "false",
    "0",
    "true",
    "None",
    "Spoon",
    "ladle",
    "811",
    "812",
    "Feast",
    "player",
    "selected",
    "Feast.Cook",
    "Cook",
    "feast.waiter",
    "Spoon.Cook",
    "Feast.Nobody",
    "ff000803",
    "FF000802",
    "zzz",
    "99999999999",
    ".Cook",
    "12abc",
    "a word with spaces",
];

fn pick<T: Copy>(random: &mut Random, from: &[T]) -> T {
    from[random.below(from.len() as u32) as usize]
}

fn arguments(random: &mut Random, most: u32) -> Vec<Typed> {
    (0..random.below(most + 1)).map(|_| Typed::text(pick(random, &WORDS))).collect()
}

#[test]
#[ignore = "needs the game's executable"]
fn lines_call_the_same_functions() {
    const LINES: usize = 6000;
    const FUNCTIONS: [&str; 21] = [
        "",
        "Take",
        "take",
        "Boil",
        "Cook.Boil",
        "Eater.Boil",
        "Chef.Boil",
        "Wear",
        "Eat",
        "Nothing",
        "OnlyStruct",
        "Total",
        "Eater.Total",
        "Cook.Total",
        "Nobody.Total",
        "Nobody.Boil",
        "Cook.Nowhere",
        "Cook.",
        ".Wear",
        "Form.Boil",
        "Eater.Eat",
    ];
    let mut guard = game();
    let place = GamePlace(&raw const *guard);
    let mut both = Both::new(&mut guard, &files());
    let (table, guest) = (Handle::Form(FormId(TABLE)), Handle::Form(FormId(GUEST)));
    let quest = Handle::Form(FormId(FEAST));
    let on = [("Chef", table), ("Eater", table), ("Cook", guest), ("Cook", quest), ("Eater", quest)];
    let objects = on.map(|(class, handle)| both.bind(class, handle));

    let random = &mut Random::new(45);
    let (mut worked, mut printed, mut values) = (0, HashMap::<String, u32>::new(), Vec::<Value>::new());
    for line in 0..LINES {
        let (about, scope) = (pick(random, &[TABLE, GUEST, PLAYER, 0]), pick(random, &[None, Some(FEAST)]));
        let mut typed = vec![Typed::text(pick(random, &FUNCTIONS))];
        typed.extend(arguments(random, 10));
        let name = pick(random, &["CallFunction", "CallQuestFunction", "CallGlobalFunction"]);
        if name == "CallQuestFunction" {
            let given = pick(random, &[true, true, false]);
            typed.insert(0, if given { Typed::form(form(FEAST, QUEST), FEAST) } else { Typed::NOTHING });
        }
        let lines = both.carry_out(&place, name, about, &typed, scope);
        worked += usize::from(lines.is_empty());
        for line in lines {
            *printed.entry(line.split(' ').take(4).collect::<Vec<_>>().join(" ")).or_default() += 1;
        }
        both.settle();
        for value in both.assert_same(&objects, &format!("line {line}: {name} {typed:?}")) {
            if !values.contains(&value) {
                values.push(value);
            }
        }
    }
    println!("{worked} worked, {} values, {printed:#?}", values.len());
    assert!(worked > 300 && values.len() > 25);
}

#[test]
#[ignore = "needs the game's executable"]
fn lines_change_the_same_properties() {
    const LINES: usize = 3000;
    const NAMES: [&str; 13] = [
        "Spice",
        "heat",
        "Pots",
        "Open",
        "Helper",
        "Stars",
        "Pots_var",
        "pots_variable",
        "count",
        "::Pots_var",
        "",
        "Nobody",
        "_var",
    ];
    let mut guard = game();
    let place = GamePlace(&raw const *guard);
    let mut both = Both::new(&mut guard, &files());
    let (table, quest) = (Handle::Form(FormId(TABLE)), Handle::Form(FormId(FEAST)));
    let on = [("Eater", table), ("Chef", table), ("Cook", table), ("Cook", table), ("Cook", quest)];
    let objects = on.map(|(class, handle)| both.bind(class, handle));
    let random = &mut Random::new(46);
    let (mut before, mut changes) = (both.assert_same(&objects, "the start"), 0);
    for line in 0..LINES {
        let mut typed = vec![Typed::text(pick(random, &NAMES)), Typed::text(pick(random, &WORDS))];
        let name = pick(random, &["SetPapyrusVar", "SetPapyrusQuestVar"]);
        if name == "SetPapyrusQuestVar" {
            typed.insert(0, Typed::form(form(FEAST, QUEST), FEAST));
        }
        both.carry_out(&place, name, pick(random, &[TABLE, TABLE, PLAYER, 0]), &typed, None);
        both.settle();
        let after = both.assert_same(&objects, &format!("line {line}: {name} {typed:?}"));
        changes += usize::from(after != before);
        before = after;
    }
    println!("{changes} changes");
    assert!(changes > 300);
}

#[test]
#[ignore = "needs the game's executable"]
fn lines_put_the_same_scripts_on_things() {
    let mut guard = game();
    let place = GamePlace(&raw const *guard);
    let mut both = Both::new(&mut guard, &files());
    let random = &mut Random::new(47);
    for _ in 0..60 {
        let class = pick(random, &["Cook", "chef", "Eater", "Nobody", "", "Empty"]);
        let function = pick(random, &["", "Nothing", "Nowhere"]);
        let about = pick(random, &[TABLE, GUEST, 0]);
        both.carry_out(&place, "AttachPapyrusScript", about, &[class, function].map(Typed::text), None);
        both.settle();
        for id in [TABLE, GUEST] {
            let handle = Handle::Form(FormId(id));
            for class in ["Cook", "Chef", "Eater", "Empty"] {
                let machine = &both.scripts.machine;
                let objects = machine.objects_on(handle).iter();
                let ours = objects.filter_map(|&object| machine.class_of(object)).any(|own| own == Name::new(class));
                // A chef is a cook too, for the original's function.
                let has_chef =
                    machine.objects_on(handle).iter().any(|&one| machine.class_of(one) == Some(Name::new("Chef")));
                let ours = ours || class == "Cook" && has_chef;
                assert_eq!(both.original.has_script(handle.bits(), class), ours, "{class} on {id:x}");
            }
        }
    }
    let objects = both.scripts.machine.objects_on(Handle::Form(FormId(TABLE))).len();
    assert!(objects > 5, "{objects}");
}

#[test]
#[ignore = "needs the game's executable"]
fn the_log_says_the_same_about_what_runs() {
    let mut guard = game();
    let place = GamePlace(&raw const *guard);
    let mut both = Both::new(&mut guard, &files());
    both.bind("Eater", Handle::Form(FormId(TABLE)));
    both.original.log();
    both.scripts.machine.take_log();
    for count in 0..3 {
        both.carry_out(&place, "DumpPapyrusStacks", 0, &[], None);
        // The port does not say whether a stack stands still for a save, and what it keeps an object for.
        let theirs: Vec<_> = both.original.log().into_iter().map(|(_, text)| text.to_lowercase()).collect();
        let theirs = theirs.join("\n").replace(" (freeze state: unfrozen)", "");
        let theirs: Vec<_> = theirs.lines().filter(|line| !line.contains("unbind object")).collect();
        let home = &both.home;
        let ours = both.scripts.machine.take_log();
        let ours: Vec<_> = ours.iter().map(|report| report.text(|one| home.describe(one)).to_lowercase()).collect();
        assert_eq!(ours.join("\n"), theirs.join("\n"));
        assert!(ours.len() >= count, "{ours:?}");
        // This waits until the next update, which never comes.
        both.carry_out(&place, "CallFunction", TABLE, &["Eat", "7"].map(Typed::text), None);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn lines_about_measuring_say_the_same() {
    let mut guard = game();
    let place = GamePlace(&raw const *guard);
    let mut both = Both::new(&mut guard, &files());
    let feast = || Typed::form(form(FEAST, QUEST), FEAST);
    for (name, typed) in [
        ("StartPapyrusScriptProfile", vec![Typed::text("Cook")]),
        ("StopPapyrusScriptProfile", vec![Typed::text("Cook")]),
        ("StartPapyrusFormProfile", vec![feast()]),
        ("StopPapyrusFormProfile", vec![feast()]),
        ("StartPapyrusFormProfile", vec![Typed::NOTHING]),
        ("StopPapyrusFormProfile", vec![Typed::NOTHING]),
        ("StartPapyrusStackRootProfile", vec![Typed::text("Cook"), feast()]),
        ("StopPapyrusStackRootProfile", vec![Typed::text("")]),
        ("TogglePapyrusGlobalProfiler", vec![]),
    ] {
        assert_eq!(both.carry_out(&place, name, 0, &typed, None).len(), 1, "{name}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn scripts_are_shown_in_the_same_way() {
    const FILTERS: [&str; 20] = [
        "",
        "count",
        "o",
        "Pots",
        "pot*",
        "*t",
        "Cook.",
        "cook.pots",
        "Chef.hat",
        "*.e",
        "Nobody",
        "Nobody.count",
        "::",
        "::pots_var",
        "Stars",
        "Eater.nothing",
        "?ount",
        "r",
        "e.limit",
        "list",
    ];
    let mut guard = game();
    let place = GamePlace(&raw const *guard);
    let mut both = Both::new(&mut guard, &files());
    let quest = Handle::Form(FormId(FEAST));
    let feast = || Typed::form(form(FEAST, QUEST), FEAST);
    let mut shown = 0;
    for scripts in 0..5 {
        for filter in FILTERS {
            let asked = &both.asked["ShowQuestVars"];
            place.with(|game| asked.carry_out(game, 0, &[feast(), Typed::text(filter)])).unwrap();
            let mut theirs = take_lines();
            if let Some(end) = theirs.iter().position(|line| line.starts_with("--- Quest state")) {
                theirs.truncate(end);
            }
            let mut together = Together { scripts: &mut both.scripts, engine: &mut both.home };
            let heading = ["--- Papyrus ---------------------------------"];
            let ours = printing::variables_on(&mut together, quest, filter, &heading);
            // The game keeps each name in the case in which it has seen it first.
            let [small, theirs] = [&ours, &theirs].map(|lines| lines.join("\n").to_lowercase());
            assert_eq!(small, theirs, "{scripts} scripts, {filter}");
            shown += ours.len();
        }
        let Some(class) = ["Eater", "Chef", "Empty", "Host"].get(scripts) else { break };
        both.bind(class, quest);
        // Something in the variables that is a thing of the game, and a long text.
        let long = "long ".repeat(60);
        let words = ["Chef.Take", "-5", "0.1", "0", &long, "Spoon", "811", "none", "Feast.Cook", "Spoon"];
        let typed = [vec![feast()], words.map(Typed::text).to_vec()].concat();
        both.carry_out(&place, "CallQuestFunction", 0, &typed, None);
        both.settle();
    }
    println!("{shown} lines");
    assert!(shown > 300);
}
