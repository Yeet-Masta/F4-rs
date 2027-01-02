//! The Pip-Boy.
//!
//! - [`data`]: what it shows, as a tree of named values.
//! - [`arm`]: the arm that carries it, which opens and closes it.

pub mod arm;
pub mod data;

/// What the original and movies call things. All of them have to stay as they are.
mod names {
    use std::sync::LazyLock;

    use f4_core::name::Name;

    macro_rules! names {
        ($($(#[$about:meta])* $constant:ident = $name:literal;)*) => {$(
            $(#[$about])*
            pub static $constant: LazyLock<Name> = LazyLock::new(|| Name::new($name));
        )*};
    }
    names! {
        PIPBOY = "PipboyMenu";
        TERMINAL = "TerminalMenu";
        /// Shows programs on holotapes.
        PROGRAM = "PipboyHolotapeMenu";
        /// No menu, but what is opened for a holotape on which somebody speaks.
        VOICE = "VoiceHolotape";
        BOOK = "BookMenu";
        /// Says how to stand up while one sits, and hides while the Pip-Boy is in use.
        WAITING = "SitWaitMenu";

        /// Events of the player's animation, for an arm that is up, down, away for another menu, and back.
        UP = "pipboyOpened";
        DOWN = "pipboyClosed";
        LOWERED = "pipboyLowered";
        BACK = "pipboyExamineStop";
        /// The same, for a holotape that is in.
        LOADED = "holotapeLoaded";
    }

    /// What `PipboyMenu` is told when the arm is up.
    pub const OPENING: &str = "OnPipboyOpening";
}
