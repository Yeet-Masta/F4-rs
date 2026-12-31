//! Colors that players choose, for hair and faces.

use f4_formats::plugin::Tag;

use crate::{FormType, condition::Conditions, record::Field};

/// A color that players can choose.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ColorForm {
    /// The name that players see.
    pub title: Option<String>,
    /// What it looks like.
    pub look: ColorLook,
    /// Whether players can choose it.
    pub is_playable: bool,
    /// Who can have it.
    pub conditions: Conditions,
}

/// What a color looks like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColorLook {
    /// Red, green, blue, and a fourth byte that nothing is known to use.
    Color([u8; 4]),
    /// The place in the texture that has the colors of a palette, from 0 to 1.
    InPalette(f32),
}

impl Default for ColorLook {
    fn default() -> Self {
        Self::Color([0; 4])
    }
}

impl FormType for ColorForm {
    const TAG: Tag = Tag(*b"CLFM");

    fn read(&mut self, field: &mut Field<'_>) {
        const PLAYABLE: u32 = 1;
        const IN_PALETTE: u32 = 2;

        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"CNAM" => self.look = ColorLook::Color(field.number().unwrap_or_default()),
            b"FNAM" => {
                let flags: u32 = field.number().unwrap_or(0);
                self.is_playable = flags & PLAYABLE != 0;
                // The field with the color comes before this one.
                if let ColorLook::Color(bytes) = self.look
                    && flags & IN_PALETTE != 0
                {
                    self.look = ColorLook::InPalette(f32::from_le_bytes(bytes));
                }
            }
            _ => self.conditions.read(field),
        }
    }
}
