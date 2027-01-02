//! Compiles lines, as one types them or as scripts of older games have them.

use super::{
    expression,
    forms::Forms,
    kind::is_reference,
    script::{Script, Variable, instruction, letter},
    table::{Command, CommandId, Commands, Grammar},
    word::{Meaning, Place, Word},
};

/// Where lines come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Somebody typed them, or they are in a batch file. Then the commands of the console work too.
    Console,
    /// A script, or what the game itself compiles.
    Script,
}

/// What became of some lines.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Compiled {
    /// What can run, or nothing if there is an error, or if the lines do nothing.
    pub script: Option<Script>,
    /// What is wrong. There can be messages also if the lines can run.
    pub messages: Vec<String>,
}

/// Something is wrong, and there is a message that says what.
#[derive(Debug)]
pub(super) struct Refused;

pub(super) type Result<T = (), E = Refused> = std::result::Result<T, E>;

/// A script while it is made.
pub(super) struct Compiler<'a, F: ?Sized> {
    pub(super) commands: &'a Commands,
    pub(super) forms: &'a F,
    pub(super) script: Script,
    messages: Vec<String>,
    /// Where the block that is still open has its size.
    open_block: Option<usize>,
}

/// A line that begins with a command or an instruction.
#[derive(Debug)]
struct Line {
    number: u32,
    instruction: u16,
    /// The number of the reference that it is about, or 0.
    reference: u16,
    /// What comes behind the command.
    rest: String,
}

/// The longest line, and the most bytes that it can become.
const MOST_IN_LINE: usize = 512;

/// Compiles lines.
pub fn compile(commands: &Commands, forms: &(impl Forms + ?Sized), lines: &str, origin: Origin) -> Compiled {
    let mut compiler = Compiler { commands, forms, script: Script::default(), messages: Vec::new(), open_block: None };
    let is_good = compiler.compile(lines, origin).is_ok() && !compiler.script.code.is_empty();
    Compiled { script: is_good.then_some(compiler.script), messages: compiler.messages }
}

impl<F: Forms + ?Sized> Compiler<'_, F> {
    pub(super) fn complain(&mut self, message: impl Into<String>) -> Refused {
        self.messages.push(message.into());
        Refused
    }

    fn compile(&mut self, text: &str, origin: Origin) -> Result {
        let lines = self.read_lines(text, origin)?;
        for (index, line) in lines.iter().enumerate() {
            self.line(line, &lines[index + 1..])?;
        }
        let is_unknown = |reference: &&super::script::Reference| reference.form.is_none() && reference.variable == 0;
        if let Some(unknown) = self.script.references.iter().find(is_unknown) {
            let message = format!("Unknown referenced object '{}'.", unknown.name);
            return Err(self.complain(message));
        }
        Ok(())
    }

    /// Finds what each line begins with. Some errors only end the script there, and what stands before still runs.
    fn read_lines(&mut self, text: &str, origin: Origin) -> Result<Vec<Line>> {
        let mut lines = Vec::new();
        let mut position = 0;
        let mut number = 0;
        while let Some(line) = self.next_line(text, &mut position, &mut number)? {
            let mut offset = 0;
            let Some(word) = self.word(&line, &mut offset, Place::Statement) else {
                let line = line.replace('%', "0");
                self.complain(format!("Syntax Error\r\n{line}\r\nCould not parse this line."));
                break;
            };
            let Meaning::Command(instruction) = word.meaning else {
                return Err(self.complain(format!("Script command \"{}\" not found.", word.shown())));
            };
            if origin == Origin::Script && CommandId(instruction).is_for_console() {
                self.complain(format!("Script command \"{}\" is a console-only command.", word.shown()));
                break;
            }
            let rest = &line[offset..];
            if instruction == instruction::SCRIPT_NAME && self.word(rest, &mut 0, Place::Plain).is_none() {
                return Err(self.complain("Syntax Error.  Missing script name."));
            }
            if matches!(instruction, instruction::IF | instruction::ELSE_IF) && rest.is_empty() {
                return Err(self.complain("Syntax Error.  No condition specified for 'if' or 'elseif'."));
            }
            lines.push(Line { number, instruction, reference: word.reference, rest: rest.to_owned() });
        }
        Ok(lines)
    }

    /// The next line that says something, without comments and without the space around it. `number` becomes its number.
    fn next_line(&mut self, text: &str, position: &mut usize, number: &mut u32) -> Result<Option<String>> {
        *number += 1;
        loop {
            let rest = text.get(*position..).unwrap_or_default();
            let end = rest.find([';', '\r', '\n']).unwrap_or(rest.len());
            // What stands before the first letter, digit or quote does not count.
            let line = rest[..end].trim_start_matches(|letter: char| !letter.is_ascii_alphanumeric() && letter != '"');
            if line.len() >= MOST_IN_LINE {
                let message = format!("Max script line length ({MOST_IN_LINE} characters) exceeded.");
                return Err(self.complain(message));
            }
            let bytes = rest.as_bytes();
            let mut next = end + 1;
            if bytes.get(end) == Some(&b';') {
                next = rest[end..].find('\n').map_or(rest.len() + 1, |length| end + length + 1);
            }
            // Behind a comment, this takes an empty line with it.
            if next <= rest.len() && bytes[end] != b'\n' && bytes.get(next) == Some(&b'\n') {
                next += 1;
            }
            *position += next;
            if !line.is_empty() {
                return Ok(Some(line.trim_end_matches([' ', '\t']).to_owned()));
            }
            if next > rest.len() {
                return Ok(None);
            }
            *number += 1;
        }
    }

    /// Compiles a line. `next` are those behind it.
    fn line(&mut self, line: &Line, next: &[Line]) -> Result {
        /// How long a script can be.
        const MOST_BYTES: usize = 0x4000;
        /// What an instruction can have besides what its line becomes.
        const HEAD: usize = 10;

        let bytes = match line.instruction {
            instruction::BEGIN => self.begin(line, next)?,
            instruction::END => self.end()?,
            instruction::SHORT | instruction::LONG | instruction::FLOAT | instruction::REFERENCE => {
                return self.declare(line);
            }
            instruction::SET => self.set(&line.rest)?,
            instruction::IF | instruction::ELSE_IF => self.condition(line, next)?,
            instruction::ELSE => self.lines_until_next_part(line, next)?.to_le_bytes().to_vec(),
            instruction::END_IF | instruction::ABOUT | instruction::SCRIPT_NAME | instruction::RETURN => Vec::new(),
            _ => self.command(line)?,
        };
        let code = &self.script.code;
        // The original has no limit for a line, and writes behind its end.
        if bytes.len() > MOST_IN_LINE || code.len() + bytes.len() + HEAD >= MOST_BYTES {
            return Err(self.complain("MAX_SCRIPT_SIZE exceeded.\r\nCompiled script not saved!"));
        }
        let code = &mut self.script.code;
        if line.reference > 0 {
            code.extend(instruction::ABOUT.to_le_bytes());
            code.extend(line.reference.to_le_bytes());
        }
        code.extend(line.instruction.to_le_bytes());
        code.extend((bytes.len() as u16).to_le_bytes());
        code.extend(bytes);
        Ok(())
    }

    /// A command, with what it is about and its arguments.
    fn command(&mut self, line: &Line) -> Result<Vec<u8>> {
        let commands = self.commands;
        let Some(command) = commands.get(CommandId(line.instruction)) else {
            return Err(self.complain(format!("Unknown function code {}.", line.instruction)));
        };
        if command.needs_reference
            && let Some(reference) = self.reference(line.reference)
            && reference.variable == 0
            && !reference.form.is_some_and(|form| is_reference(form.kind))
        {
            let message = format!(
                "Syntax error.  Invalid reference '{}' (only object references and reference variables are allowed in \
                 this context).",
                reference.name
            );
            return Err(self.complain(message));
        }
        let mut position = 0;
        let (arguments, is_complete) = self.arguments(command, &line.rest, &mut position)?;
        if is_complete && position < line.rest.len() {
            return Err(self.complain("Expected end of line.\r\nCompiled script not saved!"));
        }
        Ok(arguments)
    }

    /// The start of a block: which it is, how long, and what it is for.
    fn begin(&mut self, line: &Line, next: &[Line]) -> Result<Vec<u8>> {
        /// Where the size stands, behind the number of the block.
        const SIZE: usize = 2;

        let mut position = 0;
        let Some(word) = self.word(&line.rest, &mut position, Place::Plain) else {
            return Err(self.complain("Syntax Error.  Missing block type in 'begin' command."));
        };
        let commands = self.commands;
        let is_it = |block: &&Command| {
            [&block.name, &block.short_name].iter().any(|name| name.eq_ignore_ascii_case(&word.text))
        };
        let Some(block) = commands.blocks.iter().find(is_it) else {
            return Err(self.complain("Syntax Error.  Invalid block type in 'begin' command."));
        };
        let problem = match next.iter().find(|line| matches!(line.instruction, instruction::BEGIN | instruction::END)) {
            Some(line) if line.instruction == instruction::END => None,
            Some(_) => Some("Nested begin/end blocks are not allowed.".to_owned()),
            None => Some(format!("Mismatched begin/end block starting on line {}.", line.number)),
        };
        if let Some(problem) = problem {
            self.complain(problem);
            return Err(self.complain("Mismatched begin/end block."));
        }
        let before = self.script.code.len();
        self.open_block = Some(before + SIZE);
        let (arguments, _) = self.arguments(block, &line.rest[position..], &mut 0)?;
        let size = SIZE + size_of::<u32>() + arguments.len();
        // Until the block ends, this is where it began.
        Ok([&block.id.0.to_le_bytes()[..], &((before + size) as u32).to_le_bytes(), &arguments].concat())
    }

    /// The end of a block, which now gets its size.
    fn end(&mut self) -> Result<Vec<u8>> {
        /// The number of the instruction and the size of its line stand before the block's.
        const HEAD: usize = 4;

        let Some(place) = self.open_block.take() else {
            return Err(self.complain("Syntax Error.  Failed to store the 'begin' 'end' jump block."));
        };
        let end = self.script.code.len() as u32;
        if let Some(size) = self.script.code.get_mut(place + HEAD..).and_then(<[u8]>::first_chunk_mut) {
            *size = end.wrapping_sub(u32::from_le_bytes(*size)).to_le_bytes();
        }
        Ok(Vec::new())
    }

    /// Declares a variable. That leaves nothing in the code.
    fn declare(&mut self, line: &Line) -> Result {
        let Some(word) = self.word(&line.rest, &mut 0, Place::Plain) else {
            return Err(self.complain("Missing variable name in variable declaration."));
        };
        if self.forms.named(&word.text).is_some() || self.is_command(&word.text) {
            let message = format!("Invalid variable name '{}'.\r\nCompiled script not saved!", word.shown());
            return Err(self.complain(message));
        }
        let is_whole = matches!(line.instruction, instruction::SHORT | instruction::LONG);
        self.script.variables.push(Variable { name: word.text.clone(), is_whole });
        if line.instruction == instruction::REFERENCE {
            let variable = self.script.variables.len() as u32;
            // A line before may already have used the name for something unknown.
            self.refer_to_variable(&word.text, variable);
        }
        Ok(())
    }

    /// `set` changes a variable or a global.
    fn set(&mut self, rest: &str) -> Result<Vec<u8>> {
        let mut position = 0;
        let Some(word) = self.word(rest, &mut position, Place::Statement) else {
            return Err(self.complain("Missing variable name in set command."));
        };
        if matches!(word.meaning, Meaning::Unknown | Meaning::Command(_)) {
            return Err(self.complain(format!("Unknown variable '{}'.", word.shown())));
        }
        // Every word with this beginning will do, even one that is wrong behind it.
        let mut to = Word::default();
        self.read_word(rest, &mut position, Place::Plain, &mut to);
        if !to.text.get(..2).is_some_and(|start| start.eq_ignore_ascii_case("to")) {
            return Err(self.complain("Syntax Error.  Missing \"to\" in set command."));
        }
        let expression = rest[position..].trim_start_matches([' ', '\t', ',']);
        if !is_balanced(expression) {
            return Err(self.complain("Syntax Error.  Mismatched parentheses in set command."));
        }
        let mut bytes = Vec::new();
        value(&word, &mut bytes);
        let infix = match self.named_values(expression) {
            Ok(infix) if !infix.is_empty() => infix,
            _ => return Err(self.complain("Syntax Error.  Missing expression in set command.")),
        };
        let Ok(postfix) = expression::to_postfix(&infix) else {
            return Err(self.complain("InfixToPostfix Error."));
        };
        bytes.extend((postfix.len() as u16).to_le_bytes());
        bytes.extend(postfix);
        Ok(bytes)
    }

    /// `if` and `elseif`: how many lines to leave out if it is not true, and what has to be.
    fn condition(&mut self, line: &Line, next: &[Line]) -> Result<Vec<u8>> {
        if !is_balanced(&line.rest) {
            return Err(self.complain("Mismatched parentheses."));
        }
        let infix = self.named_values(line.rest.trim_start_matches([' ', '\t', ',']))?;
        if infix.is_empty() {
            return Err(Refused);
        }
        let postfix = expression::to_postfix(&infix).map_err(|error| self.complain(error.to_string()))?;
        let count = self.lines_until_next_part(line, next)?;
        Ok([&count.to_le_bytes()[..], &(postfix.len() as u16).to_le_bytes(), &postfix].concat())
    }

    /// How many lines stand between this part of an `if` and the next. Like the original, this counts a declared
    /// reference, for which nothing is in the code, and so leaves out one line too many.
    fn lines_until_next_part(&mut self, line: &Line, next: &[Line]) -> Result<u16> {
        const MOST_NESTED: usize = 10;

        let mut count = 0;
        let mut depth = 0;
        let mut problem = format!("Mismatched if/else/endif block starting on line {}.", line.number);
        for line in next {
            match line.instruction {
                instruction::SHORT | instruction::LONG | instruction::FLOAT => continue,
                instruction::ELSE | instruction::ELSE_IF | instruction::END_IF if depth == 0 => return Ok(count),
                instruction::END_IF => depth -= 1,
                instruction::IF => depth += 1,
                _ => {}
            }
            if depth == MOST_NESTED {
                problem = format!("Max nesting of {MOST_NESTED} exceeded.");
                break;
            }
            count += 1;
        }
        self.complain(problem);
        Err(self.complain("Mismatched if/then/else block."))
    }

    /// Puts bytes in the place of everything in an expression that has a name.
    fn named_values(&mut self, expression: &str) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let mut position = 0;
        while let Some(&next) = expression.as_bytes().get(position) {
            if next.is_ascii_alphabetic() || next == b'"' {
                let word = self.word(expression, &mut position, Place::Statement).ok_or(Refused)?;
                self.named_value(word, expression, &mut position, &mut bytes)?;
            }
            // Whatever ends a word is not one itself.
            if let Some(&next) = expression.as_bytes().get(position) {
                bytes.push(next);
                position += 1;
            }
        }
        Ok(bytes)
    }

    fn named_value(&mut self, mut word: Word, line: &str, position: &mut usize, bytes: &mut Vec<u8>) -> Result {
        value(&word, bytes);
        match word.meaning {
            Meaning::Command(number) => {
                let commands = self.commands;
                let Some(command) = commands.get(CommandId(number)) else {
                    return Err(self.complain(format!("Syntax Error.  Undefined function '{}'.", word.shown())));
                };
                let rest = &line[*position..];
                let mut offset = 0;
                let (arguments, _) = self.arguments(command, rest, &mut offset)?;
                *position += offset;
                bytes.push(letter::COMMAND);
                bytes.extend(number.to_le_bytes());
                bytes.extend((arguments.len() as u16).to_le_bytes());
                bytes.extend(arguments);
            }
            Meaning::Unknown => {
                if word.reference > 0 || !self.refer(&mut word, false) {
                    return Err(self.complain(format!("Syntax Error.  Unknown command '{}'.", word.shown())));
                }
                bytes.push(letter::FORM);
                bytes.extend(word.reference.to_le_bytes());
            }
            Meaning::Variable { .. } | Meaning::Global => {}
        }
        Ok(())
    }

    /// What stands behind a command, and whether nothing is left out.
    fn arguments(&mut self, command: &Command, line: &str, position: &mut usize) -> Result<(Vec<u8>, bool)> {
        match command.grammar {
            // The original does not even look at what stands there.
            Grammar::Nothing => Ok((Vec::new(), false)),
            Grammar::Parameters => self.parameters(&command.parameters, line, position),
            Grammar::Message | Grammar::Question | Grammar::Warning => {
                Ok((self.message(command, line, position)?, false))
            }
        }
    }
}

/// Writes which reference, variable or global a word is.
pub(super) fn value(word: &Word, bytes: &mut Vec<u8>) {
    if word.reference > 0 {
        bytes.push(if word.meaning == Meaning::Global { letter::GLOBAL } else { letter::REFERENCE });
        bytes.extend(word.reference.to_le_bytes());
    }
    if let Meaning::Variable { is_whole } = word.meaning {
        bytes.push(if is_whole { letter::WHOLE_VARIABLE } else { letter::VARIABLE });
        bytes.extend((word.variable as u16).to_le_bytes());
    }
}

/// Whether as many parentheses open as close. In which order does not matter yet.
fn is_balanced(text: &str) -> bool {
    text.matches('(').count() == text.matches(')').count()
}
