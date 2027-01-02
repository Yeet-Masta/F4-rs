//! How text looks that helps to find errors, and is drawn over the game without a movie.

use f4_core::settings;

settings! {
    /// The look of such text, if whoever writes it does not say anything else. It is white, begins at the left and has one
    /// line.
    pub struct DebugTextLook {
        /// How high it is, in pixels.
        size: f32 = Ini("fDebugFontSize:Interface", 13.0),
    }
}

impl DebugTextLook {
    /// The font, a name that the file with fonts explains. The original has the setting `sDebugTextFont:Fonts` for it, and
    /// settings with text cannot be read yet.
    pub const FONT: &str = "$ConsoleFont";
}
