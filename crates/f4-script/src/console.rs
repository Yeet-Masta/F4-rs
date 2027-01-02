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
#[cfg(test)]
mod tests;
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

use self::macros::{FOR_EACH, split_loops, starts_with};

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
        const READ_MACROS: &str = "reload console";
        const CHANGE_MACROS: &str = "macro";

        if line.is_empty() {
            return None;
        }
        world.print(line);
        let mut text = line.to_owned();
        if !AS_TYPED.iter().any(|start| starts_with(line, start)) {
            if starts_with(line, READ_MACROS) {
                return Some(Wish::ReadMacros);
            }
            if starts_with(line, CHANGE_MACROS) {
                let before = self.macros.clone();
                self.macros.change(&line[CHANGE_MACROS.len()..]).iter().for_each(|answer| world.print(answer));
                return (self.macros != before).then_some(Wish::WriteMacros);
            }
            let (expanded, has_macros) = self.macros.expand(line);
            if has_macros {
                world.print(&format!("Command: {expanded}"));
            }
            text = expanded;
        }
        self.carry_out(&text.replace(';', "\n").replace('#', " "), world);
        std::mem::take(&mut self.session.is_cleared).then_some(Wish::Clear)
    }

    /// Runs lines and the loops in them, and then the batch files that they have asked for.
    fn carry_out(&mut self, text: &str, world: &mut (impl World + ?Sized)) {
        let is_loop = starts_with(text, FOR_EACH);
        for (index, part) in split_loops(text).into_iter().enumerate() {
            match part.split_once(']') {
                Some((condition, command)) if index > 0 || is_loop => self.for_each(condition, command, world),
                _ => self.run(part, world),
            }
        }
        self.run_batches(world);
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

    /// Runs a command for each reference for which a condition is more than zero, or for all if there is none.
    fn for_each(&mut self, condition: &str, command: &str, world: &mut (impl World + ?Sized)) {
        let mut question = None;
        if !condition.is_empty() {
            // The condition can use `refr` for the reference.
            let lines = format!("float fresult\nref refr\nset refr to GetSelectedRef\nset fresult to {condition}");
            let Some(script) = compile(&self.commands, world, &lines, Origin::Script).script else {
                world.print("Invalid ForEach command");
                return;
            };
            question = Some((Memory::new(&script), script));
        }
        let selected = self.session.selected;
        for reference in world.references_around() {
            self.session.selected = Some(reference);
            if let Some((memory, script)) = &mut question {
                run(&self.commands, script, memory, Origin::Script, &mut self.session, world);
                if memory.variables.first().is_none_or(|result| *result <= 0.0) {
                    continue;
                }
            }
            let name = world.name_of(reference);
            world.print(&format!("{name} ({reference}): {}", command.replace('\n', ";")));
            self.run(command, world);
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
            let Some(file) = self.session.batches.pop_front() else { return };
            for mut line in file.replace('\r', "").split('\n') {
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
