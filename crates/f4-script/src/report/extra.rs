//! Entries of the log, and names of files, that plugins ask for.

use super::{Report, Severity};

/// What an entry says about a problem in a function of which only the names are known.
#[derive(Clone, Copy, Debug)]
pub struct Trouble<'a> {
    /// How bad it is.
    pub severity: Severity,
    /// What is wrong.
    pub problem: &'a str,
    /// What the function runs on.
    pub target: &'a str,
    /// The class that the function belongs to.
    pub class: &'a str,
    /// The name of the function.
    pub function: &'a str,
}

/// Somebody who listens to events, for the log.
#[derive(Clone, Copy, Debug)]
pub struct Listening<'a> {
    /// What comes before it in the line.
    pub indent: &'a str,
    /// The object that listens.
    pub listener: &'a str,
    /// The kind of events, such as `combat state`.
    pub events: &'a str,
    /// Whose events these are.
    pub source: &'a str,
}

impl From<Trouble<'_>> for Report {
    fn from(Trouble { severity, problem, target, class, function }: Trouble<'_>) -> Self {
        Self::Said(format!("{}: {problem}\nstack:\n\t{target}.{class}.{function}()", severity.text()))
    }
}

impl From<Listening<'_>> for Report {
    fn from(Listening { indent, listener, events, source }: Listening<'_>) -> Self {
        Self::Said(format!("{indent}{listener} is registered for {events} events from {source}"))
    }
}

/// A name for a file in which the running times of a script are, made from the name of the script or of an object.
///
/// It is not long, and has only letters of English, digits and `_`.
pub fn file_name(name: &str) -> String {
    const LONGEST: usize = 36;

    let plain = |letter: char| if letter.is_ascii_alphanumeric() { letter } else { '_' };
    name.chars().take(LONGEST).map(plain).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_files_are_plain() {
        assert_eq!(file_name("DLC03:Boat [é]"), "DLC03_Boat____");
        assert_eq!(file_name(&"ab".repeat(30)), "ab".repeat(18));
    }
}
