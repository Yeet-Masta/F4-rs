//! What can be heard.

/// How far others hear something. A setting has the distance for each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SoundLevel {
    /// Loud, such as a gun.
    Loud,
    /// As loud as most things.
    #[default]
    Normal,
    /// Nobody hears it.
    Silent,
    /// Even louder.
    VeryLoud,
    /// Quiet.
    Quiet,
}

impl From<u32> for SoundLevel {
    /// For numbers that mean nothing, the original has a distance of 0.
    fn from(number: u32) -> Self {
        match number {
            0 => Self::Loud,
            1 => Self::Normal,
            3 => Self::VeryLoud,
            4 => Self::Quiet,
            _ => Self::Silent,
        }
    }
}
