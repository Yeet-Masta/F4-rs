//! Compiles what stands behind a command.

use f4_core::crc::crc32;

use super::{
    compile::{Compiler, Refused, Result, value},
    forms::Forms,
    kind::{Complaint, Fits, FormKind, Kind, Words, is_reference, movement},
    number,
    script::letter,
    table::{Command, Grammar, Parameter},
    word::{Meaning, Place, Word},
};

impl<F: Forms + ?Sized> Compiler<'_, F> {
    /// Says that a word does not fit a parameter.
    fn refuse(&mut self, problem: impl AsRef<str>, parameter: &Parameter) -> Refused {
        let (problem, name) = (problem.as_ref(), &parameter.name);
        self.complain(format!("{problem} for parameter {name}.\r\nCompiled script not saved!"))
    }

    /// Reads a word for each parameter, and writes what it means behind the number of them. Also says whether there is
    /// something for the last one.
    pub(super) fn parameters(
        &mut self,
        parameters: &[Parameter],
        line: &str,
        position: &mut usize,
    ) -> Result<(Vec<u8>, bool)> {
        let mut bytes = vec![0; 2];
        for (index, parameter) in parameters.iter().enumerate() {
            let is_value = matches!(parameter.kind, Kind::Whole | Kind::Number | Kind::Unreadable);
            let place = if is_value { Place::Value } else { Place::Plain };
            let Some(word) = self.word(line, position, place) else {
                if !parameter.is_optional {
                    let message = format!("Missing parameter {}.\r\nCompiled script not saved!", parameter.name);
                    return Err(self.complain(message));
                }
                bytes[..2].copy_from_slice(&(index as u16).to_le_bytes());
                return Ok((bytes, false));
            };
            self.argument(parameter, word, &mut bytes)?;
        }
        bytes[..2].copy_from_slice(&(parameters.len() as u16).to_le_bytes());
        Ok((bytes, true))
    }

    /// Writes what a word means for a parameter.
    fn argument(&mut self, parameter: &Parameter, word: Word, bytes: &mut Vec<u8>) -> Result {
        let shown = word.shown();
        match parameter.kind {
            Kind::Text => write_text(&word.text, bytes),
            Kind::Whole | Kind::Number | Kind::Unreadable => {
                value(&word, bytes);
                if matches!(word.meaning, Meaning::Variable { .. } | Meaning::Global) {
                    return Ok(());
                }
                let number = if parameter.kind == Kind::Number {
                    number::number(&word.text).map(|number| (letter::NUMBER, number.to_le_bytes()))
                } else {
                    number::whole(&word.text).map(|number| (letter::WHOLE, number.to_le_bytes()))
                };
                let (letter, number) =
                    number.ok_or_else(|| self.refuse(format!("Unknown variable '{shown}'"), parameter))?;
                bytes.push(letter);
                bytes.extend(number);
            }
            Kind::Form(kind) => {
                let reference = self.form_argument(kind, parameter, word)?;
                bytes.push(letter::REFERENCE);
                bytes.extend(reference.to_le_bytes());
            }
            Kind::Word(words) => {
                let number = words.number(&word.text);
                let number = number.ok_or_else(|| self.refuse(complaint(words, &shown), parameter))?;
                bytes.extend(number.to_le_bytes());
            }
            Kind::Axis => {
                let axis = word.text.bytes().next().map(|letter| letter.to_ascii_uppercase());
                let axis = axis.filter(|letter| matches!(letter, b'X'..=b'Z'));
                bytes.push(axis.ok_or_else(|| self.refuse("Axis (X,Y,Z) required", parameter))?);
            }
            Kind::Crime => {
                const LAST: i32 = 6;
                let crime = number::whole(&word.text).filter(|crime| (0..=LAST).contains(crime));
                let Some(crime) = crime else {
                    let name = &parameter.name;
                    return Err(self.complain(format!(
                        "Invalid crime type '{shown}' for parameter {name}.  Crime type must be a numeric value from \
                         0-{LAST}.\r\nCompiled script not saved!"
                    )));
                };
                bytes.extend((crime as u16).to_le_bytes());
            }
            Kind::ObjectType => {
                let kind = self.forms.object_type(&word.text);
                let kind = kind.ok_or_else(|| self.refuse(format!("Form Type \"{shown}\" not found"), parameter))?;
                bytes.extend(u16::from(kind).to_le_bytes());
            }
            Kind::Statistic => {
                let statistic = self.forms.statistic(&word.text);
                let name = statistic.ok_or_else(|| self.refuse(format!("Invalid misc stat '{shown}'"), parameter))?;
                bytes.extend(crc32(0, name.bytes()).to_le_bytes());
            }
            Kind::Alias => return Err(self.refuse("No owner quest on script", parameter)),
            Kind::MovementBefore | Kind::MovementAfter => {
                let is_after = parameter.kind == Kind::MovementAfter;
                let which = if is_after { "To" } else { "From" };
                let problem = format!("Movement Select Idle {which} State \"{shown}\" not found");
                let found = movement(&word.text, is_after).ok_or_else(|| self.refuse(problem, parameter))?;
                bytes.extend(found.into_iter().flat_map(u32::to_le_bytes));
            }
            Kind::Unknown(number) => {
                let message = format!("Param type '{number}' unimplemented in ScriptCompiler::StandardCompile.");
                return Err(self.complain(message));
            }
        }
        Ok(())
    }

    /// The number of the reference for a parameter that is a form, or 0 if somebody typed that there is none.
    fn form_argument(&mut self, kind: &FormKind, parameter: &Parameter, mut word: Word) -> Result<u16> {
        let shown = word.shown();
        if !self.refer(&mut word, false) {
            let is_nothing = word.text == "0" || word.text.eq_ignore_ascii_case("nullptr");
            if parameter.is_optional && is_nothing {
                return Ok(0);
            }
            return Err(self.refuse(format!("Item '{shown}' not found"), parameter));
        }
        // What a variable will be is not known yet.
        if word.variable > 0 {
            return Ok(word.reference);
        }
        let forms = self.forms;
        let invalid = |complaint: &str| format!("Invalid {complaint}'{shown}'");
        let Some(form) = word.form else { return Err(self.refuse(invalid(kind.complaint), parameter)) };
        if !kind.takes(form.kind) {
            let problem = match kind.fits {
                Fits::NoReference => {
                    let name = &parameter.name;
                    return Err(self.complain(format!(
                        "Form '{shown}' for parameter {name} is a reference, which is not allowed\r\nCompiled script \
                         not saved!"
                    )));
                }
                Fits::Actor | Fits::Container | Fits::MapMarker if !is_reference(form.kind) => {
                    invalid("object reference ")
                }
                _ => invalid(kind.complaint),
            };
            return Err(self.refuse(problem, parameter));
        }
        let is_right = match kind.fits {
            Fits::Container => forms.has_container(form.id),
            Fits::MapMarker => forms.is_map_marker(form.id),
            Fits::Interior => forms.is_interior(form.id),
            _ => true,
        };
        if is_right { Ok(word.reference) } else { Err(self.refuse(invalid(kind.complaint), parameter)) }
    }

    /// The form of a message and what its text asks for, or only a text with that.
    pub(super) fn message(&mut self, command: &Command, line: &str, position: &mut usize) -> Result<Vec<u8>> {
        /// How many numbers and how many buttons a message can have.
        const MOST: usize = 10;

        let mut bytes = 1_u16.to_le_bytes().to_vec();
        let is_warning = command.grammar == Grammar::Warning;
        let text = if is_warning {
            let Some(word) = self.word(line, position, Place::Plain) else {
                return Err(self.complain("No message text."));
            };
            write_text(&word.text, &mut bytes);
            word.text
        } else {
            let first = command.parameters.first().ok_or(Refused)?;
            let Some(mut word) = self.word(line, position, Place::Plain) else {
                let message = format!("Missing parameter {}.\r\nCompiled script not saved!", first.name);
                return Err(self.complain(message));
            };
            let shown = word.shown();
            if !self.refer(&mut word, false) {
                return Err(self.refuse(format!("Item '{shown}' not found"), first));
            }
            let form = word.form.filter(|form| form.kind.0 == *b"MESG");
            if form.is_none() && word.variable == 0 {
                return Err(self.refuse(format!("Invalid message '{shown}'"), first));
            }
            bytes.push(letter::REFERENCE);
            bytes.extend(word.reference.to_le_bytes());
            form.map_or_else(String::new, |form| self.forms.message(form.id))
        };
        let count = numbers_in(&text);
        if count >= MOST {
            return Err(self.complain(format!("Max variables of {MOST} exceeded.")));
        }
        bytes.extend((count as u16).to_le_bytes());
        for index in 0..count {
            let Some(word) = self.word(line, position, Place::Value) else {
                let message = format!("Too few variables in MessageBox parameters; expected {count}, found {index}.");
                return Err(self.complain(message));
            };
            value(&word, &mut bytes);
            let message = match word.meaning {
                Meaning::Variable { .. } | Meaning::Global => continue,
                Meaning::Unknown => format!("Unknown variable '{}' in MessageBox parameters.", word.shown()),
                Meaning::Command(_) => format!(
                    "Unknown compiler error in MessageBoxCompile.  Failed to parse variable '{}'.",
                    word.shown()
                ),
            };
            return Err(self.complain(message));
        }
        match command.grammar {
            Grammar::Question => {
                let buttons: Vec<_> = (0..MOST).map_while(|_| self.word(line, position, Place::Plain)).collect();
                bytes.extend((buttons.len() as u16).to_le_bytes());
                for button in buttons {
                    bytes.extend(1_u16.to_le_bytes());
                    write_text(&button.text, &mut bytes);
                }
            }
            Grammar::Message => {
                let time = self.word(line, position, Place::Plain).map(|word| number::whole(&word.text));
                let Some(time) = time.unwrap_or(Some(0)) else {
                    let message = "Message time must be an integer.\r\nCompiled script not saved!";
                    return Err(self.complain(message));
                };
                bytes.extend(time.to_le_bytes());
            }
            _ => {}
        }
        Ok(bytes)
    }
}

/// Writes a text behind its length.
fn write_text(text: &str, bytes: &mut Vec<u8>) {
    bytes.extend((text.len() as u16).to_le_bytes());
    bytes.extend(text.bytes());
}

/// How many numbers a text has a place for. `%%` is only a sign.
fn numbers_in(text: &str) -> usize {
    text.replace("%%", "").matches('%').count()
}

/// What to say about a word that is none of these.
fn complaint(words: &Words, shown: &str) -> String {
    match words.complaint {
        Complaint::Invalid(what) => format!("Invalid {what} '{shown}'"),
        Complaint::Required(what) => format!("{what} required"),
        Complaint::NoGroup => format!("Animation group \"{shown}\" not found"),
    }
}
