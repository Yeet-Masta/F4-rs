//! Compiles and runs made-up and broken lines with the game's own console and with the port.

#[macro_use]
#[path = "console/original.rs"]
mod original;
#[path = "console/lines.rs"]
mod lines;
#[path = "console/world.rs"]
mod world;

use std::{fs, path::Path, sync::LazyLock};

use f4_forms::FormId;
use f4_script::console::{self, Command, Commands, Memory, Origin, Session};

use self::{
    lines::Lines,
    original::{Original, original},
    world::{Log, Ours, World},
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
        // The port does not begin with a command that cannot read its arguments, and has nothing to say about that.
        theirs.commands.retain(|(_, _, arguments)| arguments.is_some());
        theirs.lines.retain(|line| !line.ends_with("unimplemented in Script::ParseParameters."));
        is_good = !theirs.commands.is_empty();
        let ours = run(text, selected);
        assert_eq!(ours, theirs, "selected {selected:x}: {text:?}");
    }
    is_good
}

/// Commands that are not compared: without files or a menu, the game cannot do these, and the last one reads a message as
/// if it were a text.
fn is_left_out(command: &Command) -> bool {
    matches!(&*command.name, "RunConsoleBatch" | "ClearConsole" | "EssentialDeathReload")
}

/// Whether the original reads or writes behind the end of something, so that its result means nothing.
fn is_dangerous(text: &str) -> bool {
    /// It has room for messages with this many letters, of which most are not the word itself.
    const MOST_IN_WORD: usize = 100;

    text.split([' ', '\n']).any(|word| word.len() > MOST_IN_WORD)
        || text.lines().any(|line| {
            // A letter right behind a quote ends up between the bytes that stand for names.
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
