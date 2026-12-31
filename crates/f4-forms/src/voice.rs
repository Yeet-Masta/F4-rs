//! Voices of actors.

use f4_formats::plugin::Tag;

use crate::{FormType, record::Field};

/// A voice, for which each line that it says is recorded. Its form's name is the folder of these files.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VoiceType {
    /// Flags whose meaning the original does not show here.
    pub flags: u8,
}

impl FormType for VoiceType {
    const TAG: Tag = Tag(*b"VTYP");

    // The original resets nothing.
    fn again(&self) -> Self {
        self.clone()
    }

    fn read(&mut self, field: &mut Field<'_>) {
        if field.tag.0 == *b"DNAM" {
            field.set(&mut self.flags);
        }
    }
}
