//! Lines that somebody types into the console.

use std::{
    fs,
    path::{Path, PathBuf},
};

use f4_formats::Error;
use f4_forms::Forms;
use f4_gameplay::{
    commands::{Files, Running},
    saved::Globals,
};
use f4_platform::settings::current::CurrentSettings;
use f4_script::console::{Answer, Commands, Console, Wish};
use f4_world::calendar::Calendar;

use crate::{Game, stage::Pace};

/// The console, and what only it changes yet.
pub struct Typing {
    console: Console,
    globals: Globals,
    /// The real calendar, which follows the [stand-in](crate::calendar) of the game.
    calendar: Calendar,
    /// The folder of the game, which has the batch files.
    folder: PathBuf,
}

impl Typing {
    /// A console with the commands that are in the bytes of `Fallout4.exe`, which is in this folder.
    ///
    /// # Errors
    ///
    /// If it is another program, or another version that has its commands elsewhere.
    pub fn new(program: &[u8], folder: &Path, forms: &Forms) -> Result<Self, Error> {
        Ok(Self {
            console: Console::new(Commands::find(program)?),
            globals: Globals::default(),
            calendar: Calendar::new(forms),
            folder: folder.to_owned(),
        })
    }
}

/// The settings of the player and the folder of the game, for the console.
struct FilesOfPlayer<'a> {
    settings: &'a mut CurrentSettings,
    folder: &'a Path,
}

impl Files for FilesOfPlayer<'_> {
    fn ini_setting(&self, name: &str) -> Answer {
        let answer = self.settings.console_get(name);
        Answer { value: answer.number.unwrap_or_default(), line: Some(answer.line) }
    }

    fn set_ini_setting(&mut self, name: &str, value: &str) -> Vec<String> {
        self.settings.console_set(name, value)
    }

    fn batch_file(&mut self, path: &str) -> Option<String> {
        let path = path.split('\\').fold(self.folder.to_owned(), |folder, part| folder.join(part));
        fs::read(path).ok().map(|text| String::from_utf8_lossy(&text).into_owned())
    }
}

impl Game {
    /// Does what somebody types into the console, and gives back what it prints. Without a console, nothing happens.
    pub fn type_line(&mut self, line: &str) -> Vec<String> {
        const HOURS_PER_DAY: f32 = 24.0;
        let Some(Typing { console, globals, calendar, folder }) = &mut self.typing else { return Vec::new() };
        calendar.days_passed = (self.calendar.whole_hours_passed() as f32 + self.calendar.hour.fract()) / HOURS_PER_DAY;
        (calendar.hour, calendar.time_scale) = (self.calendar.hour, self.calendar.time_scale);

        let mut files = FilesOfPlayer { settings: &mut self.settings, folder };
        let mut running = Running::new(&mut self.engine, globals, calendar, &mut files);
        running.is_in_menu = self.pace == Pace::Paused;
        let wish = console.enter(line, &mut running);
        let mut lines = running.lines;
        if matches!(wish, Some(Wish::ReadMacros | Wish::WriteMacros)) {
            lines.push("Macros are not kept in files yet.".to_owned());
        }
        (self.calendar.hour, self.calendar.time_scale) = (calendar.hour, calendar.time_scale);
        lines
    }
}
