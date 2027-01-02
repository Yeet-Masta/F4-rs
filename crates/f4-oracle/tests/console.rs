//! Compiles and runs made-up and broken lines with the game's own console and with the port.

#[macro_use]
#[path = "console/original.rs"]
mod original;
#[path = "console/lines.rs"]
mod lines;
#[path = "console/world.rs"]
mod world;

use std::{fs, path::Path, sync::LazyLock};

use f4_formats::plugin::{self, Fields, Item, Items, Tag};
use f4_forms::FormId;
use f4_oracle::data;
use f4_script::console::{self, Command, Commands, Console, Group, Kind, Memory, Origin, Session};

use self::{
    lines::Lines,
    original::{Original, original, same},
    world::{Argument, Log, Ours, World},
};

/// The commands of the owner's executable, as the port finds them.
static COMMANDS: LazyLock<Commands> = LazyLock::new(|| {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/kit/game/Fallout4.exe");
    Commands::find(&fs::read(path).unwrap()).unwrap()
});

/// What the port makes of a text, in the words of the test.
fn compile(text: &str, origin: Origin) -> original::Compiled {
    let mut world = World::new();
    let compiled = console::compile(&COMMANDS, &Ours(&mut world), text, origin);
    // For scripts, the game only prints what its makers should see.
    let is_printed = |line: &String| origin == Origin::Console || line.starts_with("Param type");
    let is_good = compiled.script.is_some();
    let script = compiled.script.unwrap_or_default();
    original::Compiled {
        is_good,
        lines: compiled.messages.into_iter().filter(is_printed).collect(),
        code: script.code,
        references: script
            .references
            .into_iter()
            .map(|it| (it.name, it.form.map_or(0, |form| form.id.0), it.variable))
            .collect(),
        variables: script
            .variables
            .into_iter()
            .enumerate()
            .map(|(i, it)| (it.name, i as u32 + 1, it.is_whole))
            .collect(),
    }
}

fn run(text: &str, selected: u32) -> Log {
    let mut world = World::new();
    let compiled = console::compile(&COMMANDS, &Ours(&mut world), text, Origin::Console);
    world.log.lines = compiled.messages;
    if let Some(script) = compiled.script {
        let mut session = Session::default();
        session.selected = (selected != 0).then_some(FormId(selected));
        let mut memory = Memory::new(&script);
        console::run(&COMMANDS, &script, &mut memory, Origin::Console, &mut session, &mut Ours(&mut world));
        // The commands of the game are only stand-ins here, which do not print their answers.
        world.log.lines.retain(|line| !line.contains(" >> "));
    }
    world.log
}

/// The port does not begin with a command that cannot read its arguments, and has nothing to say about that.
fn tidy(theirs: &mut Log) {
    theirs.commands.retain(|(_, _, arguments)| arguments.is_some());
    theirs.lines.retain(|line| !line.ends_with("unimplemented in Script::ParseParameters."));
}

/// Compares what becomes of a text. Says whether a command in it was carried out.
fn check(original: &Original, text: &str) -> bool {
    for origin in [Origin::Console, Origin::Script] {
        let theirs = original.compile(text, origin == Origin::Console);
        let ours = compile(text, origin);
        // The original takes what it says for a format, and prints what is left in memory.
        if ours.lines.iter().any(|line| line.contains('%')) {
            return false;
        }
        assert_eq!(ours, theirs, "{origin:?}: {text:?}");
    }
    let mut is_good = false;
    for selected in [0, 0x103a] {
        let mut theirs = original.run(text, selected, World::new());
        tidy(&mut theirs);
        is_good = !theirs.commands.is_empty();
        let ours = run(text, selected);
        assert_eq!(ours, theirs, "selected {selected:x}: {text:?}");
    }
    is_good
}

/// Commands that are not compared: the game has no files here, and the other one reads a message as if it were a text.
fn is_left_out(command: &Command) -> bool {
    matches!(&*command.name, "RunConsoleBatch" | "EssentialDeathReload")
}

/// Whether the original reads or writes behind the end of something, so that its result means nothing.
fn is_dangerous(text: &str) -> bool {
    /// It has room for messages with this many letters, of which most are not the word itself.
    const MOST_IN_WORD: usize = 100;

    let lower = text.to_ascii_lowercase();
    text.split([' ', '\n']).any(|word| word.len() > MOST_IN_WORD)
        // One message forgets to take away the signs that are places for numbers.
        || text.contains('%') && lower.contains("furniture")
        // `Show` has no value, and gives an expression whatever that was working on.
        || lower.lines().any(|line| {
            let before = line.find("show").map(|place| &line[..place]);
            before.is_some_and(|before| before.contains("set") || before.contains("if"))
        })
        // A letter right behind a quote ends up between the bytes that stand for names.
        || text.lines().any(|line| {
            line.split('"').skip(2).step_by(2).any(|part| part.starts_with(|next: char| next.is_ascii_alphanumeric()))
        })
}

fn compare(seeds: std::ops::Range<u64>) {
    let original = original();
    let (mut good, mut count) = (0, 0);
    for seed in seeds {
        let text = Lines::new(&COMMANDS, seed).text();
        if !is_dangerous(&text) {
            good += usize::from(check(&original, &text));
            count += 1;
        }
    }
    println!("{count} texts, of which {good} do something");
    assert!(good * 4 > count, "{good} of {count}");
}

#[test]
#[ignore = "needs the game's executable"]
fn lines_become_the_same() {
    // For many more, such as `F4_CONSOLE_TEXTS=20000-500000`.
    let more = std::env::var("F4_CONSOLE_TEXTS").ok();
    let more = more.as_ref().and_then(|range| range.split_once('-'));
    let range = more.map(|(first, last)| first.parse().unwrap()..last.parse().unwrap());
    compare(range.unwrap_or(0..20_000));
}

#[test]
#[ignore = "needs the game's executable"]
fn every_command_takes_what_fits() {
    let original = original();
    let mut carried_out = 0;
    for (index, command) in COMMANDS.iter().enumerate().filter(|(_, command)| !is_left_out(command)) {
        for seed in 0..4 {
            let text = Lines::new(&COMMANDS, index as u64 * 4 + seed).fitting(command);
            carried_out += usize::from(check(&original, &text));
        }
    }
    println!("{carried_out} lines did something");
    assert!(carried_out > 3000, "{carried_out}");
}

#[test]
#[ignore = "needs the game's executable"]
fn every_kind_of_parameter_takes_the_same_forms() {
    let original = original();
    let mut kinds = Vec::new();
    for command in COMMANDS.iter().filter(|command| !matches!(command.group, Group::Silent | Group::Gone)) {
        for (place, parameter) in command.parameters.iter().enumerate() {
            if !matches!(parameter.kind, Kind::Form(_)) || kinds.contains(&parameter.kind) {
                continue;
            }
            kinds.push(parameter.kind);
            for form in world::FORMS.iter() {
                let word = format!("{:x}", form.id);
                check(&original, &Lines::new(&COMMANDS, 1).with_argument(command, place, &word));
            }
        }
    }
    println!("{} kinds", kinds.len());
    assert!(kinds.len() > 40, "{}", kinds.len());
}

/// Commands that ask something else than the condition with their name.
const OTHER_QUESTIONS: [&str; 5] =
    ["SameFactionAsPC", "SameRaceAsPC", "SameSexAsPC", "IsActorRefOwner", "HasActorRefOwner"];

/// Commands that lose what one types behind them. Two cut the place of a form in half, three ask about nothing, and one
/// leaves out what is behind the point of a distance.
const LOSING: [&str; 6] = [
    "IsWeaponSkillType",
    "IsWarningAbout",
    "IsCurrentSpell",
    "GetWithinDistance",
    "HasValidRumorTopic",
    "IsSeatOccupied",
];

/// Commands that hand over the side of furniture as conditions have it, 16 bits higher.
const SHIFTING: [&str; 2] = ["IsFurnitureEntryType", "IsFurnitureExitType"];

/// Commands that always fail, before they ask anything.
const FAILING: [&str; 8] = [
    "GetStolenItemValueNoCrime",
    "GetStolenItemValue",
    "GetConcussed",
    "IsCloserToAThanB",
    "IsInScene",
    "GetPathingTargetSpeed",
    "GetMovementSpeed",
    "GetPathingCurrentSpeed",
];

#[test]
#[ignore = "needs the game's executable"]
fn questions_reach_the_function_for_conditions() {
    let mut original = original();
    let mut asked = 0;
    let (mut losing, mut shifting, mut failing) = (Vec::new(), Vec::new(), Vec::new());
    let questions = COMMANDS.iter().filter(|command| command.group == Group::Answers);
    for command in questions.filter(|command| !OTHER_QUESTIONS.contains(&&*command.name)) {
        // Some words that fit in general are still wrong, so there are several tries.
        let tries = (0..40).map(|seed| format!("set TestGLOB to {}", Lines::new(&COMMANDS, seed).fitting(command)));
        let good =
            tries.map(|text| (run(&text, 0), text)).find_map(|(mut log, text)| Some((log.commands.pop()?, text)));
        // Nobody can type an alias.
        let Some(((_, about, Some(arguments)), text)) = good else { continue };
        let Some((question, log)) = original.question(command.id.0, &text) else { continue };
        let name = &*command.name;
        let Some(question) = question else {
            failing.push(name);
            continue;
        };
        assert!(question.about == about || question.about == 0 && !command.needs_reference, "{text}");
        assert_eq!(log.globals[&world::TEST_GLOBAL], original::ANSWER, "{text}");
        // The game passes whatever it has for parameters that there are not.
        if arguments.iter().zip(question.parameters).all(|(ours, theirs)| same(ours, theirs)) {
            asked += 1;
            println!("same: {} {:#x}", name, command.id.0);
        } else if matches!(arguments[..], [Argument::Whole(number)] if question.parameters[0] == (number as usize) << 16)
        {
            shifting.push(name);
        } else {
            losing.push(name);
        }
    }
    println!("{asked} commands ask what conditions ask");
    assert_eq!(losing, LOSING);
    assert_eq!(shifting, SHIFTING);
    assert_eq!(failing, FAILING);
}

/// Types lines into the port's console.
fn enter(lines: &[String], mut world: World) -> Log {
    let mut console = Console::new(COMMANDS.clone());
    for line in lines {
        console.enter(line, &mut Ours(&mut world));
    }
    world.log.lines.retain(|line| !line.contains(" >> "));
    world.log
}

/// Whether this is what was typed to change a macro, and not the answer to that.
fn starts_with_macro(line: &str) -> bool {
    line.get(..5).is_some_and(|start| start.eq_ignore_ascii_case("macro")) && !line.starts_with("Macro '")
}

#[test]
#[ignore = "needs the game's executable"]
fn batch_files_do_the_same() {
    let original = original();
    for seed in 0..2_000 {
        let file = Lines::new(&COMMANDS, seed).batch();
        if is_dangerous(&file) || file.contains('%') {
            continue;
        }
        let mut ours = enter(&["bat x".to_owned()], World { batch: Some(file.clone()), ..World::new() });
        ours.lines.remove(0);
        // The original writes longer messages behind the end of its memory for them.
        if ours.lines.iter().any(|line| line.len() > 200 && !line.starts_with("> ")) {
            continue;
        }
        let mut theirs = original.batch(&file);
        tidy(&mut theirs);
        assert_eq!(ours, theirs, "{file:?}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn macros_and_loops_do_the_same() {
    const AROUND: [u32; 3] = [0x103a, 0x103b, 0x807];
    let original = original();
    for seed in 0..4_000 {
        let lines = Lines::new(&COMMANDS, seed).with_macros();
        let mut ours = enter(&lines, World { around: AROUND.to_vec(), ..World::new() });
        // Macros that have each other in their texts grow, and the original ends with an error if there is no more room.
        if ours.lines.iter().any(|line| line.len() > 200) {
            continue;
        }
        let mut theirs = original.enter(&lines, &AROUND);
        tidy(&mut theirs);
        // What was typed is a format for the original. It prints something else where `%1` was.
        for log in [&mut ours, &mut theirs] {
            log.lines.retain(|line| !starts_with_macro(line));
        }
        assert_eq!(ours, theirs, "{lines:#?}");
    }
}

#[test]
#[ignore = "needs the game's files"]
fn no_plugin_has_scripts_of_the_old_kind() {
    /// The code of a script, its text, and what is at its start.
    const FIELDS: [&[u8; 4]; 3] = [b"SCDA", b"SCTX", b"SCHR"];

    fn check(items: Items<'_>) -> Result<(), String> {
        for item in items {
            match item.map_err(|error| error.to_string())? {
                Item::Group(group) => check(group.items)?,
                Item::Record(record) => {
                    let data = record.data().map_err(|error| error.to_string())?;
                    let is_old = Fields::new(&data).flatten().any(|field| FIELDS.contains(&&field.tag.0));
                    if is_old || record.tag == Tag(*b"SCPT") {
                        return Err(format!("{} {:08X}", record.tag, record.id));
                    }
                }
            }
        }
        Ok(())
    }

    data::each(&data::files("esm"), |path| {
        let data = fs::read(path).map_err(|error| error.to_string())?;
        check(plugin::read(&data).map_err(|error| error.to_string())?.1)
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn limits_are_the_same() {
    let original = original();
    let check = |text: String| check(&original, &text);
    // The longest line has 511 letters, without the space before it but with that behind it.
    for length in 509..514 {
        check(format!("show 1{}", " ".repeat(length - 6)));
        check(format!("  show{}1", " ".repeat(length - 5)));
    }
    // Ten nested conditions are too many, and 64 operators can wait.
    for depth in 8..13 {
        check(format!("{}show 1\n{}", "if 1\n".repeat(depth), "endif\n".repeat(depth)));
    }
    for depth in 61..66 {
        check(format!("set TestGLOB to {}1{}", "(".repeat(depth), ")".repeat(depth)));
    }
    // A message can ask for nine numbers.
    for count in 8..12 {
        check(format!("showwarning \"{}\"{}", "%d".repeat(count), " TestGLOB".repeat(count)));
        check(format!("showwarning \"{}\"{}", "%d".repeat(count), " TestGLOB".repeat(count - 1)));
    }
    // A script can have nearly 16,384 bytes. Each of these lines has 11.
    for lines in 1486..1492 {
        check("show 1\n".repeat(lines));
    }
    for number in ["2147483647", "2147483648", "-2147483648", "-2147483649", "2147483520", "0", "-1"] {
        check(format!("set TestGLOB to {number}\nhelp word TestGLOB\nhelp word {number}"));
        check(format!("set TestGLOB to {number} + 1\nset My_Global-1 to {number} * 3 - 1.0"));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn lines_are_about_the_same() {
    let original = original();
    let texts = [
        // Something that is no reference ends the script, also behind one that is.
        "testrefr.getlocked\ntestmisc.show 1\nshow 2",
        "getlocked\ntestmisc.show 1\nshow 2",
        // A variable that holds nothing leaves the line to the reference before.
        "ref r\ntestrefr.getlocked\nr.getlocked\nshow 1",
        "ref r\nshow 1\nr.getlocked\nshow 2",
        // One that held something goes on with that.
        "ref r\nset r to testrefr\nr.getlocked\nset r to 0\nr.getlocked\nshow 1",
        "ref r\nset r to testrefr\nr.getlocked\nset r to testachr\nr.getlocked\nset r to testmisc\nr.show 1\nshow 2",
        // In expressions too.
        "ref r\nset r to testrefr\nif r.getlocked || testachr.getlocked || getlocked\nshow 1\nendif",
        "ref r\nif r.getlocked\nshow 1\nelse\nshow 2\nendif",
        // What does nothing does not mind a location where a keyword should be.
        "sto testbnds 1 testaact\nshow 1",
        // The last line uses the name for something unknown, which the first one finds.
        "testachr.settalkingactivatoractor r\nr.getlocked",
        "help word\naddtofaction r 1\nr.getlocked",
        "ref r\nset r to testachr\nadditem r\nr.additem testmisc 2\nr.getdistance r",
    ];
    for text in texts {
        check(&original, text);
    }
}
