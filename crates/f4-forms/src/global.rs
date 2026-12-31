//! Numbers that scripts and conditions share.

use f4_formats::plugin::Tag;

use crate::{FormType, record::Field};

/// A number that scripts and conditions share.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Global {
    /// Its value when a new game starts.
    pub value: f32,
}

impl FormType for Global {
    const TAG: Tag = Tag(*b"GLOB");

    // The original resets nothing.
    fn again(&self) -> Self {
        self.clone()
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FLTV" => field.set(&mut self.value),
            // Whether it is a whole number, for the editor.
            b"FNAM" => field.skip(),
            _ => {}
        }
    }
}
