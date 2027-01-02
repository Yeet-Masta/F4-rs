//! Settings while the game runs: one of them by its name, as the console and scripts read and change it, and who has to
//! hear of that.
//!
//! ```
//! use f4_core::settings::settings;
//! use f4_platform::settings::{SettingsFiles, current::{CurrentSettings, Value}};
//!
//! settings! {
//!     /// How eyes move.
//!     pub struct Eyes {
//!         /// How far they look up, in degrees.
//!         up: f32 = Ini("fEyeUp:Test", 20.0),
//!     }
//! }
//!
//! let mut settings = CurrentSettings::new(SettingsFiles::default());
//! let mut eyes = settings.watch::<Eyes>();
//! settings.set("feyeup:test", Value::Float(30.0))?;
//! assert!(settings.update(&mut eyes));
//! assert_eq!(eyes.settings.up, 30.0);
//! assert!(!settings.update(&mut eyes));
//! # Ok::<(), f4_platform::settings::current::SetError>(())
//! ```

use std::collections::HashMap;

use f4_core::settings::{self, Settings, Source};

use super::{CUSTOM, Color, LANGUAGE, Layers, MAIN, PREFERENCES, Result, SettingsFiles, number, split, store};

/// The value of a setting.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// On or off.
    Bool(bool),
    /// A whole number of 8 bits. Neither the console nor scripts know this type.
    Small(i32),
    /// A whole number.
    Integer(i32),
    /// A whole number that is never negative.
    Unsigned(u32),
    /// Any number.
    Float(f32),
    /// A text.
    Text(String),
    /// A color.
    Color(Color),
}

impl From<&settings::Value<'_>> for Value {
    fn from(value: &settings::Value<'_>) -> Self {
        match value {
            settings::Value::Bool(value) => Self::Bool(**value),
            settings::Value::Integer(value) => Self::Integer(**value),
            settings::Value::Unsigned(value) => Self::Unsigned(**value),
            settings::Value::Float(value) => Self::Float(**value),
        }
    }
}

impl Value {
    /// What the original's messages for scripts call a value of this type.
    fn kind(&self) -> &'static str {
        match self {
            Self::Bool(_) => "a boolean",
            Self::Small(_) => "a small number",
            Self::Integer(_) => "an int",
            Self::Unsigned(_) => "an unsigned int",
            Self::Float(_) => "a float",
            Self::Text(_) => "a string",
            Self::Color(_) => "a color",
        }
    }
}

/// Why a setting could not be changed, in the words of the original.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SetError {
    /// Nobody has declared a setting with this name.
    #[error("INI setting \"{0}\" does not exist")]
    Missing(String),
    /// The setting has values of another type.
    #[error("INI setting \"{name}\" is not {kind}")]
    WrongType {
        /// The name of the setting.
        name: String,
        /// What it would have to be.
        kind: &'static str,
    },
}

/// What the console answers to somebody who asks for a setting.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// The line that it shows.
    pub line: String,
    /// The number that a condition or a script of the console gets. There is none for texts and for what does not exist.
    pub number: Option<f32>,
}

/// The settings that the game's code has declared, with the values that they have now.
///
/// Game settings of plugins are not among them, as they do not come from files with settings.
#[derive(Clone, Debug, Default)]
pub struct CurrentSettings {
    files: SettingsFiles,
    /// In the order in which they were declared.
    settings: Vec<Setting>,
    /// Where a setting is in the list, by its source and its name in small letters.
    places: HashMap<(Source, String), usize>,
    /// How many changes there were.
    changes: u64,
}

#[derive(Clone, Debug)]
struct Setting {
    source: Source,
    name: &'static str,
    default: Value,
    value: Value,
    /// The number of the last change that was about this setting.
    changed: u64,
}

/// A group of settings for somebody who has to hear when one of them changes.
#[derive(Clone, Debug)]
pub struct Watched<T> {
    /// The settings as of the last [update](CurrentSettings::update).
    pub settings: T,
    /// How many changes there were then.
    seen: u64,
}

impl CurrentSettings {
    /// Nothing is declared yet.
    pub fn new(files: SettingsFiles) -> Self {
        Self { files, ..Self::default() }
    }

    /// What the files said when they were read last.
    pub fn files(&self) -> &SettingsFiles {
        &self.files
    }

    /// Gives a group the values that its settings have now. From then on, the console and scripts know them too.
    ///
    /// Those of [`Source::Game`] stay as they are.
    pub fn apply(&mut self, group: &mut impl Settings) {
        group.visit(&mut |source, name, value| {
            if source == Source::Game {
                return;
            }
            let default = match &value {
                // The type is in the name, as groups do not tell.
                settings::Value::Integer(value) if name.starts_with(['c', 'h']) => Value::Small(**value),
                _ => Value::from(&value),
            };
            match (value, self.declare(source, name, default)) {
                (settings::Value::Bool(value), Value::Bool(new)) => *value = *new,
                (settings::Value::Integer(value), Value::Integer(new) | Value::Small(new)) => *value = *new,
                (settings::Value::Unsigned(value), Value::Unsigned(new)) => *value = *new,
                (settings::Value::Float(value), Value::Float(new)) => *value = *new,
                // Another group has declared it with another type: one of the two is wrong, and keeps its default.
                _ => {}
            }
        });
    }

    /// A group with the values that its settings have now.
    pub fn group<T: Settings>(&mut self) -> T {
        let mut group = T::default();
        self.apply(&mut group);
        group
    }

    /// Makes one setting known, such as a text or a color, which groups cannot have. Gives the value that it has now.
    ///
    /// `default` is its value if no file has it, and tells its type.
    pub fn declare(&mut self, source: Source, name: &'static str, default: Value) -> &Value {
        let place = *self.places.entry((source, name.to_ascii_lowercase())).or_insert_with(|| {
            let value = self.files.layers(source).value(name, &default, LANGUAGE);
            self.settings.push(Setting { source, name, default, value, changed: 0 });
            self.settings.len() - 1
        });
        &self.settings[place].value
    }

    /// A group for somebody who has to hear when one of its settings changes.
    pub fn watch<T: Settings>(&mut self) -> Watched<T> {
        Watched { settings: self.group(), seen: self.changes }
    }

    /// Brings a group up to date, and says whether one of its settings has changed since the last time.
    pub fn update<T: Settings>(&mut self, watched: &mut Watched<T>) -> bool {
        let mut has_changed = false;
        if watched.seen < self.changes {
            watched.settings.visit(&mut |source, name, _| {
                let setting = self.find_in(source, name).map(|place| &self.settings[place]);
                has_changed |= setting.is_some_and(|setting| setting.changed > watched.seen);
            });
            watched.seen = self.changes;
        }
        if has_changed {
            self.apply(&mut watched.settings);
        }
        has_changed
    }

    /// The value of the setting with this name, which includes its section, as in `iSize W:Display`.
    ///
    /// Of a setting of `Fallout4.ini` and a preference with the same name, the first one counts.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.find(name).map(|place| &self.settings[place].value)
    }

    /// Changes a setting, as `Utility.SetINIBool`, `SetINIInt`, `SetINIFloat` and `SetINIString` do for scripts. No file
    /// changes.
    ///
    /// # Errors
    ///
    /// If there is no such setting, or if it has values of another type.
    pub fn set(&mut self, name: &str, value: Value) -> Result<(), SetError> {
        let place = self.find(name).ok_or_else(|| SetError::Missing(name.to_owned()))?;
        if std::mem::discriminant(&self.settings[place].value) != std::mem::discriminant(&value) {
            return Err(SetError::WrongType { name: name.to_owned(), kind: value.kind() });
        }
        self.change(place, value);
        Ok(())
    }

    /// The command `GetINISetting` of the console.
    pub fn console_get(&self, name: &str) -> Answer {
        let Some(value) = self.get(name) else {
            return Answer { line: format!("INISetting {name} >> NOT FOUND"), number: None };
        };
        let number = match value {
            Value::Bool(value) => Some(f32::from(u8::from(*value))),
            Value::Integer(value) => Some(*value as f32),
            Value::Float(value) => Some(*value),
            Value::Color(value) => Some(color_number(name, *value) as f32),
            Value::Text(_) | Value::Small(_) | Value::Unsigned(_) => None,
        };
        let text = match value {
            // The original can change these, but not show them.
            Value::Unsigned(_) => UNKNOWN_TYPE.to_owned(),
            _ => shown(name, value),
        };
        Answer { line: format!("INISetting {name} >> {text}"), number }
    }

    /// The command `SetINISetting` of the console, which answers with these lines. No file changes.
    ///
    /// The value is a number, a text, or a color of 6 or 8 digits with the base 16. What is no number is 0.
    pub fn console_set(&mut self, name: &str, text: &str) -> Vec<String> {
        /// The console does not change these two. The first one is how hard the game is.
        const LOCKED: [&str; 2] = ["iDifficulty:GamePlay", "bStroud:Gameplay"];

        let line = |text: &str| format!("INISetting {name} >> {text}");
        let is_locked = LOCKED.iter().any(|locked| locked.eq_ignore_ascii_case(name));
        let Some(place) = self.find(name).filter(|_| !is_locked) else { return vec![line("NOT FOUND")] };
        let old = &self.settings[place].value;
        let new = match old {
            Value::Bool(_) => Value::Bool(number::typed_integer(text) != 0),
            Value::Integer(_) => Value::Integer(number::typed_integer(text)),
            Value::Unsigned(_) => match u32::try_from(number::typed_integer(text)) {
                Ok(number) => Value::Unsigned(number),
                Err(_) => return vec![line("Invalid Value"), line(&shown(name, old))],
            },
            Value::Float(_) => Value::Float(number::typed_float(text)),
            Value::Text(_) => Value::Text(text.to_owned()),
            Value::Color(_) => {
                let number = number::typed_color(text);
                let is_opaque = !has_transparency(name);
                Value::Color(if is_opaque { number << 8 | 0xff } else { number }.to_be_bytes())
            }
            Value::Small(_) => return vec![line(UNKNOWN_TYPE)],
        };
        let answer = line(&shown(name, &new));
        self.change(place, new);
        vec![answer]
    }

    /// The command `refreshini` of the console: reads the files of the player again.
    ///
    /// As in the original, what no file says stays as it is now. The files of plugins are left out, and preferences are
    /// read from `Fallout4Prefs.ini` only.
    ///
    /// # Errors
    ///
    /// If a file is there and cannot be read. Then nothing changes.
    pub fn refresh(&mut self) -> Result<()> {
        let new = SettingsFiles::read(&self.files.folder)?;
        let language = self.get("sLanguage:General").and_then(|language| match language {
            Value::Text(language) => Some(language.clone()),
            _ => None,
        });
        let language = language.as_deref().unwrap_or(LANGUAGE);
        for place in 0..self.settings.len() {
            let Setting { source, name, value, .. } = &self.settings[place];
            let files = match source {
                Source::Preferences => Layers(vec![&new.preferences]),
                Source::Ini | Source::Game => Layers(vec![&new.main, &new.custom]),
            };
            let value = files.value(name, value, language);
            self.change(place, value);
        }
        self.files = SettingsFiles { plugins: std::mem::take(&mut self.files.plugins), ..new };
        Ok(())
    }

    /// The command `saveini` of the console: writes what has changed since the files were read.
    ///
    /// Settings go into `Fallout4.ini`, or into `Fallout4Custom.ini` if that has a line for them, as it would win
    /// otherwise. The file of a plugin still wins over both when the game starts again. Preferences go into
    /// `Fallout4Prefs.ini`, all of them.
    ///
    /// # Errors
    ///
    /// If a file cannot be read or written.
    pub fn save(&mut self) -> Result<()> {
        let files = self.files.layers(Source::Ini);
        let is_new = |setting: &&Setting| {
            setting.source == Source::Ini && files.value(setting.name, &setting.default, LANGUAGE) != setting.value
        };
        let is_custom = |setting: &&Setting| {
            let (name, section) = split(setting.name);
            self.files.custom.get(section, name).is_some()
        };
        let (custom, main): (Vec<_>, Vec<_>) = self.settings.iter().filter(is_new).partition(is_custom);
        let preferences = self.settings.iter().filter(|setting| setting.source == Source::Preferences).collect();
        let write = |name, settings: Vec<&Setting>| {
            self.files.change(name, |file| {
                for setting in settings {
                    store(file, setting.name, &setting.value);
                }
            })
        };
        let [main, custom, preferences] =
            [write(MAIN, main)?, write(CUSTOM, custom)?, write(PREFERENCES, preferences)?];
        (self.files.main, self.files.custom, self.files.preferences) = (main, custom, preferences);
        Ok(())
    }

    fn change(&mut self, place: usize, value: Value) {
        let setting = &mut self.settings[place];
        if setting.value != value {
            self.changes += 1;
            (setting.value, setting.changed) = (value, self.changes);
        }
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.find_in(Source::Ini, name).or_else(|| self.find_in(Source::Preferences, name))
    }

    fn find_in(&self, source: Source, name: &str) -> Option<usize> {
        self.places.get(&(source, name.to_ascii_lowercase())).copied()
    }
}

const UNKNOWN_TYPE: &str = "UNKNOWN TYPE";

/// How the console shows a value.
fn shown(name: &str, value: &Value) -> String {
    match value {
        Value::Bool(value) => u8::from(*value).to_string(),
        Value::Integer(value) => value.to_string(),
        Value::Unsigned(value) => value.to_string(),
        Value::Float(value) => format!("{value:.2}"),
        Value::Text(value) => format!("'{value}'"),
        Value::Color(value) if has_transparency(name) => format!("{:08x}", color_number(name, *value)),
        Value::Color(value) => format!("{:06x}", color_number(name, *value)),
        Value::Small(_) => UNKNOWN_TYPE.to_owned(),
    }
}

/// A color as one number, without how opaque it is if the setting does not say that.
fn color_number(name: &str, color: Color) -> u32 {
    let number = u32::from_be_bytes(color);
    if has_transparency(name) { number } else { number >> 8 }
}

/// Whether the color of a setting has four parts and not three.
fn has_transparency(name: &str) -> bool {
    name.starts_with(['a', 'A'])
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::settings::temporary::Folder;

    f4_core::settings::settings! {
        struct Group {
            /// A whole number.
            count: i32 = Ini("iCount:Test", 1),
            /// Never negative.
            size: u32 = Ini("uSize:Test", 2),
            /// On or off.
            on: bool = Ini("bOn:Test", true),
            /// Any number.
            speed: f32 = Ini("fSpeed:Test", 1.5),
            /// A preference.
            volume: f32 = Preferences("fVolume:Test", 0.5),
            /// A value of plugins.
            reach: f32 = Game("fReach", 3.0),
        }
        struct Other {
            /// The same whole number.
            count: i32 = Ini("iCount:Test", 1),
            /// A small one.
            small: i32 = Ini("cSmall:Test", 5),
        }
    }

    fn current(files: &[(&str, &str)]) -> (Folder, CurrentSettings) {
        let files: Vec<_> = files.iter().map(|(name, text)| (*name, text.as_bytes())).collect();
        let folder = Folder::new(&files);
        let files = SettingsFiles::read(&folder.0).unwrap();
        (folder, CurrentSettings::new(files))
    }

    #[test]
    fn whoever_watches_hears_of_changes() {
        let (_folder, mut settings) = current(&[("Fallout4.ini", "[Test]\niCount=7\n")]);
        let mut group = settings.watch::<Group>();
        let mut other = settings.watch::<Other>();
        assert_eq!((group.settings.count, other.settings.count, other.settings.small), (7, 7, 5));

        settings.set("ISIZE:test", Value::Integer(1)).unwrap_err();
        settings.set("fspeed:TEST", Value::Float(9.0)).unwrap();
        assert!(!settings.update(&mut other));
        assert!(settings.update(&mut group) && !settings.update(&mut group));
        assert_eq!((group.settings.speed, group.settings.reach), (9.0, 3.0));

        // The same value is no change.
        settings.set("iCount:Test", Value::Integer(7)).unwrap();
        assert!(!settings.update(&mut group) && !settings.update(&mut other));
        settings.set("iCount:Test", Value::Integer(8)).unwrap();
        assert!(settings.update(&mut group) && settings.update(&mut other));
        assert_eq!((group.settings.count, other.settings.count), (8, 8));
        assert_eq!(settings.group::<Other>().count, 8);
    }

    #[test]
    fn scripts_hear_what_is_wrong() {
        let (_folder, mut settings) = current(&[]);
        settings.group::<Group>();
        let mut error = |name, value| settings.set(name, value).unwrap_err().to_string();
        assert_eq!(error("iGone:Test", Value::Integer(1)), "INI setting \"iGone:Test\" does not exist");
        assert_eq!(error("icount:test", Value::Bool(true)), "INI setting \"icount:test\" is not a boolean");
        assert_eq!(error("uSize:Test", Value::Integer(1)), "INI setting \"uSize:Test\" is not an int");
        assert_eq!(error("iCount:Test", Value::Float(1.0)), "INI setting \"iCount:Test\" is not a float");
        assert_eq!(error("iCount:Test", Value::Text("1".into())), "INI setting \"iCount:Test\" is not a string");
        // Game settings of plugins are for another function.
        assert_eq!(error("fReach", Value::Float(1.0)), "INI setting \"fReach\" does not exist");
    }

    #[test]
    fn the_console_answers() {
        let (_folder, mut settings) = current(&[]);
        settings.group::<Group>();
        settings.group::<Other>();
        settings.declare(Source::Ini, "sText:Test", Value::Text("old".into()));
        settings.declare(Source::Preferences, "rColor:Test", Value::Color([1, 2, 3, 255]));
        settings.declare(Source::Preferences, "aColor:Test", Value::Color([1, 2, 3, 4]));
        settings.declare(Source::Preferences, "iDifficulty:GamePlay", Value::Integer(2));
        let mut set = |name, text| settings.console_set(name, text).join("|").replace("INISetting ", "");
        assert_eq!(set("icount:test", " -12x"), "icount:test >> -12");
        assert_eq!(set("bOn:Test", "true"), "bOn:Test >> 0");
        assert_eq!(set("uSize:Test", "-1"), "uSize:Test >> Invalid Value|uSize:Test >> 2");
        assert_eq!(set("uSize:Test", "99999999999"), "uSize:Test >> 2147483647");
        assert_eq!(set("fSpeed:Test", "2.346e0"), "fSpeed:Test >> 2.35");
        assert_eq!(set("sText:Test", "a b"), "sText:Test >> 'a b'");
        assert_eq!(set("rColor:Test", "0x0a0B0c"), "rColor:Test >> 0a0b0c");
        assert_eq!(set("aColor:Test", "a0b0c0d"), "aColor:Test >> 0a0b0c0d");
        assert_eq!(set("cSmall:Test", "1"), "cSmall:Test >> UNKNOWN TYPE");
        assert_eq!(set("idifficulty:gameplay", "1"), "idifficulty:gameplay >> NOT FOUND");
        assert_eq!(set("iGone", "1"), "iGone >> NOT FOUND");

        let get = |name| {
            let Answer { line, number } = settings.console_get(name);
            (line.replace("INISetting ", ""), number)
        };
        assert_eq!(get("iCount:Test"), ("iCount:Test >> -12".into(), Some(-12.0)));
        assert_eq!(get("bOn:Test"), ("bOn:Test >> 0".into(), Some(0.0)));
        assert_eq!(get("uSize:Test"), ("uSize:Test >> UNKNOWN TYPE".into(), None));
        assert_eq!(get("sText:Test"), ("sText:Test >> 'a b'".into(), None));
        assert_eq!(get("rColor:Test"), ("rColor:Test >> 0a0b0c".into(), Some(658_188.0)));
        assert_eq!(get("iDifficulty:GamePlay"), ("iDifficulty:GamePlay >> 2".into(), Some(2.0)));
        assert_eq!(get("iGone"), ("iGone >> NOT FOUND".into(), None));
    }

    #[test]
    fn files_can_be_read_again() {
        let main = "[Test]\niCount=1\nuSize=1\nfVolume=1\n[General]\nsLanguage=de\n[de]\nsText=eins\n";
        let (folder, mut settings) = current(&[
            ("Fallout4.ini", main),
            ("Fallout4Prefs.ini", "[Test]\nfVolume=2\n"),
            ("data/Mod.ini", "[Test]\niCount=3\n"),
        ]);
        settings.files.add_plugins(&folder.0.join("data"), "*Mod.esp\n").unwrap();
        let mut group = settings.watch::<Group>();
        settings.declare(Source::Ini, "sLanguage:General", Value::Text("en".into()));
        settings.declare(Source::Ini, "sText:LANGUAGE", Value::Text("one".into()));
        assert_eq!((group.settings.count, group.settings.volume), (3, 2.0));
        assert_eq!(settings.get("sText:LANGUAGE"), Some(&Value::Text("eins".into())));

        settings.set("fSpeed:Test", Value::Float(4.0)).unwrap();
        fs::write(folder.0.join("Fallout4.ini"), main.replace("uSize=1", "uSize=5").replace("eins", "zwei")).unwrap();
        fs::write(folder.0.join("Fallout4Prefs.ini"), "").unwrap();
        settings.refresh().unwrap();
        assert!(settings.update(&mut group));
        let Group { count, size, speed, volume, .. } = group.settings;
        // The plugin does not count, and what is in no file, or not in the right one, stays as it is.
        assert_eq!((count, size, speed, volume), (1, 5, 4.0, 2.0));
        assert_eq!(settings.get("sText:LANGUAGE"), Some(&Value::Text("zwei".into())));
    }

    #[test]
    fn changes_are_written_into_the_right_file() {
        let (folder, mut settings) = current(&[
            ("Fallout4.ini", "; mine\n[Test]\niCount=1\n"),
            ("Fallout4Custom.ini", "[Test]\nuSize=1\n"),
            ("data/Mod.ini", "[Test]\nbOn=1\n"),
        ]);
        settings.files.add_plugins(&folder.0.join("data"), "*Mod.esp\n").unwrap();
        settings.group::<Group>();
        settings.declare(Source::Ini, "rColor:Test", Value::Color([1, 2, 3, 255]));
        let file = |name| fs::read_to_string(folder.0.join(name)).unwrap_or_default();
        settings.save().unwrap();
        // Nothing has changed, but preferences are always written.
        assert_eq!(file("Fallout4.ini"), "; mine\n[Test]\niCount=1\n");
        assert_eq!(file("Fallout4Prefs.ini"), "[Test]\r\nfVolume=0.5000\r\n");

        for (name, text) in [("iCount", "2"), ("uSize", "3"), ("bOn", "0"), ("rColor", "ff0001"), ("fVolume", "0.25")] {
            settings.console_set(&format!("{name}:Test"), text);
        }
        settings.save().unwrap();
        assert_eq!(file("Fallout4.ini"), "; mine\n[Test]\niCount=2\nbOn=0\nrColor=255,0,1\n");
        assert_eq!(file("Fallout4Custom.ini"), "[Test]\nuSize=3\n");
        assert_eq!(file("data/Mod.ini"), "[Test]\nbOn=1\n");
        assert_eq!(file("Fallout4Prefs.ini"), "[Test]\r\nfVolume=0.2500\r\n");

        let mut again = CurrentSettings::new(SettingsFiles::read(&folder.0).unwrap());
        let group: Group = again.group();
        assert_eq!((group.count, group.size, group.on, group.volume), (2, 3, false, 0.25));
    }
}
