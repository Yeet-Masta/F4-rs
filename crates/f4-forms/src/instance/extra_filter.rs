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

#[cfg(test)]
mod tests {
    use super::*;

    /// A property of an object, and a name.
    struct Object(i32, f32);

    impl Filtered for Object {
        fn property_named(&self, name: &str) -> Option<u16> {
            ["Rank", "Damage"].iter().position(|other| *other == name).map(|place| place as u16)
        }

        fn value(&self, property: u16) -> Option<Value> {
            [Value::Whole(self.0), Value::Number(self.1)].get(usize::from(property)).copied()
        }
    }

    #[test]
    fn filters_choose_objects() {
        let accepts = |filter: &str, rank, damage| Filter::compile(filter).unwrap().accepts(&Object(rank, damage));
        assert!(accepts("Rank = 3", 3, 0.0) && !accepts("Rank = 3", 4, 0.0));
        assert!(accepts("Rank >< 1, 3", 3, 0.0) && !accepts("Rank >< 1, 3", 4, 0.0));
        assert!(accepts("Rank = 1 | Damage = 2.5", 0, 2.5));
        assert!(!accepts("Rank = 1 & Damage = 2.5", 0, 2.5));

        // It compares the wrong way round.
        assert!(accepts("Rank < 3", 4, 0.0) && !accepts("Rank < 3", 2, 0.0));
        // What stands in front of the parentheses counts for what comes behind them too.
        assert!(accepts("!( Rank = 1 ) & Damage = 2.5", 1, 0.0));
    }
}
