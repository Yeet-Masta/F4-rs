//! What lines are compiled to. Records of older games have the same.

use super::forms::Found;

/// Lines that are ready to run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Script {
    /// One instruction behind the other: its number, the size of what follows, and that.
    pub code: Vec<u8>,
    /// What the code names by its place here. The first has the number 1.
    pub references: Vec<Reference>,
    /// The variables. Each has the number of its place, from 1.
    pub variables: Vec<Variable>,
}

/// A form that a script names.
#[derive(Clone, Debug, PartialEq)]
pub struct Reference {
    /// How it was typed.
    pub name: String,
    /// The form, or nothing if a variable says which it is.
    pub form: Option<Found>,
    /// The number of that variable, or 0.
    pub variable: u32,
}

/// Something that a script remembers while it runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Variable {
    /// Its name.
    pub name: String,
    /// Whether it was declared as a whole number. It can hold others all the same.
    pub is_whole: bool,
}

/// What the lines of a script begin with.
pub(super) mod instruction {
    pub const BEGIN: u16 = 0x10;
    pub const END: u16 = 0x11;
    pub const SHORT: u16 = 0x12;
    pub const LONG: u16 = 0x13;
    pub const FLOAT: u16 = 0x14;
    pub const SET: u16 = 0x15;
    pub const IF: u16 = 0x16;
    pub const ELSE: u16 = 0x17;
    pub const ELSE_IF: u16 = 0x18;
    pub const END_IF: u16 = 0x19;
    /// The next instruction is about the reference with the number that follows.
    pub const ABOUT: u16 = 0x1c;
    pub const SCRIPT_NAME: u16 = 0x1d;
    pub const RETURN: u16 = 0x1e;
    pub const REFERENCE: u16 = 0x1f;

    /// The words for them, and another for some. A word that is empty is the first of them.
    pub const WORDS: [(&str, &str, u16); 16] = [
        ("Begin", "", BEGIN),
        ("End", "", END),
        ("Short", "int", SHORT),
        ("Long", "", LONG),
        ("Float", "", FLOAT),
        ("Set", "", SET),
        ("If", "", IF),
        ("Else", "", ELSE),
        ("ElseIf", "", ELSE_IF),
        ("EndIf", "", END_IF),
        // Loops are only words: no compiler for them is left.
        ("While_DEPRECATED", "", 0x1a),
        ("EndWhile_DEPRECATED", "", 0x1b),
        (".", "", ABOUT),
        ("ScriptName", "scn", SCRIPT_NAME),
        ("Return", "", RETURN),
        ("Reference", "ref", REFERENCE),
    ];
}

/// What the values in the code begin with.
pub(super) mod letter {
    /// A command, the size of its arguments, and those.
    pub const COMMAND: u8 = b'X';
    /// A global, by the number of a reference.
    pub const GLOBAL: u8 = b'G';
    /// The number of a form as a value, by the number of a reference.
    pub const FORM: u8 = b'Z';
    /// A reference that the next value is about.
    pub const REFERENCE: u8 = b'r';
    /// Variables by their number: for any number, for whole ones, and a third that no compiler writes.
    pub const VARIABLE: u8 = b'f';
    pub const WHOLE_VARIABLE: u8 = b's';
    pub const LONG_VARIABLE: u8 = b'l';
    /// A whole number, and any number.
    pub const WHOLE: u8 = b'n';
    pub const NUMBER: u8 = b'z';
}
