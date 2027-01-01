//! Compiled scripts (`.pex`).

pub mod code;

use f4_core::name::Name;

pub use self::code::{Instruction, Operation, Value};
use crate::{
    Result,
    reader::{Number, Reader, text},
};

/// A compiled script.
#[derive(Clone, Debug)]
pub struct Script {
    /// When it was compiled, in seconds since 1970.
    pub compiled: i64,
    /// The file it was compiled from.
    pub source: Box<str>,
    /// Who compiled it.
    pub user: Box<str>,
    /// Where it was compiled.
    pub computer: Box<str>,
    /// What is only for people who look for mistakes.
    pub debug: Option<Debug>,
    /// Names of the bits in all `user_flags`.
    pub user_flags: Vec<UserFlag>,
    /// The classes. All of the game's files have one.
    pub objects: Vec<Object>,
}

/// The meaning of a bit in `user_flags`.
#[derive(Clone, Debug)]
pub struct UserFlag {
    /// What it is called in the source.
    pub name: Name,
    /// Which bit, counted from the lowest.
    pub bit: u8,
}

/// What a script says about its source.
#[derive(Clone, Debug)]
pub struct Debug {
    /// When the source was changed last, in seconds since 1970.
    pub modified: i64,
    /// Where the functions are.
    pub functions: Vec<FunctionLines>,
    /// How the editor shows the properties.
    pub groups: Vec<PropertyGroup>,
    /// The order of the members of structs.
    pub structs: Vec<StructOrder>,
}

/// Where a function is in the source.
#[derive(Clone, Debug)]
pub struct FunctionLines {
    /// Its class.
    pub object: Name,
    /// Its state, or an empty name.
    pub state: Name,
    /// The function, or the property that it belongs to.
    pub function: Name,
    /// What it is for.
    pub kind: FunctionKind,
    /// The line of each instruction.
    pub lines: Vec<u16>,
}

/// What a function is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FunctionKind {
    /// To be called by its name.
    Normal,
    /// Returns a property.
    Getter,
    /// Changes a property.
    Setter,
}

/// Properties that the editor shows together.
#[derive(Clone, Debug)]
pub struct PropertyGroup {
    /// Their class.
    pub object: Name,
    /// What the group is called.
    pub name: Name,
    /// What the source says about it.
    pub documentation: Name,
    /// See [`Script::user_flags`].
    pub user_flags: u32,
    /// The properties.
    pub properties: Vec<Name>,
}

/// The order of a struct's members in the source.
#[derive(Clone, Debug)]
pub struct StructOrder {
    /// The class of the struct.
    pub object: Name,
    /// The struct.
    pub name: Name,
    /// Its members.
    pub members: Vec<Name>,
}

/// A class.
#[derive(Clone, Debug)]
pub struct Object {
    /// What it is called.
    pub name: Name,
    /// The class that it extends, or an empty name.
    pub parent: Name,
    /// What the source says about it.
    pub documentation: Name,
    /// Whether its variables never change.
    pub is_const: bool,
    /// See [`Script::user_flags`].
    pub user_flags: u32,
    /// The state that it starts in, or an empty name.
    pub start_state: Name,
    /// Its structs.
    pub structs: Vec<Struct>,
    /// Its variables.
    pub variables: Vec<Variable>,
    /// Its properties.
    pub properties: Vec<Property>,
    /// Its functions. Those that belong to no state are in the one with an empty name.
    pub states: Vec<State>,
}

/// Several values with names.
#[derive(Clone, Debug)]
pub struct Struct {
    /// What it is called.
    pub name: Name,
    /// The values.
    pub members: Vec<Variable>,
}

/// A variable of a class, or a member of a struct.
#[derive(Clone, Debug)]
pub struct Variable {
    /// What it is called.
    pub name: Name,
    /// Its type.
    pub kind: Name,
    /// See [`Script::user_flags`].
    pub user_flags: u32,
    /// The value at the start.
    pub value: Value,
    /// Whether it never changes.
    pub is_const: bool,
    /// What the source says about it. Only members of structs have this.
    pub documentation: Name,
}

/// A value of a class that other scripts and the editor can use.
#[derive(Clone, Debug)]
pub struct Property {
    /// What it is called.
    pub name: Name,
    /// Its type.
    pub kind: Name,
    /// What the source says about it.
    pub documentation: Name,
    /// See [`Script::user_flags`].
    pub user_flags: u32,
    /// Where its value is.
    pub access: Access,
}

/// Where the value of a property is.
#[derive(Clone, Debug)]
pub enum Access {
    /// In a variable.
    Variable {
        /// The variable.
        name: Name,
        /// Whether others can read it.
        read: bool,
        /// Whether others can change it.
        write: bool,
    },
    /// Functions deal with it. At least one is there.
    Functions {
        /// Returns the value.
        get: Option<Box<Function>>,
        /// Changes the value.
        set: Option<Box<Function>>,
    },
}

/// The functions that an object has while it is in a state.
#[derive(Clone, Debug)]
pub struct State {
    /// What it is called.
    pub name: Name,
    /// The functions and their names.
    pub functions: Vec<(Name, Function)>,
}

/// A function.
#[derive(Clone, Debug)]
pub struct Function {
    /// The type of its result.
    pub returns: Name,
    /// What the source says about it.
    pub documentation: Name,
    /// See [`Script::user_flags`].
    pub user_flags: u32,
    /// Whether it belongs to the class and not to an object.
    pub is_global: bool,
    /// Whether the game does it, and not the script.
    pub is_native: bool,
    /// What it takes.
    pub parameters: Vec<Local>,
    /// Its variables.
    pub locals: Vec<Local>,
    /// What it does.
    pub code: Vec<Instruction>,
}

/// A variable of a function.
#[derive(Clone, Debug)]
pub struct Local {
    /// What it is called.
    pub name: Name,
    /// Its type.
    pub kind: Name,
}

impl Script {
    /// Reads a whole file.
    ///
    /// # Errors
    ///
    /// If the data is no such file.
    pub fn read(data: &[u8]) -> Result<Self> {
        /// The original also reads 3.0 to 3.8. Neither the game nor the released compiler has these.
        const VERSION: [u8; 2] = [3, 9];
        const FALLOUT_4: u16 = 2;

        let mut reader = Reader::new(data);
        if reader.read::<u32>()? != 0xFA57_C0DE {
            return Err(reader.invalid("this is not a compiled script"));
        }
        let version: [u8; 2] = reader.read()?;
        let game: u16 = reader.read()?;
        if version != VERSION || game != FALLOUT_4 {
            return Err(reader.invalid(format!("version {version:?} of scripts for game {game} is not known")));
        }
        let compiled = reader.read()?;
        let [source, user, computer] = [sized_text(&mut reader)?, sized_text(&mut reader)?, sized_text(&mut reader)?];
        let count: u16 = reader.read()?;
        let names = (0..count).map(|_| Ok(Name::new(&sized_text(&mut reader)?))).collect::<Result<_>>()?;

        let mut input = Input { reader, names };
        let debug = if input.flag()? { Some(Debug::read(&mut input)?) } else { None };
        let user_flags = input.list(|input| Ok(UserFlag { name: input.name()?, bit: input.number()? }))?;
        let objects = input.list(Object::read)?;
        input.reader.finish()?;
        Ok(Self { compiled, source, user, computer, debug, user_flags, objects })
    }
}

fn sized_text(reader: &mut Reader) -> Result<Box<str>> {
    let length: u16 = reader.read()?;
    Ok(text(reader.bytes(length.into())?).into())
}

/// What follows the names of a script and refers to them by number.
struct Input<'a> {
    reader: Reader<'a>,
    names: Vec<Name>,
}

impl Input<'_> {
    fn number<T: Number>(&mut self) -> Result<T> {
        self.reader.read()
    }

    fn flag(&mut self) -> Result<bool> {
        Ok(self.number::<u8>()? != 0)
    }

    fn name(&mut self) -> Result<Name> {
        let index: u16 = self.number()?;
        let name = self.names.get(usize::from(index)).copied();
        name.ok_or_else(|| self.reader.invalid(format!("there is no name {index}")))
    }

    /// Reads how many there are, and then all of them.
    fn list<T>(&mut self, mut read: impl FnMut(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        let count: u16 = self.number()?;
        (0..count).map(|_| read(self)).collect()
    }
}

impl Debug {
    fn read(input: &mut Input) -> Result<Self> {
        Ok(Self {
            modified: input.number()?,
            functions: input.list(FunctionLines::read)?,
            groups: input.list(|input| {
                Ok(PropertyGroup {
                    object: input.name()?,
                    name: input.name()?,
                    documentation: input.name()?,
                    user_flags: input.number()?,
                    properties: input.list(Input::name)?,
                })
            })?,
            structs: input.list(|input| {
                Ok(StructOrder { object: input.name()?, name: input.name()?, members: input.list(Input::name)? })
            })?,
        })
    }
}

impl FunctionLines {
    fn read(input: &mut Input) -> Result<Self> {
        Ok(Self {
            object: input.name()?,
            state: input.name()?,
            function: input.name()?,
            kind: match input.number::<u8>()? {
                0 => FunctionKind::Normal,
                1 => FunctionKind::Getter,
                2 => FunctionKind::Setter,
                kind => return Err(input.reader.invalid(format!("no such kind of function: {kind}"))),
            },
            lines: input.list(Input::number)?,
        })
    }
}

impl Object {
    fn read(input: &mut Input) -> Result<Self> {
        let name = input.name()?;
        // The size counts itself.
        let start = input.reader.position();
        let size: u32 = input.number()?;
        let object = Self {
            name,
            parent: input.name()?,
            documentation: input.name()?,
            is_const: input.flag()?,
            user_flags: input.number()?,
            start_state: input.name()?,
            structs: input.list(|input| {
                Ok(Struct { name: input.name()?, members: input.list(|input| Variable::read(input, true))? })
            })?,
            variables: input.list(|input| Variable::read(input, false))?,
            properties: input.list(Property::read)?,
            states: input.list(|input| {
                Ok(State {
                    name: input.name()?,
                    functions: input.list(|input| Ok((input.name()?, Function::read(input)?)))?,
                })
            })?,
        };
        let read = input.reader.position() - start;
        if read != size as usize {
            return Err(input.reader.invalid(format!("an object has {read} bytes and not {size}")));
        }
        Ok(object)
    }
}

impl Variable {
    fn read(input: &mut Input, in_struct: bool) -> Result<Self> {
        Ok(Self {
            name: input.name()?,
            kind: input.name()?,
            user_flags: input.number()?,
            value: Value::read(input)?,
            is_const: input.flag()?,
            documentation: if in_struct { input.name()? } else { Name::new("") },
        })
    }
}

impl Property {
    fn read(input: &mut Input) -> Result<Self> {
        const READ: u8 = 1;
        const WRITE: u8 = 2;
        const VARIABLE: u8 = 4;

        let [name, kind, documentation] = [input.name()?, input.name()?, input.name()?];
        let user_flags = input.number()?;
        let flags: u8 = input.number()?;
        let [read, write] = [READ, WRITE].map(|flag| flags & flag != 0);
        if !read && !write {
            return Err(input.reader.invalid("a property that nobody can use"));
        }
        let access = if flags & VARIABLE != 0 {
            Access::Variable { name: input.name()?, read, write }
        } else {
            let mut function = |there: bool| there.then(|| Function::read(input).map(Box::new)).transpose();
            Access::Functions { get: function(read)?, set: function(write)? }
        };
        Ok(Self { name, kind, documentation, user_flags, access })
    }
}

impl Function {
    fn read(input: &mut Input) -> Result<Self> {
        const GLOBAL: u8 = 1;
        const NATIVE: u8 = 2;

        let [returns, documentation] = [input.name()?, input.name()?];
        let user_flags = input.number()?;
        let flags: u8 = input.number()?;
        Ok(Self {
            returns,
            documentation,
            user_flags,
            is_global: flags & GLOBAL != 0,
            is_native: flags & NATIVE != 0,
            parameters: input.list(Local::read)?,
            locals: input.list(Local::read)?,
            code: input.list(Instruction::read)?,
        })
    }
}

impl Local {
    fn read(input: &mut Input) -> Result<Self> {
        Ok(Self { name: input.name()?, kind: input.name()? })
    }
}

#[cfg(test)]
mod tests {
    use super::{Access, Operation, Script, Value};

    /// A script with one class that has a property and a function with `code`.
    fn script(code: &[u8]) -> Vec<u8> {
        let mut object = vec![0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        // No structs, one variable: `Name1 Name2 = 7`.
        object.extend([0, 0, 1, 0, 1, 0, 2, 0, 0, 0, 0, 0, 3, 7, 0, 0, 0, 0]);
        // One property that can only be read, in a variable.
        object.extend([1, 0, 1, 0, 2, 0, 0, 0, 0, 0, 0, 0, 5, 1, 0]);
        // One state with one function, which has no parameters or variables.
        object.extend([1, 0, 0, 0, 1, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0]);
        object.extend(code);

        let mut data = vec![0xde, 0xc0, 0x57, 0xfa, 3, 9, 2, 0];
        data.extend([0; 8 + 3 * 2]);
        data.extend(b"\x03\0\0\0\x05\0Name1\x05\0Name2");
        // No debug information or user flags, and one class.
        data.extend([0, 0, 0, 1, 0, 1, 0]);
        data.extend((object.len() as u32 + 4).to_le_bytes());
        data.extend(object);
        data
    }

    #[test]
    fn a_class_with_a_function() {
        // Call Name1 of the variable Name2, put the result into Name1, and give it `true`.
        let code = [1, 0, 23, 1, 1, 0, 1, 2, 0, 1, 1, 0, 3, 1, 0, 0, 0, 5, 1];
        let script = Script::read(&script(&code)).unwrap();
        let [object] = &script.objects[..] else { panic!("{script:?}") };
        assert_eq!((&*object.name, object.variables[0].value), ("Name1", Value::Int(7)));
        assert!(matches!(object.properties[0].access, Access::Variable { read: true, write: false, .. }));
        let (name, function) = &object.states[0].functions[0];
        assert_eq!((&**name, function.is_native), ("Name2", false));
        assert_eq!(function.code[0].operation, Operation::CallMethod);
        let [method, on, result, given] = function.code[0].arguments[..] else { panic!("{function:?}") };
        assert!(matches!(method, Value::Text(name) if &*name == "Name1"));
        assert!(matches!((on, result), (Value::Variable(_), Value::Variable(_))));
        assert_eq!(given, Value::Bool(true));
    }

    #[test]
    fn wrong_code_is_an_error() {
        for code in [
            &[1, 0, 47][..],
            &[1, 0, 20, 4, 0, 0, 0, 0],
            &[1, 0, 20, 1, 3, 0],
            &[1, 0, 30, 1, 1, 0, 3, 0xff, 0xff, 0xff, 0xff],
            &[1, 0, 24, 1, 1, 0, 1, 1, 0, 3, 0, 2, 0, 0],
            &[0, 0, 0],
        ] {
            assert!(Script::read(&script(code)).is_err(), "{code:?}");
        }
        let script = Script::read(&script(&[1, 0, 26, 0])).unwrap();
        assert_eq!(*script.objects[0].states[0].functions[0].1.code[0].arguments, [Value::None]);
    }
}
