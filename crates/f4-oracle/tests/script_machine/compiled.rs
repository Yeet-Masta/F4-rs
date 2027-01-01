//! Makes compiled scripts out of a short description, so that both machines read the same bytes.
//!
//! Each instruction is a line of text: the name of its [`Operation`] and its arguments, such as
//! `AddInts ::temp0 count 5`. Text is in quotes, and `None`, `true` and `1.5` mean what they do in scripts.

use f4_formats::script::{Operation, Value};

/// The line of the first instruction of each function.
const FIRST_LINE: usize = 10;

/// A class.
#[derive(Clone, Default)]
pub struct Class {
    pub name: &'static str,
    pub parent: &'static str,
    pub is_const: bool,
    pub start_state: &'static str,
    /// Names, types and first values. Those of variables that never change begin with `const `.
    pub variables: Vec<(&'static str, &'static str, &'static str)>,
    /// Names and members, which are like [`variables`](Self::variables).
    pub structs: Vec<(&'static str, Vec<(&'static str, &'static str, &'static str)>)>,
    pub properties: Vec<Property>,
    /// Names and functions. The empty state is added if it is missing.
    pub states: Vec<(&'static str, Vec<Function>)>,
}

/// A property.
#[derive(Clone)]
pub struct Property {
    pub name: &'static str,
    pub kind: &'static str,
    pub access: Access,
}

/// Where the value of a property is.
#[derive(Clone)]
pub enum Access {
    /// In this variable. The flags say whether others can read and change it.
    Variable(&'static str, bool, bool),
    /// Two functions deal with it.
    Functions(Option<Function>, Option<Function>),
}

/// A function.
#[derive(Clone, Default)]
pub struct Function {
    pub name: String,
    pub returns: String,
    pub is_global: bool,
    pub is_native: bool,
    /// Names and types.
    pub parameters: Vec<(String, String)>,
    /// Names and types.
    pub locals: Vec<(String, String)>,
    /// One instruction in each line.
    pub code: String,
}

impl Function {
    /// A function with a signature such as `int Add(int a, int b)` and variables such as `int c, float[] d`.
    pub fn new(signature: &str, locals: &str, code: &str) -> Self {
        let (head, parameters) = signature.trim_end_matches(')').split_once('(').unwrap();
        let (returns, name) = head.rsplit_once(' ').unwrap_or(("None", head));
        Self {
            name: name.into(),
            returns: returns.into(),
            parameters: declarations(parameters),
            locals: declarations(locals),
            code: code.into(),
            ..Self::default()
        }
    }

    /// A function that belongs to the class.
    pub fn global(signature: &str, locals: &str, code: &str) -> Self {
        Self { is_global: true, ..Self::new(signature, locals, code) }
    }
}

fn declarations(text: &str) -> Vec<(String, String)> {
    let declarations = text.split(',').map(str::trim).filter(|text| !text.is_empty());
    declarations.map(|text| text.split_once(' ').unwrap()).map(|(kind, name)| (name.into(), kind.into())).collect()
}

impl Class {
    /// The bytes of a file with this class.
    pub fn file(&self) -> Vec<u8> {
        let mut writer = Writer::default();
        self.write(&mut writer);
        let object = std::mem::take(&mut writer.data);
        self.write_debug(&mut writer);
        let debug = std::mem::take(&mut writer.data);

        let mut file = vec![0xde, 0xc0, 0x57, 0xfa, 3, 9, 2, 0];
        // When, from what, by whom and where it was compiled.
        file.extend([0; 8 + 3 * 2]);
        file.extend((writer.names.len() as u16).to_le_bytes());
        for name in &writer.names {
            file.extend((name.len() as u16).to_le_bytes());
            file.extend(name.as_bytes());
        }
        file.extend(debug);
        // No flags, and one class, whose name is the first one.
        file.extend([0, 0, 1, 0, 0, 0]);
        file.extend((object.len() as u32 + 4).to_le_bytes());
        file.extend(object);
        file
    }

    /// Writes the lines of functions, which begin at [`FIRST_LINE`], and the order of the members of structs.
    fn write_debug(&self, writer: &mut Writer) {
        // It is there, and when the source was changed.
        writer.data.extend([1, 0, 0, 0, 0, 0, 0, 0, 0]);
        let states = self.states.iter().flat_map(|(state, functions)| functions.iter().map(move |one| (*state, one)));
        writer.list(&states.collect::<Vec<_>>(), |writer, (state, function)| {
            writer.name(self.name);
            writer.name(state);
            writer.name(&function.name);
            writer.data.push(0);
            let count = function.code.lines().filter(|line| !line.trim().is_empty()).count();
            writer.short(count);
            (0..count).for_each(|index| writer.short(FIRST_LINE + index));
        });
        writer.short(0);
        writer.list(&self.structs, |writer, (name, members)| {
            writer.name(self.name);
            writer.name(name);
            writer.list(members, |writer, (name, ..)| writer.name(name.trim_start_matches("const ")));
        });
    }

    fn write(&self, writer: &mut Writer) {
        writer.names.push(self.name.into());
        writer.name(self.parent);
        writer.name("");
        writer.data.push(self.is_const.into());
        writer.data.extend([0; 4]);
        writer.name(self.start_state);
        writer.list(&self.structs, |writer, (name, members)| {
            writer.name(name);
            writer.list(members, |writer, member| {
                writer.variable(member);
                writer.name("");
            });
        });
        writer.list(&self.variables, Writer::variable);
        writer.list(&self.properties, Writer::property);
        let mut states = self.states.clone();
        if states.iter().all(|(name, _)| !name.is_empty()) {
            states.insert(0, ("", Vec::new()));
        }
        writer.list(&states, |writer, (name, functions)| {
            writer.name(name);
            writer.list(functions, |writer, function| {
                writer.name(&function.name);
                writer.function(function);
            });
        });
    }
}

#[derive(Default)]
struct Writer {
    names: Vec<String>,
    data: Vec<u8>,
}

impl Writer {
    fn short(&mut self, number: usize) {
        self.data.extend(u16::try_from(number).unwrap().to_le_bytes());
    }

    fn name(&mut self, name: &str) {
        let index = self.names.iter().position(|old| old == name).unwrap_or_else(|| {
            self.names.push(name.into());
            self.names.len() - 1
        });
        self.short(index);
    }

    fn list<T>(&mut self, items: &[T], mut write: impl FnMut(&mut Self, &T)) {
        self.short(items.len());
        items.iter().for_each(|item| write(self, item));
    }

    fn variable(&mut self, (name, kind, value): &(&'static str, &'static str, &'static str)) {
        let bare = name.strip_prefix("const ");
        self.name(bare.unwrap_or(name));
        self.name(kind);
        self.data.extend([0; 4]);
        self.value(value);
        self.data.push(bare.is_some().into());
    }

    fn property(&mut self, property: &Property) {
        self.name(property.name);
        self.name(property.kind);
        self.name("");
        self.data.extend([0; 4]);
        match &property.access {
            Access::Variable(variable, read, write) => {
                self.data.push(4 | u8::from(*read) | u8::from(*write) << 1);
                self.name(variable);
            }
            Access::Functions(get, set) => {
                self.data.push(u8::from(get.is_some()) | u8::from(set.is_some()) << 1);
                get.iter().chain(set).for_each(|function| self.function(function));
            }
        }
    }

    fn function(&mut self, function: &Function) {
        self.name(&function.returns);
        self.name("");
        self.data.extend([0; 4]);
        self.data.push(u8::from(function.is_global) | u8::from(function.is_native) << 1);
        for declarations in [&function.parameters, &function.locals] {
            self.list(declarations, |writer, (name, kind)| {
                writer.name(name);
                writer.name(kind);
            });
        }
        let code: Vec<_> = function.code.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
        self.list(&code, |writer, line| writer.instruction(line));
    }

    fn instruction(&mut self, line: &str) {
        let words = words(line);
        let named = |operation: &Operation| format!("{operation:?}") == words[0];
        let number = Operation::ALL.iter().position(named).unwrap_or_else(|| panic!("no operation in {line}"));
        self.data.push(number as u8);
        let fixed = Operation::ALL[number].arguments().trim_end_matches('*').len();
        for (index, word) in words[1..].iter().enumerate() {
            if index == fixed {
                self.count(words.len() - 1 - fixed);
            }
            self.value(word);
        }
        if fixed < Operation::ALL[number].arguments().len() && words.len() - 1 == fixed {
            self.count(0);
        }
    }

    fn count(&mut self, count: usize) {
        self.data.push(3);
        self.data.extend((count as i32).to_le_bytes());
    }

    fn value(&mut self, text: &str) {
        match value(text) {
            Value::None => self.data.push(0),
            Value::Variable(name) => {
                self.data.push(1);
                self.name(&name);
            }
            Value::Text(text) => {
                self.data.push(2);
                self.name(&text);
            }
            Value::Int(number) => {
                self.data.push(3);
                self.data.extend(number.to_le_bytes());
            }
            Value::Float(number) => {
                self.data.push(4);
                self.data.extend(number.to_le_bytes());
            }
            Value::Bool(yes) => self.data.extend([5, yes.into()]),
            Value::Type(name) => panic!("{name} can only be written as a variable"),
        }
    }
}

/// Whether the readers of files take this code: some operations want certain kinds of values, or a variable with one.
pub fn is_valid(code: &str) -> bool {
    code.lines().map(str::trim).filter(|line| !line.is_empty()).all(|line| {
        let words = words(line);
        let operation = Operation::ALL.iter().find(|operation| format!("{operation:?}") == words[0]).unwrap();
        words[1..].iter().zip(operation.arguments().chars()).all(|(word, kind)| match (kind, value(word)) {
            ('A' | '*', _) | (_, Value::Variable(_)) => true,
            ('I' | 'L', Value::Int(_)) | ('F', Value::Float(_)) | ('Q' | 'N', Value::Text(_)) => true,
            ('u', Value::Int(number)) => number >= 0,
            _ => false,
        })
    })
}

/// Splits at spaces that are not in quotes.
fn words(line: &str) -> Vec<&str> {
    let mut in_quotes = false;
    let split = line.split(|letter| {
        in_quotes ^= letter == '"';
        letter == ' ' && !in_quotes
    });
    split.filter(|word| !word.is_empty()).collect()
}

fn value(text: &str) -> Value {
    use f4_core::name::Name;
    match text {
        "None" | "" => Value::None,
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        _ => {
            if let Some(text) = text.strip_prefix('"') {
                Value::Text(Name::new(text.trim_end_matches('"')))
            } else if let Ok(number) = text.parse() {
                Value::Int(number)
            } else if text.starts_with(|first: char| first == '-' || first.is_ascii_digit()) {
                Value::Float(text.parse().unwrap())
            } else {
                Value::Variable(Name::new(text))
            }
        }
    }
}
