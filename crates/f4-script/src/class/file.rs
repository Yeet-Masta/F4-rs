//! Files that are no scripts, and where in them that shows.
//!
//! [`Script::read`] reads what the game's compiler writes, and only says at which byte something else began. The original
//! says what it was reading there, so a file that was refused is read a second time here.

use f4_core::name::Name;
use f4_formats::{
    reader::{Number, Reader, text},
    script::{Operation, Script, Value},
};

/// The newest version that the game reads, and the only one that is read here.
const VERSION: [u8; 2] = [3, 9];
/// How many values a script can give a function.
const MOST_VALUES: i32 = 0x1ff;

/// Why a file cannot be used, as the original says it.
#[derive(Debug, thiserror::Error)]
pub enum FileProblem {
    /// The file ends here.
    #[error("Error reading {0} from store.")]
    Broken(&'static str),
    /// The file is something else.
    #[error("Magic number doesn't match, file is not a compiled script.")]
    NoScript,
    /// The compiler is newer than the game.
    #[error("Version number is too new. Expected 3.9 or lower, found {0}.{1}")]
    TooNew(u8, u8),
    /// The script is of an older game.
    #[error("Version number is too old. Expected 3.0 or higher, found {0}.{1}")]
    TooOld(u8, u8),
    /// The script is for another game.
    #[error("Game ID number doesn't match. Expected 0x2h found 0x{0:X}h")]
    OtherGame(u16),
    /// The file ends in what it says about the source of another class.
    #[error("Error skipping debug information.")]
    BrokenNotes,
    /// The names in the file do not end.
    #[error("Failed to read string table")]
    Names,
    /// Nobody can read or change a property.
    #[error("Property flags are invalid - must specify readable, writable, or both.")]
    UselessProperty,
    /// There is no such operation.
    #[error("Unknown opcode: 0x{0:X}h")]
    UnknownOperation(u8),
    /// The file ends in an argument of an instruction, or has one of a kind that does not exist.
    #[error("Failed to read argument {argument} on instruction {instruction} ({})", mnemonic(*operation))]
    BrokenArgument {
        /// Which argument, from 0.
        argument: usize,
        /// Which instruction of its function, from 0.
        instruction: usize,
        /// What the instruction does.
        operation: Operation,
    },
    /// An operation cannot work with an argument.
    #[error("Argument {argument} on instruction {} must be {wanted}", mnemonic(*operation))]
    WrongArgument {
        /// Which argument, from 0. All values for a function count as one.
        argument: usize,
        /// What the instruction does.
        operation: Operation,
        /// What it works with.
        wanted: &'static str,
    },
    /// A function gets too many values.
    #[error("Function call has {0} parameters, and we only support up to {MOST_VALUES}")]
    TooManyValues(i32),
    /// The original does not mind this: a version from 3.0 to 3.8, the number of a name that is not there, a wrong size, or
    /// bytes behind the end. No compiler for the game writes any of these.
    #[error(transparent)]
    Other(#[from] f4_formats::Error),
}

/// Reads the file of a class.
///
/// # Errors
///
/// If it is no compiled script for this game.
pub fn read_script(class: Name, data: &[u8]) -> Result<Script, FileProblem> {
    Script::read(data).map_err(|error| match Inspection::new(data).run(class) {
        Err(problem) => problem,
        Ok(()) => error.into(),
    })
}

/// Goes through a file like the original, which stops at the end of the class that it looks for.
struct Inspection<'a> {
    reader: Reader<'a>,
    names: Vec<Name>,
}

impl<'a> Inspection<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { reader: Reader::new(data), names: Vec::new() }
    }

    fn run(mut self, class: Name) -> Result<(), FileProblem> {
        if self.header()? != VERSION {
            // Older files have less in them.
            return Ok(());
        }
        self.read_names()?;
        if self.flag("debugging info flag")? {
            self.debug(class)?;
        }
        for _ in 0..self.count("user flag info count")? {
            self.name("user flag name")?;
            self.number::<u8>("user flag index")?;
        }
        for _ in 0..self.count("object count")? {
            let name = self.name("object name")?;
            let size: u32 = self.number("object size")?;
            if name == class {
                return self.object();
            }
            // The size counts itself.
            let rest = usize::try_from(size).unwrap_or(usize::MAX).saturating_sub(size_of::<u32>());
            self.reader.bytes(rest)?;
        }
        Ok(())
    }

    fn number<T: Number>(&mut self, what: &'static str) -> Result<T, FileProblem> {
        self.reader.read().map_err(|_| FileProblem::Broken(what))
    }

    fn count(&mut self, what: &'static str) -> Result<u16, FileProblem> {
        self.number(what)
    }

    fn flag(&mut self, what: &'static str) -> Result<bool, FileProblem> {
        Ok(self.number::<u8>(what)? != 0)
    }

    fn name(&mut self, what: &'static str) -> Result<Name, FileProblem> {
        let number = self.count(what)?;
        // What is not there has no name.
        Ok(self.names.get(usize::from(number)).copied().unwrap_or_else(|| Name::new("")))
    }

    /// A text with its length in front.
    fn text(&mut self) -> Option<Name> {
        let length: u16 = self.reader.read().ok()?;
        Some(Name::new(&text(self.reader.bytes(length.into()).ok()?)))
    }

    /// Returns the version.
    fn header(&mut self) -> Result<[u8; 2], FileProblem> {
        const MAGIC: u32 = 0xFA57_C0DE;
        const FALLOUT_4: u16 = 2;
        const HEADER: &str = "script header";

        if self.number::<u32>(HEADER)? != MAGIC {
            return Err(FileProblem::NoScript);
        }
        let version @ [major, minor] = self.number::<[u8; 2]>(HEADER)?;
        if version > VERSION {
            return Err(FileProblem::TooNew(major, minor));
        }
        if major < VERSION[0] {
            return Err(FileProblem::TooOld(major, minor));
        }
        let game = self.number(HEADER)?;
        if game != FALLOUT_4 {
            return Err(FileProblem::OtherGame(game));
        }
        // When it was compiled, and then from what, by whom and where.
        self.number::<i64>(HEADER)?;
        for _ in 0..3 {
            self.text().ok_or(FileProblem::Broken(HEADER))?;
        }
        Ok(version)
    }

    fn read_names(&mut self) -> Result<(), FileProblem> {
        let count: u16 = self.reader.read().map_err(|_| FileProblem::Names)?;
        for _ in 0..count {
            // The original does not mind if the file ends between two names, and goes on with what comes next.
            if self.reader.left() < size_of::<u16>() {
                break;
            }
            let name = self.text().ok_or(FileProblem::Names)?;
            self.names.push(name);
        }
        Ok(())
    }

    fn debug(&mut self, class: Name) -> Result<(), FileProblem> {
        const KINDS_OF_FUNCTIONS: u8 = 3;
        // What belongs to other classes is not looked at, and the original says something else about it.
        let for_owner = |owner: Name, problem| if owner == class { problem } else { FileProblem::BrokenNotes };

        self.number::<i64>("debug source modification time")?;
        for _ in 0..self.count("debug function count")? {
            self.name("debug function object name")?;
            self.name("debug function state name")?;
            self.name("debug function name")?;
            const KIND: &str = "debug function type";
            if self.number::<u8>(KIND)? >= KINDS_OF_FUNCTIONS {
                return Err(FileProblem::Broken(KIND));
            }
            for _ in 0..self.count("debug function instruction count")? {
                self.number::<u16>("debug instruction line number")?;
            }
        }
        for _ in 0..self.count("property group count")? {
            let owner = self.name("property group object name")?;
            self.name("property group name")?;
            self.name("property group doc string")?;
            self.number::<u32>("property group user-flags")?;
            for _ in 0..self.count("property group property count")? {
                self.name("property group property name").map_err(|problem| for_owner(owner, problem))?;
            }
        }
        for _ in 0..self.count("struct order count")? {
            let owner = self.name("struct order object name")?;
            self.name("struct order struct name")?;
            for _ in 0..self.count("struct order var count")? {
                self.name("struct order var name").map_err(|problem| for_owner(owner, problem))?;
            }
        }
        Ok(())
    }

    fn object(&mut self) -> Result<(), FileProblem> {
        self.name("parent class name")?;
        self.name("object docstring")?;
        self.number::<u8>("object const flag")?;
        self.number::<u32>("object user-flags")?;
        self.name("object autostate")?;
        for _ in 0..self.count("struct count")? {
            self.name("struct name")?;
            for _ in 0..self.count("struct variable count")? {
                self.variable()?;
                self.name("variable doc string")?;
            }
        }
        for _ in 0..self.count("object variable count")? {
            self.variable()?;
        }
        for _ in 0..self.count("object property count")? {
            self.property()?;
        }
        for _ in 0..self.count("object state count")? {
            self.name("state name")?;
            for _ in 0..self.count("state function count")? {
                self.name("function name")?;
                self.function()?;
            }
        }
        Ok(())
    }

    fn variable(&mut self) -> Result<(), FileProblem> {
        self.name("variable name")?;
        self.name("variable type")?;
        self.number::<u32>("variable user-flags")?;
        self.value().ok_or(FileProblem::Broken("variable's initial value"))?;
        self.number::<u8>("variable const flag")?;
        Ok(())
    }

    fn property(&mut self) -> Result<(), FileProblem> {
        const READ: u8 = 1;
        const WRITE: u8 = 2;
        const VARIABLE: u8 = 4;

        self.name("property name")?;
        self.name("property type")?;
        self.name("property docstring")?;
        self.number::<u32>("property user-flags")?;
        let flags: u8 = self.number("property flags")?;
        let functions = (flags & (READ | WRITE)).count_ones();
        if functions == 0 {
            return Err(FileProblem::UselessProperty);
        }
        if flags & VARIABLE != 0 {
            self.name("property auto var name")?;
            return Ok(());
        }
        (0..functions).try_for_each(|_| self.function())
    }

    fn function(&mut self) -> Result<(), FileProblem> {
        self.name("function return type")?;
        self.name("function docstring")?;
        self.number::<u32>("function user-flags")?;
        self.number::<u8>("function flags")?;
        for _ in 0..self.count("function param count")? {
            self.name("function parameter name")?;
            self.name("function parameter type")?;
        }
        for _ in 0..self.count("function locals count")? {
            self.name("function local name")?;
            self.name("function type name")?;
        }
        (0..self.count("function code size")?).try_for_each(|instruction| self.instruction(instruction.into()))
    }

    fn instruction(&mut self, instruction: usize) -> Result<(), FileProblem> {
        let number: u8 = self.number("instruction opcode")?;
        let operation = *Operation::ALL.get(usize::from(number)).ok_or(FileProblem::UnknownOperation(number))?;
        for (argument, kind) in operation.arguments().chars().enumerate() {
            let broken = FileProblem::BrokenArgument { argument, instruction, operation };
            let Some(value) = self.value() else { return Err(broken) };
            if let Some(wanted) = wanted(kind).filter(|_| !fits(kind, value)) {
                return Err(FileProblem::WrongArgument { argument, operation, wanted });
            }
            // The values for a function have their number in front.
            let (true, Value::Int(count)) = (kind == '*', value) else { continue };
            if count > MOST_VALUES {
                return Err(FileProblem::TooManyValues(count));
            }
            for _ in 0..count {
                self.value().ok_or(FileProblem::BrokenArgument { argument, instruction, operation })?;
            }
        }
        Ok(())
    }

    fn value(&mut self) -> Option<Value> {
        const ANY: &str = "value";
        let value = match self.reader.read::<u8>().ok()? {
            0 => Value::None,
            1 => Value::Variable(self.name(ANY).ok()?),
            2 => Value::Text(self.name(ANY).ok()?),
            3 => Value::Int(self.reader.read().ok()?),
            4 => Value::Float(self.reader.read().ok()?),
            5 => Value::Bool(self.reader.read::<u8>().ok()? != 0),
            _ => return None,
        };
        Some(value)
    }
}

/// Whether an argument is of a [kind](Operation::arguments).
fn fits(kind: char, value: Value) -> bool {
    match kind {
        'S' => matches!(value, Value::Variable(_)),
        'I' => matches!(value, Value::Variable(_) | Value::Int(_)),
        'u' => matches!(value, Value::Variable(_) | Value::Int(0..)),
        'F' => matches!(value, Value::Variable(_) | Value::Float(_)),
        // Types are written as variables.
        'Q' | 'N' => matches!(value, Value::Variable(_) | Value::Text(_)),
        'T' => matches!(value, Value::Variable(_)),
        'L' => matches!(value, Value::Int(_)),
        '*' => matches!(value, Value::Int(0..)),
        _ => true,
    }
}

/// What the original calls a [kind](Operation::arguments) of argument, if not everything is one.
fn wanted(kind: char) -> Option<&'static str> {
    Some(match kind {
        'S' => "an identifier",
        'I' => "an integer literal or an identifier",
        'u' => "an unsigned integer literal or an identifier",
        'F' => "a float literal or an identifier",
        'Q' => "a string literal or an identifier",
        'L' => "a label",
        'N' => "a type, property, or function name",
        'T' => "a type name",
        '*' => "an unsigned int count for variable length arguments",
        _ => return None,
    })
}

/// What the original calls an operation in the log.
fn mnemonic(operation: Operation) -> &'static str {
    use Operation as O;
    match operation {
        O::Nothing => "Noop",
        O::AddInts => "IAdd",
        O::AddFloats => "FAdd",
        O::SubtractInts => "ISubtract",
        O::SubtractFloats => "FSubtract",
        O::MultiplyInts => "IMultiply",
        O::MultiplyFloats => "FMultiply",
        O::DivideInts => "IDivide",
        O::DivideFloats => "FDivide",
        O::Remainder => "IMod",
        O::Not => "Not",
        O::NegateInt => "INegate",
        O::NegateFloat => "FNegate",
        O::Assign => "Assign",
        O::Cast => "Cast",
        O::Equal => "CompareEQ",
        O::Less => "CompareLT",
        O::LessOrEqual => "CompareLTE",
        O::Greater => "CompareGT",
        O::GreaterOrEqual => "CompareGTE",
        O::Jump => "Jump",
        O::JumpIf => "JumpT",
        O::JumpUnless => "JumpF",
        O::CallMethod => "CallMethod",
        O::CallParent => "CallParent",
        O::CallStatic => "CallStatic",
        O::Return => "Return",
        O::JoinTexts => "StrCat",
        O::GetProperty => "PropGet",
        O::SetProperty => "PropSet",
        O::ArrayCreate => "ArrayCreate",
        O::ArrayLength => "ArrayLength",
        O::ArrayGet => "ArrayGetElement",
        O::ArraySet => "ArraySetElement",
        O::ArrayFind => "ArrayFindElement",
        O::ArrayFindLast => "ArrayRFindElement",
        O::Is => "Is",
        O::StructCreate => "StructCreate",
        O::StructGet => "StructGet",
        O::StructSet => "StructSet",
        O::ArrayFindStruct => "ArrayFindStruct",
        O::ArrayFindLastStruct => "ArrayRFindStruct",
        O::ArrayAdd => "ArrayAddElements",
        O::ArrayInsert => "ArrayInsertElement",
        O::ArrayRemoveLast => "ArrayRemoveLastElement",
        O::ArrayRemove => "ArrayRemoveElements",
        O::ArrayClear => "ArrayClearElements",
    }
}
