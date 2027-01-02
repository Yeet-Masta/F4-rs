//! The console, without its window: takes lines apart, finds the commands in them, and carries them out.
//!
//! What one types is a small program in the language of the scripts that older games had: `player.additem f 10`, but also
//! `if`, variables and arithmetic. [`compile`] turns it into the [`Script`] that those games stored, and [`run`] runs that.
//!
//! - **[Commands]** are in a table of the owner's `Fallout4.exe`: 818 that scripts can have too, and 521 that are only
//!   for the console.
//! - **[Forms]** and **[World]** are what the running game has to answer and to do. Commands come in a few
//!   [groups](Group), and the world has a method for each.
//! - **[Console]** is what somebody types into. It knows [macros](Macros), batch files, and `ForEachRef[...]`.
//!
//! The lines that were typed before, and the way through them with the arrow keys, are in the movie that draws the console.

mod arguments;
mod compile;
mod expression;
mod forms;
mod group;
mod kind;
mod macros;
mod number;
mod own;
mod program;
mod run;
mod script;
mod table;
mod word;
mod world;

pub use self::{
    compile::{Compiled, Origin, compile},
    expression::ExpressionError,
    forms::{Forms, Found},
    group::Group,
    kind::{FormKind, Kind, Words},
    macros::Macros,
    own::Session,
    run::{Memory, run},
    script::{Reference, Script, Variable},
    table::{Command, CommandId, Commands, Parameter},
    world::{Argument, Call, World},
};

/// What the console wants from whoever has files and the movie, after a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    /// Read the files with macros again: first the one of the game, `Fallout4ConsoleDefault.ini`, then the player's.
    ReadMacros,
    /// Write the [macros](Macros::write) into `Fallout4Console.ini`, as they have changed.
    WriteMacros,
    /// Take away everything that the console shows.
    Clear,
}

/// What somebody types into.
#[derive(Clone, Debug)]
pub struct Console {
    /// All commands.
    pub commands: Commands,
    /// The player's own words.
    pub macros: Macros,
    /// What is selected.
    pub session: Session,
}

/// What happens for each reference around the player.
struct ForEach<'a> {
    condition: &'a str,
    command: &'a str,
}

impl Console {
    /// A console with these commands, no macros, and nothing selected.
    pub fn new(commands: Commands) -> Self {
        Self { commands, macros: Macros::default(), session: Session::default() }
    }

    /// Does what somebody has typed, and prints that and what comes of it.
    ///
    /// `;` ends a command and `#` is a space. The original does all this when the next frame begins.
    pub fn enter(&mut self, line: &str, world: &mut (impl World + ?Sized)) -> Option<Wish> {
        /// How lines begin in which nothing is a macro.
        const AS_TYPED: [&str; 3] = [" ", "help ", "find "];

        if line.is_empty() {
            return None;
        }
        world.print(line);
        let is_as_typed = AS_TYPED.iter().any(|start| macros::starts_with(line, start));
        if !is_as_typed && macros::starts_with(line, "reload console") {
            return Some(Wish::ReadMacros);
        }
        if !is_as_typed && macros::starts_with(line, "macro") {
            let before = self.macros.clone();
            self.macros.change(&line["macro".len()..]).iter().for_each(|line| world.print(line));
            return (self.macros != before).then_some(Wish::WriteMacros);
        }
        let expanded = if is_as_typed { line.to_owned() } else { self.macros.expand(line) };
        if self.macros.has_any(line) && !is_as_typed {
            world.print(&format!("Command: {expanded}"));
        }
        let text = expanded.replace(';', "\n").replace('#', " ");
        let starts_with_loop = macros::starts_with(&text, macros::FOR_EACH);
        for (index, part) in macros::split_loops(&text).into_iter().enumerate() {
            match part.split_once(']') {
                Some((condition, command)) if index > 0 || starts_with_loop => {
                    self.for_each(&ForEach { condition, command }, world);
                }
                _ => self.run(part, world),
            }
        }
        self.run_batches(world);
        std::mem::take(&mut self.session.is_cleared).then_some(Wish::Clear)
    }

    /// Compiles and runs some lines, and prints what is wrong with them.
    fn run(&mut self, lines: &str, world: &mut (impl World + ?Sized)) {
        let compiled = compile(&self.commands, world, lines, Origin::Console);
        compiled.messages.iter().for_each(|message| world.print(message));
        if let Some(script) = compiled.script {
            let mut memory = Memory::new(&script);
            run(&self.commands, &script, &mut memory, Origin::Console, &mut self.session, world);
        }
    }

    /// Runs a command for each reference for which a condition is more than zero.
    fn for_each(&mut self, what: &ForEach<'_>, world: &mut (impl World + ?Sized)) {
        // The reference has a name for the condition.
        let lines = format!("float fresult\nref refr\nset refr to GetSelectedRef\nset fresult to {}", what.condition);
        let condition = if what.condition.is_empty() {
            None
        } else {
            let Some(script) = compile(&self.commands, world, &lines, Origin::Script).script else {
                world.print("Invalid ForEach command");
                return;
            };
            Some((Memory::new(&script), script))
        };
        let mut condition = condition;
        let shown = what.command.replace('\n', ";");
        let selected = self.session.selected;
        for reference in world.references_around() {
            self.session.selected = Some(reference);
            if let Some((memory, script)) = &mut condition {
                run(&self.commands, script, memory, Origin::Script, &mut self.session, world);
                if memory.variables.first().is_none_or(|result| *result <= 0.0) {
                    continue;
                }
            }
            let name = world.name_of(reference);
            world.print(&format!("{name} ({reference}): {shown}"));
            self.run(what.command, world);
        }
        self.session.selected = selected;
    }

    /// Runs the lines of batch files, each for itself. So an `if` has no end there.
    fn run_batches(&mut self, world: &mut (impl World + ?Sized)) {
        /// What is longer goes on in another line.
        const MOST_BYTES: usize = 259;
        /// Batch files that run each other. The original never ends.
        const MOST_FILES: usize = 1000;

        for _ in 0..MOST_FILES {
            if self.session.batches.is_empty() {
                return;
            }
            let file = self.session.batches.remove(0).replace('\r', "");
            for mut line in file.split('\n') {
                while !line.is_empty() {
                    let (part, rest) = line.split_at(line.floor_char_boundary(MOST_BYTES));
                    line = rest;
                    if part.len() > 1 {
                        world.print(&format!("> {part}"));
                        self.run(part, world);
                    }
                }
            }
        }
        self.session.batches.clear();
    }
}
