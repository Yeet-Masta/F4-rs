//! Runs what was compiled.

use f4_forms::FormId;

use super::{
    compile::Origin,
    expression::evaluate,
    forms::Found,
    group::Group,
    kind::{Kind, is_reference},
    own::Session,
    script::{Script, instruction, letter},
    table::{Command, CommandId, Commands, Grammar, Parameter},
    world::{Argument, Call, World, carry_out},
};

/// The same for each use of a script: its variables last until it ends.
#[derive(Clone, Debug)]
pub struct Memory {
    /// The value of each variable. Those for references hold the bits of a form's number.
    pub(super) variables: Vec<f32>,
    /// Whether an expression had no value, or a reference was none. The script then never runs again.
    is_broken: bool,
}

impl Memory {
    /// Nothing but zeros.
    pub fn new(script: &Script) -> Self {
        Self { variables: vec![0.0; script.variables.len()], is_broken: false }
    }

    fn get(&self, number: u16) -> Option<&f32> {
        self.variables.get(usize::from(number).checked_sub(1)?)
    }
}

/// A part of a script's code from some point on. Nothing comes out behind its end.
#[derive(Clone, Copy, Debug)]
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let (bytes, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(bytes)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.bytes(N)?.try_into().ok()
    }

    fn short(&mut self) -> Option<u16> {
        self.array().map(u16::from_le_bytes)
    }
}

/// Runs a script to its end, or to the first command that fails. What is selected in the `session` is what commands
/// are about if they do not say so. Answers are only printed for the console.
pub fn run(
    commands: &Commands,
    script: &Script,
    memory: &mut Memory,
    origin: Origin,
    session: &mut Session,
    world: &mut (impl World + ?Sized),
) {
    if memory.is_broken {
        return;
    }
    let references = script.references.iter().map(|reference| reference.form).collect();
    Runner { commands, script, memory, origin, session, world, references, conditions: Vec::new() }.run();
}

struct Runner<'a, W: ?Sized> {
    commands: &'a Commands,
    script: &'a Script,
    memory: &'a mut Memory,
    origin: Origin,
    session: &'a mut Session,
    world: &'a mut W,
    /// What each reference was last. One whose variable goes back to nothing stays what it was.
    references: Vec<Option<Found>>,
    /// For each `if` that is open, whether one of its parts has run.
    conditions: Vec<bool>,
}

/// What comes after an instruction.
enum Next {
    /// The line behind it.
    Line,
    /// The same, after leaving out some.
    Skip(u16),
    /// The code behind it, after leaving out some bytes.
    Jump(u32),
}

impl<W: World + ?Sized> Runner<'_, W> {
    fn run(&mut self) -> Option<()> {
        let mut code = Reader(&self.script.code);
        let mut skipped = 0;
        let mut about = None;
        while !code.0.is_empty() {
            let mut instruction = code.short()?;
            if instruction == instruction::ABOUT {
                let reference = code.short()?;
                instruction = code.short()?;
                if skipped == 0 {
                    let (form, is_variable) = self.reference(reference).unwrap_or_default();
                    // If a variable holds nothing, the line is about the same as the one before.
                    if let Some(form) = form {
                        about = is_reference(form.kind).then_some(form.id);
                    }
                    if about.is_none() && !is_variable {
                        self.memory.is_broken = true;
                        return None;
                    }
                }
            } else {
                about = None;
            }
            let size = code.short()?;
            if skipped > 0 {
                skipped -= 1;
                code.bytes(size.into())?;
                continue;
            }
            if instruction == instruction::RETURN {
                break;
            }
            about = about.or(self.session.selected);
            let arguments = code;
            code.bytes(size.into())?;
            match self.line(instruction, about, arguments)? {
                Next::Line => {}
                Next::Skip(count) => skipped = count,
                Next::Jump(size) => {
                    code.bytes(size as usize)?;
                }
            }
        }
        Some(())
    }

    /// The form of a reference, and whether a variable says which it is.
    fn reference(&mut self, number: u16) -> Option<(Option<Found>, bool)> {
        let index = usize::from(number).checked_sub(1)?;
        let variable = self.script.references.get(index)?.variable;
        if let Some(value) = self.memory.get(variable as u16).filter(|value| value.to_bits() != 0) {
            self.references[index] = self.world.numbered(FormId(value.to_bits()));
        }
        Some((self.references[index], variable > 0))
    }

    fn line(&mut self, instruction: u16, about: Option<FormId>, mut code: Reader<'_>) -> Option<Next> {
        match instruction {
            instruction::BEGIN => {
                let commands = self.commands;
                let block = commands.blocks.get(usize::from(code.short()?))?;
                let size = code.array().map(u32::from_le_bytes)?;
                let arguments = self.arguments(block, about, &mut code)?;
                let is_time = self.world.is_time_for(&Call { command: block, about, arguments: &arguments });
                return Some(if is_time { Next::Line } else { Next::Jump(size) });
            }
            instruction::SET => self.set(about, &mut code)?,
            instruction::IF | instruction::ELSE_IF => {
                if instruction == instruction::IF {
                    self.conditions.push(false);
                }
                let count = code.short()?;
                let size = code.short()?;
                let condition = code.bytes(size.into())?;
                let has_run = self.conditions.last().copied().unwrap_or_default();
                if has_run || self.evaluate(condition, about)? == 0.0 {
                    return Some(Next::Skip(count));
                }
                self.mark_condition();
            }
            instruction::ELSE => {
                let count = code.short()?;
                if self.conditions.last() == Some(&true) {
                    return Some(Next::Skip(count));
                }
                self.mark_condition();
            }
            instruction::END_IF => {
                self.conditions.pop();
            }
            instruction::END | instruction::SCRIPT_NAME => {}
            _ => {
                let commands = self.commands;
                self.call(commands.get(CommandId(instruction))?, about, &mut code)?;
            }
        }
        Some(Next::Line)
    }

    /// Notes that a part of the innermost `if` runs.
    fn mark_condition(&mut self) {
        match self.conditions.last_mut() {
            Some(has_run) => *has_run = true,
            None => self.conditions.push(true),
        }
    }

    fn set(&mut self, about: Option<FormId>, code: &mut Reader<'_>) -> Option<()> {
        let [letter] = code.array()?;
        let number = code.short()?;
        let size = code.short()?;
        let result = self.evaluate(code.bytes(size.into())?, about)?;
        if letter == letter::GLOBAL {
            let (global, _) = self.reference(number)?;
            self.world.set_global(global?.id, result);
        } else if let Some(index) = usize::from(number).checked_sub(1)
            && let Some(variable) = self.memory.variables.get_mut(index)
        {
            *variable = result;
        }
        Some(())
    }

    fn evaluate(&mut self, postfix: &[u8], about: Option<FormId>) -> Option<f32> {
        let result = evaluate(postfix, |bytes| self.value(&mut Reader(bytes), about));
        self.memory.is_broken |= result.is_err();
        result.ok()
    }

    /// Reads a value: a number, a variable, a global, or what a command answers.
    fn value(&mut self, code: &mut Reader<'_>, mut about: Option<FormId>) -> Option<f32> {
        let [mut kind] = code.array()?;
        if matches!(kind, letter::GLOBAL | letter::FORM | letter::REFERENCE) {
            let number = code.short()?;
            let (form, is_variable) = self.reference(number)?;
            let Some(form) = form else { return is_variable.then_some(0.0) };
            match kind {
                letter::GLOBAL => return Some(self.world.global(form.id)),
                letter::FORM => return Some(f32::from_bits(form.id.0)),
                _ => [kind] = code.array()?,
            }
            about = is_reference(form.kind).then_some(form.id);
        }
        match kind {
            letter::WHOLE => Some(i32::from_le_bytes(code.array()?) as f32),
            letter::NUMBER => Some(f32::from_le_bytes(code.array()?)),
            letter::VARIABLE | letter::WHOLE_VARIABLE | letter::LONG_VARIABLE => {
                let number = code.short()?;
                Some(self.memory.get(number).copied().unwrap_or_default())
            }
            letter::COMMAND => {
                let id = code.short()?;
                let _size = code.short()?;
                let commands = self.commands;
                self.call(commands.get(CommandId(id))?, about, code)
            }
            _ => None,
        }
    }

    /// Hands a command to the world, and gives back its answer. Nothing means that it failed.
    fn call(&mut self, command: &Command, about: Option<FormId>, code: &mut Reader<'_>) -> Option<f32> {
        let arguments = self.arguments(command, about, code)?;
        let call = Call { command, about, arguments: &arguments };
        carry_out(self.world, self.session, &call, self.origin)
    }

    /// Reads what stands behind a command.
    fn arguments(&mut self, command: &Command, about: Option<FormId>, code: &mut Reader<'_>) -> Option<Vec<Argument>> {
        if command.needs_reference && about.is_none() {
            return None;
        }
        if command.grammar == Grammar::Nothing {
            return Some(Vec::new());
        }
        if command.group == Group::Silent {
            return Some(self.right_arguments(command, about, code));
        }
        let count = code.short()?;
        let first = match command.parameters.first() {
            // The table says that this is a text, but one types a message.
            Some(_) if command.grammar == Grammar::Question => vec![self.form(code, |_| true)?],
            _ => {
                let parameters = command.parameters.iter().take(count.into());
                parameters.map(|parameter| self.argument(parameter, about, code)).collect::<Option<Vec<_>>>()?
            }
        };
        if command.grammar == Grammar::Parameters {
            return Some(first);
        }
        self.rest_of_message(command.grammar, first, about, code)
    }

    /// Reads what stands behind a command that is empty in the original, up to the first argument that is wrong. The
    /// original does not mind those.
    fn right_arguments(&mut self, command: &Command, about: Option<FormId>, code: &mut Reader<'_>) -> Vec<Argument> {
        let count = code.short().unwrap_or_default();
        let parameters = command.parameters.iter().take(count.into());
        let first: Vec<_> = parameters.map_while(|parameter| self.argument(parameter, about, code)).collect();
        if command.grammar == Grammar::Parameters || first.is_empty() {
            return first;
        }
        self.rest_of_message(command.grammar, first.clone(), about, code).unwrap_or(first)
    }

    /// The numbers in the text of a message, and then its buttons or for how long it is shown.
    fn rest_of_message(
        &mut self,
        grammar: Grammar,
        mut arguments: Vec<Argument>,
        about: Option<FormId>,
        code: &mut Reader<'_>,
    ) -> Option<Vec<Argument>> {
        for _ in 0..code.short()? {
            arguments.push(Argument::Number(self.value(code, about)?));
        }
        match grammar {
            Grammar::Message => arguments.push(Argument::Whole(code.array().map(i32::from_le_bytes)?)),
            Grammar::Question => {
                for _ in 0..code.short()? {
                    // Each has a number before it that is always 1.
                    code.short()?;
                    arguments.push(text(code)?);
                }
            }
            _ => {}
        }
        Some(arguments)
    }

    fn argument(&mut self, parameter: &Parameter, about: Option<FormId>, code: &mut Reader<'_>) -> Option<Argument> {
        Some(match parameter.kind {
            Kind::Text => text(code)?,
            Kind::Whole => Argument::Whole(whole(self.value(code, about)?)),
            Kind::Number => Argument::Number(self.value(code, about)?),
            Kind::Form(kind) => {
                let form = self.form(code, |form| kind.is_readable.takes(form.kind))?;
                if form == Argument::Nothing && !parameter.is_optional {
                    return None;
                }
                form
            }
            Kind::Word(_) | Kind::Crime | Kind::ObjectType => Argument::Whole(code.short()?.into()),
            Kind::Statistic => Argument::Whole(code.array().map(i32::from_le_bytes)?),
            Kind::Axis => {
                let [letter] = code.array()?;
                Argument::Axis(letter.into())
            }
            Kind::MovementBefore | Kind::MovementAfter => {
                Argument::Movement([code.array().map(u32::from_le_bytes)?, code.array().map(u32::from_le_bytes)?])
            }
            Kind::Alias | Kind::Unreadable | Kind::Unknown(_) => return None,
        })
    }

    /// A form that is an argument. It has to be there and right, unless the script says that there is none.
    fn form(&mut self, code: &mut Reader<'_>, is_right: impl FnOnce(Found) -> bool) -> Option<Argument> {
        if code.array()? != [letter::REFERENCE] {
            return None;
        }
        let number = code.short()?;
        let Some((form, _)) = self.reference(number) else { return Some(Argument::Nothing) };
        form.filter(|form| is_right(*form)).map(Argument::Form)
    }
}

fn text(code: &mut Reader<'_>) -> Option<Argument> {
    let size = code.short()?;
    Some(Argument::Text(String::from_utf8_lossy(code.bytes(size.into())?).into_owned()))
}

/// Cuts off what is behind the point. What is too large becomes the lowest number, as on the processors of the original.
fn whole(number: f32) -> i32 {
    const LIMIT: f32 = -(i32::MIN as f32);
    if number.abs() < LIMIT { number as i32 } else { i32::MIN }
}
