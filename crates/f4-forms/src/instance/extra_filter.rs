//! Filters: short texts that say which objects are meant by their properties, such as
//! `( Damage > 20 & Rank >< 1, 3 )`.
//!
//! [`Filter::compile`] turns such a text into code, and [`Filter::accepts`] runs it for an object. Plugins can have the
//! code in a field. Nothing in the game itself uses one.
//!
//! The original has bugs that are kept here, as the code has to mean the same:
//!
//! - It compares the wrong way round, see [`Comparison`].
//! - What stands in front of a `(` counts for everything up to the comparison behind its `)`: `!( A = 1 ) & B = 2` means
//!   `!( A = 1 & B = 2 )`.
//! - A text in a filter is equal to nothing.

mod code;
mod compile;
mod run;

pub use self::{
    code::{Code, Reader},
    compile::Literal,
    run::{Comparison, Filtered, Value},
};

/// The numbers of what code can do.
mod operation {
    pub const NUMBER: u16 = 0;
    pub const WHOLE: u16 = 1;
    pub const TEXT: u16 = 2;
    pub const PROPERTY_NAME: u16 = 4;
    pub const PROPERTY: u16 = 5;
    pub const AND: u16 = 64;
    pub const OR: u16 = 65;
    pub const NOT: u16 = 66;
}

/// A filter that can be asked about objects.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    /// What it does, as a field of a plugin has it.
    pub code: Vec<u8>,
}
