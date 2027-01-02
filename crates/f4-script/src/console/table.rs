//! The table of all commands, which the original has inside of its program.

use std::{collections::HashMap, ops::RangeInclusive};

use f4_formats::{Error, Result};

use super::{group::Group, kind::Kind, program::Program};

/// A word that a line can begin with: what it is called, what it takes, and what it is for.
#[derive(Clone, Debug)]
pub struct Command {
    /// Its number, as conditions and compiled scripts have it.
    pub id: CommandId,
    /// Its name.
    pub name: String,
    /// Another name that is faster to type. Most have none.
    pub short_name: String,
    /// What the console says about it. Most say nothing.
    pub help: String,
    /// Whether it can only be about something in the world.
    pub needs_reference: bool,
    /// What one types behind it.
    pub parameters: Vec<Parameter>,
    /// What it is about.
    pub group: Group,
    /// How the words behind it are compiled.
    pub(super) grammar: Grammar,
}

/// The number of a [`Command`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CommandId(pub u16);

impl CommandId {
    /// Whether scripts cannot use it, only the console.
    pub fn is_for_console(self) -> bool {
        CONSOLE.contains(&self)
    }
}

/// Something that one types behind a command.
#[derive(Clone, Debug)]
pub struct Parameter {
    /// What it is called in messages.
    pub name: String,
    /// What it is.
    pub kind: Kind,
    /// Whether one can leave it out.
    pub is_optional: bool,
}

/// How the words behind a command are read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Grammar {
    /// They are not read at all.
    Nothing,
    /// One for each parameter.
    Parameters,
    /// A message, what its text asks for, and for how long it is shown.
    Message,
    /// The same with buttons.
    Question,
    /// A text, and what it asks for.
    Warning,
}

const SCRIPT: RangeInclusive<CommandId> = CommandId(0x1000)..=CommandId(0x1331);
const CONSOLE: RangeInclusive<CommandId> = CommandId(0x100)..=CommandId(0x308);

/// Whether a command can have this number.
pub(super) fn is_command(id: u16) -> bool {
    SCRIPT.contains(&CommandId(id)) || CONSOLE.contains(&CommandId(id))
}

/// All commands.
#[derive(Clone, Debug)]
pub struct Commands {
    script: Vec<Command>,
    console: Vec<Command>,
    /// Each by its names in lower case. Where several have one name, the first has it.
    by_name: HashMap<String, CommandId>,
    /// Blocks that a script can have, by their number.
    pub(super) blocks: Vec<Command>,
}

/// The distances of what an entry of the table has.
mod entry {
    pub const SIZE: u64 = 0x50;
    pub const SHORT_NAME: u64 = 0x08;
    pub const ID: u64 = 0x10;
    pub const HELP: u64 = 0x18;
    pub const NEEDS_REFERENCE: u64 = 0x20;
    pub const PARAMETER_COUNT: u64 = 0x22;
    pub const PARAMETERS: u64 = 0x28;
    pub const CODE: u64 = 0x30;
    pub const CONDITION: u64 = 0x40;

    pub mod parameter {
        pub const SIZE: u64 = 0x10;
        pub const KIND: u64 = 0x08;
        pub const IS_OPTIONAL: u64 = 0x0c;
    }
}

impl Commands {
    /// Finds them in the bytes of the owner's `Fallout4.exe`.
    ///
    /// # Errors
    ///
    /// If it is another program, or another version that has them elsewhere.
    pub fn find(program: &[u8]) -> Result<Self> {
        const BLOCKS: RangeInclusive<CommandId> = CommandId(0)..=CommandId(35);

        let program = Program::new(program)?;
        let table = |first_name: &str, range: RangeInclusive<CommandId>| {
            let (first, last) = (range.start().0, range.end().0);
            let mut places = program.pointers_to(first_name);
            let start = places.find(|place| has_id(&program, *place, first));
            let read = |id: u16| command(&program, start? + u64::from(id - first) * entry::SIZE, id);
            let commands: Option<Vec<_>> = (first..=last).map(read).collect();
            let problem = || format!("the program has no table of commands that begins with {first_name}");
            commands.ok_or_else(|| Error::Invalid { position: 0, problem: problem() })
        };
        Ok(Self::new(table("GetWantBlocking", SCRIPT)?, table("Show", CONSOLE)?, table("GameMode", BLOCKS)?))
    }

    pub(super) fn new(script: Vec<Command>, console: Vec<Command>, blocks: Vec<Command>) -> Self {
        let mut by_name = HashMap::new();
        for command in script.iter().chain(&console) {
            for name in [&command.name, &command.short_name] {
                by_name.entry(name.to_ascii_lowercase()).or_insert(command.id);
            }
        }
        Self { script, console, by_name, blocks }
    }

    /// The command with this number.
    pub fn get(&self, id: CommandId) -> Option<&Command> {
        let (list, range) = if id >= *SCRIPT.start() { (&self.script, SCRIPT) } else { (&self.console, CONSOLE) };
        list.get(usize::from(id.0.checked_sub(range.start().0)?))
    }

    /// The command with this name or short name, in any case.
    pub fn named(&self, name: &str) -> Option<&Command> {
        self.get(*self.by_name.get(&name.to_ascii_lowercase())?)
    }

    /// All of them: first those that scripts can use too, then those of the console.
    pub fn iter(&self) -> impl Iterator<Item = &Command> {
        self.script.iter().chain(&self.console)
    }
}

/// Whether an entry of a table has this number.
fn has_id(program: &Program<'_>, place: u64, id: u16) -> bool {
    program.bytes(place + entry::ID) == Some(u32::from(id).to_le_bytes())
}

/// Reads an entry of a table, which has to have this number.
fn command(program: &Program<'_>, place: u64, id: u16) -> Option<Command> {
    /// What the code of a command begins with that only says that it is done.
    const DOES_NOTHING: [u8; 3] = [0xb0, 0x01, 0xc3];
    /// And of one that only says that it failed.
    const FAILS: [u8; 3] = [0x32, 0xc0, 0xc3];

    let pointer = |at| program.bytes(place + at).map(u64::from_le_bytes);
    let text = |at| program.text(pointer(at)?);
    if !has_id(program, place, id) {
        return None;
    }
    let name = text(0)?;
    let parameters = pointer(entry::PARAMETERS)?;
    let count = if parameters == 0 { 0 } else { u16::from_le_bytes(program.bytes(place + entry::PARAMETER_COUNT)?) };
    let code = pointer(entry::CODE)?;
    let group = if code == 0 || program.bytes(code) == Some(FAILS) {
        Group::Gone
    } else if program.bytes(code) == Some(DOES_NOTHING) {
        Group::Silent
    } else if pointer(entry::CONDITION)? != 0 {
        Group::Answers
    } else {
        Group::of(&name)
    };
    Some(Command {
        id: CommandId(id),
        short_name: text(entry::SHORT_NAME)?,
        help: text(entry::HELP)?,
        needs_reference: program.bytes(place + entry::NEEDS_REFERENCE)? != [0],
        parameters: (0..u64::from(count))
            .map(|index| parameter(program, parameters + index * entry::parameter::SIZE))
            .collect::<Option<_>>()?,
        group,
        grammar: if parameters == 0 { Grammar::Nothing } else { Grammar::of(&name) },
        name,
    })
}

fn parameter(program: &Program<'_>, place: u64) -> Option<Parameter> {
    Some(Parameter {
        name: program.text(u64::from_le_bytes(program.bytes(place)?))?,
        kind: Kind::new(u32::from_le_bytes(program.bytes(place + entry::parameter::KIND)?)),
        is_optional: program.bytes(place + entry::parameter::IS_OPTIONAL)? != [0],
    })
}

impl Grammar {
    fn of(command: &str) -> Self {
        match command {
            "ShowMessage" => Self::Message,
            "EssentialDeathReload" => Self::Question,
            "ShowWarning" => Self::Warning,
            _ => Self::Parameters,
        }
    }
}
