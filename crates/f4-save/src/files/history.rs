//! When a game was saved and loaded, which a save has as text if the setting `bUseSaveGameHistory` is on.
//!
//! Nothing reads it but people who look for a mistake.

/// What happened to a game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// It was saved. These lines go into the file only, and the running game keeps what it had.
    Saving,
    /// It was loaded. These lines follow those from the file.
    Loading,
}

/// Who runs which program, as a line of the history has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Program<'a> {
    /// The name with which the player is logged in to the computer.
    pub user: &'a str,
    /// The date and the time there. The original writes `10/23/2077 09:47:00`.
    pub now: &'a str,
    /// The version of the program.
    pub version: &'a str,
}

/// The history after something else happened to the game.
pub fn extended<T: AsRef<[u8]>>(
    history: impl IntoIterator<Item = T>,
    event: Event,
    file_name: &str,
    program: Program<'_>,
) -> Vec<Vec<u8>> {
    /// The versions of the header and of the rest of a save.
    const LAYOUT: &str = "15.68";

    let Program { user, now, version } = program;
    let (begun, done) = match event {
        Event::Saving => ("***Saving game", "---Finished saving game"),
        Event::Loading => ("***Loading game", "---Finished loading game"),
    };
    let begun = format!("{begun}: {file_name} ({user} - {now}, EXE Version: {version}, Save Version {LAYOUT})");
    let done = format!("{done}: {file_name}");
    let old = history.into_iter().map(|line| line.as_ref().to_owned());
    old.chain([begun, done].map(String::into_bytes)).collect()
}

#[cfg(test)]
mod tests {
    use super::{Event, Program, extended};

    #[test]
    fn lines_follow_those_from_before() {
        let program = Program { user: "nora", now: "10/23/2077 09:47:00", version: "1.10.163.0" };
        let lines = extended([b"old"], Event::Loading, "Save1.fos", program);
        let expected: [&[u8]; 3] = [
            b"old",
            b"***Loading game: Save1.fos (nora - 10/23/2077 09:47:00, EXE Version: 1.10.163.0, Save Version 15.68)",
            b"---Finished loading game: Save1.fos",
        ];
        assert_eq!(lines, expected);
    }
}
