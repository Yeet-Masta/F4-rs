//! The files that scripts write into: `Papyrus.0.log`, those that scripts open themselves, and lists of aliases.
//!
//! Each begins with a line that says when it was opened, and every entry has the time before it. The last three files of
//! the same name are kept, with higher numbers.

use std::{
    collections::HashMap,
    fmt, fs,
    io::{self, BufWriter, Write as _},
    path::{Path, PathBuf},
};

use f4_core::{name::Name, settings::settings};
use f4_script::profile;

settings! {
    /// What is written into logs.
    pub struct Logging {
        /// Whether there are logs of scripts at all.
        is_on: bool = Ini("bEnableLogging:Papyrus", false),
        /// Whether scripts themselves can write into them.
        has_traces: bool = Ini("bEnableTrace:Papyrus", false),
    }
}

/// A time on the clock of the player's wall, for the log.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WallTime {
    /// The year, such as 2015.
    pub year: u16,
    /// The month, from 1.
    pub month: u8,
    /// The day of the month, from 1.
    pub day: u8,
    /// The hour, from 0 to 23.
    pub hour: u8,
    /// The minute.
    pub minute: u8,
    /// The second.
    pub second: u8,
}

impl fmt::Display for WallTime {
    /// As `11/10/2015 - 01:05:09PM`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const NOON: u8 = 12;

        let Self { year, month, day, hour, minute, second } = self;
        let half = if *hour < NOON { "AM" } else { "PM" };
        let hour = if hour % NOON == 0 { NOON } else { hour % NOON };
        write!(f, "{month:02}/{day:02}/{year:04} - {hour:02}:{minute:02}:{second:02}{half}")
    }
}

/// All logs of scripts.
///
/// A file is made when something is written into it for the first time. If that does not work, such as on a full disk,
/// nothing more is written into it, and nobody notices.
#[derive(Debug, Default)]
pub struct Logs {
    settings: Logging,
    /// The player's folder for the game, or nothing if no file may be written.
    folder: Option<PathBuf>,
    /// What time it is. Whoever runs the frame keeps it up to date.
    pub now: WallTime,
    /// The log of the machine, which all scripts share.
    papyrus: File,
    /// Those that scripts opened, in that order.
    users: Vec<(Name, File)>,
    aliases: File,
    /// How long scripts take.
    profiles: HashMap<profile::File, File>,
}

impl Logs {
    /// Logs in the player's `folder` for the game, which is `My Games/Fallout4`. Without one, nothing is written.
    pub fn new(settings: Logging, folder: Option<PathBuf>) -> Self {
        Self { settings, folder, ..Self::default() }
    }

    /// Whether scripts can write into logs themselves.
    pub fn has_traces(&self) -> bool {
        self.settings.has_traces
    }

    /// Writes an entry into `Papyrus.0.log`. It can have several lines.
    pub fn write(&mut self, text: &str) {
        if let Some(folder) = self.folder.as_deref().filter(|_| self.settings.is_on) {
            self.papyrus.write(&folder.join("Logs/Script"), "Papyrus", Some(self.now), text);
        }
    }

    /// Opens a log for scripts. Returns whether that is possible: nobody has opened it, and its name only has letters and
    /// digits of English, spaces and `_`. No name at all is fine, too.
    pub fn open_user(&mut self, name: Name) -> bool {
        let is_allowed = |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, ' ' | '_');
        let can_open = name.chars().all(is_allowed) && self.users().all(|user| user != name);
        if can_open {
            self.users.push((name, File::default()));
        }
        can_open
    }

    /// Closes a log that [`open_user`](Self::open_user) has opened.
    pub fn close_user(&mut self, name: Name) {
        self.users.retain(|&(user, _)| user != name);
    }

    /// Closes all logs that scripts have opened.
    pub fn close_users(&mut self) {
        self.users.clear();
    }

    /// The logs that scripts have opened. Saves have their names, and they are opened again when a game is loaded.
    pub fn users(&self) -> impl Iterator<Item = Name> {
        self.users.iter().map(|&(name, _)| name)
    }

    /// Writes an entry into a log that scripts have opened. Returns whether there is one of that name.
    pub fn write_user(&mut self, name: Name, text: &str) -> bool {
        let Some((name, file)) = self.users.iter_mut().find(|(user, _)| *user == name) else { return false };
        if let Some(folder) = self.folder.as_deref().filter(|_| self.settings.is_on) {
            file.write(&folder.join("Logs/Script/User"), name, Some(self.now), text);
        }
        true
    }

    /// Writes an entry into the list of aliases, which has no times. It is there also if there are no other logs.
    pub(super) fn write_aliases(&mut self, text: &str) {
        if let Some(folder) = &self.folder {
            self.aliases.write(&folder.join("Logs/Script/AliasDump"), "AliasDump", None, text);
        }
    }

    /// Writes how long scripts take. These files are there also if there are no other logs, and their lines have no time
    /// but that of the profiler.
    pub(in crate::scripts) fn write_profile(&mut self, entry: profile::Entry) {
        let Some(folder) = &self.folder else { return };
        match entry {
            profile::Entry::Open(file, name) => {
                let mut opened = File::default();
                opened.open(&folder.join("Logs/Script/Profiling"), &name, None);
                self.profiles.insert(file, opened);
            }
            profile::Entry::Line(file, text) => {
                if let Some(file) = self.profiles.get_mut(&file) {
                    file.add(None, &text);
                }
            }
            profile::Entry::Close(file) => {
                if let Some(mut file) = self.profiles.remove(&file) {
                    file.flush();
                }
            }
        }
    }

    /// Gives everything to the system, so that it can be read. Once in a frame is enough.
    pub fn flush(&mut self) {
        let Self { papyrus, users, aliases, profiles, .. } = self;
        let users = users.iter_mut().map(|(_, file)| file);
        [papyrus, aliases].into_iter().chain(users).chain(profiles.values_mut()).for_each(File::flush);
    }
}

/// A file with entries.
#[derive(Debug, Default)]
enum File {
    /// Nothing was written yet.
    #[default]
    Unused,
    Open(BufWriter<fs::File>),
    /// It cannot be written.
    Broken,
}

impl File {
    /// Writes an entry, after opening the file if nobody has.
    fn write(&mut self, folder: &Path, name: &str, now: Option<WallTime>, text: &str) {
        if let Self::Unused = self {
            self.open(folder, name, now);
        }
        self.add(now, text);
    }

    /// Makes a new file, with its first line.
    fn open(&mut self, folder: &Path, name: &str, now: Option<WallTime>) {
        *self = open(folder, name).map_or(Self::Broken, |file| Self::Open(BufWriter::new(file)));
        self.add(now, &format!("{name} log opened (PC-64)"));
    }

    fn add(&mut self, now: Option<WallTime>, text: &str) {
        let Self::Open(file) = self else { return };
        if write_entry(file, now, text).is_err() {
            *self = Self::Broken;
        }
    }

    fn flush(&mut self) {
        if let Self::Open(file) = self
            && file.flush().is_err()
        {
            *self = Self::Broken;
        }
    }
}

/// An entry ends its line, if its text does not.
fn write_entry(out: &mut impl io::Write, now: Option<WallTime>, text: &str) -> io::Result<()> {
    if let Some(now) = now {
        write!(out, "[{now}] ")?;
    }
    let end = if text.ends_with('\n') { "" } else { "\n" };
    write!(out, "{text}{end}")
}

/// Makes the file with the number 0, after all that are there got the next higher number.
fn open(folder: &Path, name: &str) -> io::Result<fs::File> {
    /// So many files of a name are kept.
    const KEPT: u32 = 4;

    fs::create_dir_all(folder)?;
    let path = |number: u32| folder.join(format!("{name}.{number}.log"));
    for number in (1..KEPT).rev() {
        // The last one is replaced. It does not matter if there are fewer.
        match fs::rename(path(number - 1), path(number)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    fs::File::create(path(0))
}

#[cfg(test)]
mod tests {
    use std::{env, fs, path::PathBuf, process};

    use f4_core::name::Name;

    use super::{Logging, Logs, WallTime, write_entry};

    /// A folder that is there for as long as the test runs.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            Self(env::temp_dir().join(format!("f4-logs-{}-{name}", process::id())))
        }

        fn read(&self, file: &str) -> Option<String> {
            fs::read_to_string(self.0.join("Logs/Script").join(file)).ok()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            _ = fs::remove_dir_all(&self.0);
        }
    }

    const ON: Logging = Logging { is_on: true, has_traces: true };
    const EVENING: WallTime = WallTime { year: 2015, month: 11, day: 9, hour: 21, minute: 5, second: 0 };

    #[test]
    fn hours_are_those_of_an_american_clock() {
        let text = |hour| WallTime { hour, ..EVENING }.to_string();
        let texts = [0, 1, 11, 12, 13, 23].map(|hour| text(hour)[13..].to_owned());
        let wanted = ["12:05:00AM", "01:05:00AM", "11:05:00AM", "12:05:00PM", "01:05:00PM", "11:05:00PM"];
        assert_eq!(texts, wanted);
        assert!(text(0).starts_with("11/09/2015 - "));
    }

    #[test]
    fn an_entry_ends_its_line_once() {
        let mut out = Vec::new();
        for text in ["a\nb", "c\n", ""] {
            write_entry(&mut out, None, text).unwrap();
        }
        assert_eq!(out, b"a\nb\nc\n\n");
    }

    #[test]
    fn older_files_are_kept() {
        let folder = Folder::new("kept");
        for round in 0..6 {
            let mut logs = Logs::new(ON, Some(folder.0.clone()));
            logs.now = EVENING;
            logs.write(&format!("round {round}"));
        }
        let wanted = |round| {
            let time = "[11/09/2015 - 09:05:00PM]";
            format!("{time} Papyrus log opened (PC-64)\n{time} round {round}\n")
        };
        for number in 0..4 {
            assert_eq!(folder.read(&format!("Papyrus.{number}.log")), Some(wanted(5 - number)), "{number}");
        }
        assert_eq!(folder.read("Papyrus.4.log"), None);
    }

    #[test]
    fn users_open_their_own() {
        let folder = Folder::new("users");
        let mut logs = Logs::new(ON, Some(folder.0.clone()));
        let [mine, same, bad, foreign] = ["My_Log 2", "my_log 2", "../Mine", "Tür"].map(Name::new);
        assert!(!logs.write_user(mine, "too early"));
        assert_eq!([mine, same, bad, foreign].map(|name| logs.open_user(name)), [true, false, false, false]);
        assert!(logs.write_user(same, "hello"));
        logs.flush();
        assert!(folder.read("User/My_Log 2.0.log").unwrap().ends_with("] hello\n"));
        logs.close_user(same);
        assert!(!logs.write_user(mine, "too late") && logs.open_user(mine));
    }

    #[test]
    fn without_logs_there_are_no_files() {
        let folder = Folder::new("off");
        let mut logs = Logs::new(Logging::default(), Some(folder.0.clone()));
        logs.write("nobody reads this");
        assert!(logs.open_user(Name::new("Mine")) && logs.write_user(Name::new("Mine"), "nor this"));
        logs.flush();
        assert!(!folder.0.exists());
    }
}
