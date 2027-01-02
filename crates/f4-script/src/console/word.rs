//! Takes lines apart into words, and finds out what they name.

use f4_formats::plugin::Tag;

use super::{
    compile::Compiler,
    forms::{Forms, Found},
    kind::is_reference,
    macros::starts_with,
    number,
    script::{Reference, Variable, instruction},
};

/// A word of a line, and what it names.
#[derive(Clone, Debug, Default)]
pub(super) struct Word {
    /// The word, without what it is about and without quotes.
    pub text: String,
    /// The number of the reference before the point, or of the one that the word itself is. 0 for none.
    pub reference: u16,
    /// That reference.
    pub form: Option<Found>,
    /// The number of a variable. Also that of the reference, if a variable says which it is.
    pub variable: u32,
    pub meaning: Meaning,
}

/// What a word means.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Meaning {
    /// Nobody has asked, or nobody knows.
    #[default]
    Unknown,
    /// A variable, and whether it was declared as a whole number.
    Variable { is_whole: bool },
    /// A global.
    Global,
    /// A command, or an instruction such as `if`.
    Command(u16),
}

/// Where a word stands, and so what it can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    /// It is only a word.
    Plain,
    /// It is a value: a variable, a global or a command, perhaps of a reference that exists.
    Value,
    /// It begins a line, or is in an expression. Then it can be about a reference that a later line declares.
    Statement,
}

impl Word {
    /// The word as messages show it. The original has to hide the signs that it would take for places for numbers.
    pub fn shown(&self) -> String {
        self.text.replace('%', "0")
    }
}

/// Whether a letter can be in a word without quotes.
fn is_in_word(letter: u8) -> bool {
    letter.is_ascii_alphanumeric() || matches!(letter, b'-' | b'.' | b'_')
}

impl<F: Forms + ?Sized> Compiler<'_, F> {
    /// The word of `line` at `position`, which moves behind it. Nothing means that the line has ended, or that the word
    /// is wrong. Then there is a message about it.
    pub(super) fn word(&mut self, line: &str, position: &mut usize, place: Place) -> Option<Word> {
        let mut word = Word::default();
        self.read_word(line, position, place, &mut word).then_some(word)
    }

    /// Reads a word, or what comes behind the point if `word` is about a reference already. What was read of a wrong word
    /// stays in it.
    pub(super) fn read_word(&mut self, line: &str, position: &mut usize, place: Place, word: &mut Word) -> bool {
        let bytes = line.as_bytes();
        while matches!(bytes.get(*position), Some(b' ' | b'\t' | b',')) {
            *position += 1;
        }
        let mut is_empty = true;
        if bytes.get(*position) == Some(&b'"') {
            let rest = &line[*position..];
            if !rest.matches('"').count().is_multiple_of(2) {
                self.complain("Syntax Error.  Mismatched quotes.");
                return false;
            }
            word.text = rest.split('"').nth(1).unwrap_or_default().to_owned();
            *position += word.text.len() + 2;
            is_empty = word.text.is_empty();
            if bytes.get(*position) == Some(&b'.') {
                *position += 1;
                return self.behind_point(line, position, place, word);
            }
        }
        if is_empty {
            let start = *position;
            while bytes.get(*position).copied().is_some_and(is_in_word) {
                *position += 1;
                if bytes[*position - 1] != b'.' {
                    continue;
                }
                let before = &line[start..*position - 1];
                if before.starts_with(|letter: char| letter.is_ascii_alphabetic()) {
                    word.text = before.to_owned();
                    return self.behind_point(line, position, place, word);
                }
                // `14.kill` is about a form, but `1.5` is a number.
                let is_number = bytes.get(*position).is_some_and(u8::is_ascii_digit);
                let can_be_form = before.starts_with(|letter: char| letter.is_ascii_digit());
                if can_be_form && !is_number && place != Place::Plain && word.reference == 0 {
                    word.text = before.to_owned();
                    if self.refer(word, place == Place::Statement) {
                        return self.read_word(line, position, place, word);
                    }
                }
            }
            is_empty = start == *position;
            // Otherwise it is still what stood before the point.
            if !is_empty {
                word.text = line[start..*position].to_owned();
            }
        }
        if place != Place::Plain {
            return self.find_meaning(word, place) && !is_empty;
        }
        !is_empty
    }

    /// Goes on with a word once its first part is known to be a reference.
    fn behind_point(&mut self, line: &str, position: &mut usize, place: Place, word: &mut Word) -> bool {
        if place == Place::Plain {
            self.complain("Syntax Error.  Reference not allowed in this context.");
        } else if word.reference > 0 {
            self.complain("Syntax Error.  Invalid reference syntax.");
        } else if !self.refer(word, place == Place::Statement) {
            self.complain(format!("Unknown object '{}'.", word.shown()));
        } else {
            return self.read_word(line, position, place, word);
        }
        false
    }

    /// Finds the variable, global or command that a word is. If nothing is right, there is a message.
    fn find_meaning(&mut self, word: &mut Word, place: Place) -> bool {
        if word.reference == 0 {
            if !self.find_value(word) {
                word.meaning = self.named_command(&word.text).unwrap_or_default();
            }
            return true;
        }
        // Scripts cannot reach the variables of others any more, so this has to be a command.
        word.variable = 0;
        let Some(command) = self.named_command(&word.text) else {
            self.complain(format!("Unknown variable or function '{}'.", word.shown()));
            return false;
        };
        word.meaning = command;
        let form = self.reference(word.reference).and_then(|reference| reference.form);
        match form {
            Some(form) if is_reference(form.kind) => return true,
            Some(form) if form.kind == Tag(*b"QUST") => {
                self.complain("Syntax error.  Functions may not be called on quests.");
            }
            // A statement finds out later whether its command needs a reference.
            _ if place == Place::Statement => return true,
            Some(form) => {
                let name = self.forms.name_of(form.id);
                self.complain(format!(
                    "Syntax error.  Invalid reference '{name}' (only quests and object references are allowed in this \
                     context)."
                ));
            }
            None => {}
        }
        false
    }

    /// Whether a word is a variable or a global. Variables come first.
    fn find_value(&mut self, word: &mut Word) -> bool {
        // With quotes, the name of a variable can have more than one word. Then its first word is enough.
        let wanted = &word.text;
        let is_it = |variable: &Variable| {
            let rest = variable.name.as_bytes().get(wanted.len()..).unwrap_or_default();
            let goes_on = rest.first().is_some_and(|next| next.is_ascii_alphanumeric() || matches!(next, b'-' | b'_'));
            starts_with(&variable.name, wanted) && !goes_on
        };
        if let Some(index) = self.script.variables.iter().position(is_it) {
            word.variable = index as u32 + 1;
            word.meaning = Meaning::Variable { is_whole: self.script.variables[index].is_whole };
            return true;
        }
        let is_global = self.forms.named(&word.text).is_some_and(|form| form.kind == Tag(*b"GLOB"));
        if is_global && self.refer(word, false) {
            word.meaning = Meaning::Global;
            word.variable = 0;
            return true;
        }
        false
    }

    /// The command or instruction that is called so.
    fn named_command(&self, name: &str) -> Option<Meaning> {
        let is_it =
            |(long, short, _): &&(&str, &str, u16)| long.eq_ignore_ascii_case(name) || short.eq_ignore_ascii_case(name);
        let instruction = instruction::WORDS.iter().find(is_it).map(|(_, _, number)| *number);
        let command = || self.commands.named(name).map(|command| command.id.0);
        instruction.or_else(command).map(Meaning::Command)
    }

    /// Whether a command or an instruction is called so.
    pub(super) fn is_command(&self, name: &str) -> bool {
        self.named_command(name).is_some()
    }

    /// Gives a word the number of the form that it names. The script then refers to that form. If `may_be_unknown`, it
    /// also refers to what is no form, as a later line can declare a variable with that name.
    pub(super) fn refer(&mut self, word: &mut Word, may_be_unknown: bool) -> bool {
        let is_it = |reference: &Reference| reference.name.eq_ignore_ascii_case(&word.text);
        if let Some(index) = self.script.references.iter().position(is_it) {
            let reference = &self.script.references[index];
            word.reference = index as u16 + 1;
            word.form = reference.form;
            word.variable = reference.variable;
            return true;
        }
        let form = if word.text.eq_ignore_ascii_case("player") {
            self.forms.player().map(|id| Found { id, kind: Tag(*b"ACHR") })
        } else {
            let form = self.find_form(&word.text);
            if form.is_none() && !may_be_unknown {
                return false;
            }
            form
        };
        self.script.references.push(Reference { name: word.text.clone(), form, variable: 0 });
        word.form = form;
        word.reference = self.script.references.len() as u16;
        true
    }

    /// Lets a name stand for the reference that a variable holds.
    pub(super) fn refer_to_variable(&mut self, name: &str, variable: u32) {
        let is_it = |reference: &&mut Reference| reference.name.eq_ignore_ascii_case(name);
        if let Some(reference) = self.script.references.iter_mut().find(is_it) {
            reference.variable = variable;
        } else {
            self.script.references.push(Reference { name: name.to_owned(), form: None, variable });
        }
    }

    /// The form with this name or number. Settings have names too, but are only found if nothing has the number.
    fn find_form(&self, text: &str) -> Option<Found> {
        let by_name = self.forms.named(text);
        by_name
            .filter(|form| form.kind != Tag(*b"GMST"))
            .or_else(|| self.forms.numbered(number::form(text)?))
            .or(by_name)
    }

    /// The reference with this number.
    pub(super) fn reference(&self, number: u16) -> Option<&Reference> {
        self.script.references.get(usize::from(number).checked_sub(1)?)
    }
}
