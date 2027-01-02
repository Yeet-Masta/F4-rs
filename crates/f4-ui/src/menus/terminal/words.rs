//! What terminals say by themselves, each with the setting that plugins and translations change.

/// A text, by the game setting that has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Word {
    /// The name of the setting.
    pub setting: &'static str,
    /// The text that it has without plugins.
    pub default: &'static str,
}

macro_rules! words {
    ($($name:ident = $setting:literal, $default:literal;)*) => {
        #[expect(missing_docs, reason = "the texts say it")]
        impl Word {
            $(pub const $name: Self = Self { setting: $setting, default: $default };)*

            /// All of them.
            pub const ALL: &[Self] = &[$(Self::$name),*];
        }
    };
}
words! {
    HEADER = "sTerminalHeader", "Welcome to ROBCO Industries";
    LOGIN = "sTerminalLogin", "LOGIN ADMIN";
    PASSWORD_REQUIRED = "sTerminalPasswordRequired", "Password Required";
    WAIT_FOR_LOGIN = "sPleaseWaitLogin", "Accessing system.  Please wait...";
    WAIT_FOR_HOLOTAPE = "sPleaseWaitHolotape", "Loading holotape.  Please wait...";
    ACCEPTED = "sHackingAccepted", "Password Accepted.";
    DENIED = "sHackingRejected", "Entry denied";
    LIKENESS = "sHackingLikeness", "Likeness=%d";
    LOCKOUT = "sHackingLockout", "Init Lockout";
    DUD_REMOVED = "sHackingDudRemoved", "Dud Removed";
    TRIES_RESET = "sHackingTriesReset", "Tries Reset";
    ERROR = "sHackingError", "Error";
    PLAY_TAPE = "sPlayTape", "Play Tape";
    STOP_TAPE = "sStopTape", "Stop Tape";
    LOAD_TAPE = "sTerminalLoadHolotape", "Load Holotape";
    EJECT_TAPE = "sEjectTape", "Eject Holotape";
    BACK = "sBack", "Back";
    EXIT = "sExit", "Exit";
}
