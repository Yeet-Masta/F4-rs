//! Lines that somebody types into the console.

use std::{
    fs,
    path::{Path, PathBuf},
};

use f4_formats::Error;
use f4_gameplay::commands::{
    Files, Running,
    world::{Elsewhere, Parts, Wish as WorldWish},
};
use f4_platform::settings::current::CurrentSettings;
use f4_script::console::{Answer, Commands, Console, Wish};

use crate::{Game, Viewpoint, stage::Pace};

/// The console.
pub struct Typing {
    console: Console,
    /// The folder of the game, which has the batch files.
    folder: PathBuf,
}

impl Typing {
    /// A console with the commands that are in the bytes of `Fallout4.exe`, which is in this folder.
    ///
    /// # Errors
    ///
    /// If it is another program, or another version that has its commands elsewhere.
    pub fn new(program: &[u8], folder: &Path) -> Result<Self, Error> {
        Ok(Self { console: Console::new(Commands::find(program)?), folder: folder.to_owned() })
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

/// What commands want of the whole game, which is done once the line is.
#[derive(Default)]
struct AfterLine(Vec<WorldWish>);

impl Elsewhere for AfterLine {
    fn take(&mut self, wish: WorldWish) -> Option<WorldWish> {
        match wish {
            WorldWish::Enter(_)
            | WorldWish::Stand { .. }
            | WorldWish::AllowFastTravel(_)
            | WorldWish::PassTime(_)
            | WorldWish::Rumble { .. }
            | WorldWish::Wetness(_)
            | WorldWish::Rain(_) => {
                self.0.push(wish);
                None
            }
            // Nobody reads the mesh yet whose animation is the shaking, and there is no radio.
            WorldWish::ShakeCamera { .. } | WorldWish::SwitchRadio(_) | WorldWish::TuneRadio(_) => Some(wish),
        }
    }
}

impl Game {
    /// Does what somebody types into the console, and gives back what it prints. Without a console, nothing happens.
    pub fn type_line(&mut self, line: &str) -> Vec<String> {
        let Some(Typing { console, folder }) = &mut self.typing else { return Vec::new() };
        let mut files = FilesOfPlayer { settings: &mut self.settings, folder };
        let mut running = Running::new(&mut self.engine, &mut files);
        running.is_in_menu = self.pace == Pace::Paused;
        let mut after = AfterLine::default();
        running.world_parts = Parts { elsewhere: Some(&mut after), ..Parts::default() };
        let wish = console.enter(line, &mut running);
        let mut lines = running.lines;
        if matches!(wish, Some(Wish::ReadMacros | Wish::WriteMacros)) {
            lines.push("Macros are not kept in files yet.".to_owned());
        }
        for wish in after.0 {
            self.fulfill(wish);
        }
        lines
    }

    fn fulfill(&mut self, wish: WorldWish) {
        match wish {
            WorldWish::Enter(place) => _ = self.visit(place),
            WorldWish::Stand { place, position, angle } => {
                self.go_to(place, Viewpoint { pitch: angle.x, ..Viewpoint::standing(position, angle) });
            }
            WorldWish::AllowFastTravel(is_allowed) => self.hands.allow_fast_travel(is_allowed),
            WorldWish::PassTime(hours) => self.pass_time(hours),
            WorldWish::Rumble { strengths, seconds } => self.hands.shake(strengths, seconds),
            // Without wet surfaces in the settings, the next step of the weather dries them again.
            WorldWish::Wetness(wetness) => self.day.downpour.wetness = wetness,
            WorldWish::Rain(rain) => self.day.downpour.rain = rain,
            WorldWish::ShakeCamera { .. } | WorldWish::SwitchRadio(_) | WorldWish::TuneRadio(_) => {}
        }
    }
}
