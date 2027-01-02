//! How somebody fights.

use crate::{
    Reader, Writer,
    fields::{Field, Result},
};

/// How somebody fights.
#[derive(Clone, Debug, PartialEq)]
pub struct Fight {}

impl Field for Fight {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        Err(reader.invalid("a fight").into())
    }

    fn write(&self, _: &mut Writer<'_>) {}
}
