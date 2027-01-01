//! Settings in files: what `Fallout4.ini` and the files beside it say, and keeping what the player changes.
//!
//! A setting belongs to one of two kinds, which never mix, and neither mixes with the game settings of plugins:
//!
//! | [`Source`] | Files, of which the last one with the setting wins |
//! |---|---|
//! | `Ini` | `Fallout4.ini`, `Fallout4Custom.ini`, then the files of plugins, such as `Mod.ini` beside `Mod.esp` |
//! | `Preferences` | `Fallout4.ini`, then `Fallout4Prefs.ini` |
//!
//! So `Fallout4Custom.ini` cannot change a preference. The name of a setting ends in a colon and the name of its
//! section: `iSize W:Display` is the line `iSize W=` below `[Display]`. Without a colon, the section is `MAIN`.
//! The first letter of the name tells the type: `b`, `i`, `u`, `f`, `s` for text, `c` for a whole number of 8 bits,
//! and `r` and `a` for colors.
//!
//! The original has 14 pairs of settings with the same name. It reads only the one that it made first, so the other is
//! a constant and not for a group. `fMaxDistanceMoved:Pathfinding` is such a pair: 5, which files can change, and 50.

use std::{
    borrow::Cow,
    fs, io,
    path::{Path, PathBuf},
};

use f4_core::settings::{Settings, Source, Value};

use self::{folders::find_file, ini::IniFile};
use crate::files;

pub mod folders;
pub mod ini;
mod number;
#[cfg(test)]
mod temporary;

const MAIN: &str = "Fallout4.ini";
const CUSTOM: &str = "Fallout4Custom.ini";
const PREFERENCES: &str = "Fallout4Prefs.ini";

/// The file in the game's folder that `Fallout4.ini` begins as.
const DEFAULT: &str = "Fallout4_Default.ini";

/// The longest text that the game takes from a file. The rest is cut off.
const LONGEST_TEXT: usize = 1023;

/// Why a file with settings could not be used.
#[derive(Debug, thiserror::Error)]
#[error("{}: {source}", path.display())]
pub struct FileError {
    /// The file, or the folder for it.
    pub path: PathBuf,
    /// What the system said.
    pub source: io::Error,
}

type Result<T, E = FileError> = std::result::Result<T, E>;

/// A color of a setting: red, green, blue and how opaque it is.
pub type Color = [u8; 4];

/// What all files say about settings.
#[derive(Clone, Debug, Default)]
pub struct SettingsFiles {
    /// Where the files are, except for those of plugins.
    folder: PathBuf,
    main: IniFile,
    custom: IniFile,
    preferences: IniFile,
    plugins: Vec<IniFile>,
}

impl SettingsFiles {
    /// Reads the files in `folder`, which is [`Folders::documents`](folders::Folders::documents). Each of them may be
    /// missing: then the settings have their defaults.
    ///
    /// # Errors
    ///
    /// If a file is there and cannot be read.
    pub fn read(folder: impl Into<PathBuf>) -> Result<Self> {
        let folder = folder.into();
        Ok(Self {
            main: read_file(&folder, MAIN)?,
            custom: read_file(&folder, CUSTOM)?,
            preferences: read_file(&folder, PREFERENCES)?,
            plugins: Vec::new(),
            folder,
        })
    }

    /// Adds the files of plugins. `chosen` is the text of `Plugins.txt`, whose order decides which file wins, and not
    /// the order in which the plugins are loaded. Plugins that it does not turn on have no say, also if the game loads
    /// them anyway, as it does with the official add-ons.
    ///
    /// # Errors
    ///
    /// If a file is there and cannot be read.
    pub fn add_plugins(&mut self, data: &Path, chosen: &str) -> Result<()> {
        let mut added: Vec<&str> = Vec::new();
        for plugin in chosen.lines().filter_map(|line| line.strip_prefix('*')) {
            if added.iter().any(|name| name.eq_ignore_ascii_case(plugin)) {
                continue;
            }
            added.push(plugin);
            if let Some(name) = without_extension(plugin) {
                self.plugins.push(read_file(data, &format!("{name}.ini"))?);
            }
        }
        Ok(())
    }

    /// Changes the settings of a group to what the files say. Those of [`Source::Game`] stay as they are.
    pub fn apply(&self, group: &mut impl Settings) {
        group.visit(&mut |source, name, value| match value {
            Value::Bool(value) => *value = self.integer(source, name).map_or(*value, |number| number != 0),
            Value::Integer(value) => {
                let number = self.integer(source, name).unwrap_or(*value);
                *value = if name.starts_with('c') { i32::from(number as i8) } else { number };
            }
            Value::Unsigned(value) => *value = self.integer(source, name).map_or(*value, i32::cast_unsigned),
            Value::Float(value) => *value = self.float(source, name, *value),
        });
    }

    /// A group of settings with the values of the files, or the defaults where no file gives any.
    pub fn group<T: Settings>(&self) -> T {
        let mut group = T::default();
        self.apply(&mut group);
        group
    }

    /// The text of a setting, or `default` if no file has it.
    pub fn text(&self, source: Source, name: &str, default: &str) -> String {
        let (name, section) = split(name);
        let mut language = Cow::Borrowed("en");
        let mut text = default.to_owned();
        for file in self.files(source) {
            language = file.get("General", "sLanguage").unwrap_or(language);
            // The texts of one section are in the section of the player's language.
            let section = if section == "LANGUAGE" { &language } else { section };
            // Blanks that end a text are lost when the next file does not have it.
            text = file.get(section, name).map_or_else(|| text.trim_end_matches(' ').to_owned(), Cow::into_owned);
        }
        text.chars().take(LONGEST_TEXT).collect()
    }

    /// The color of a setting, or `default` if no file has it. In files, it is three or four numbers with commas
    /// between them, as `r` and `a` at the start of the name tell. Colors of three numbers are opaque.
    pub fn color(&self, source: Source, name: &str, default: Color) -> Color {
        let parse = |text: &str| {
            if name.starts_with('a') {
                number::bytes(text)
            } else {
                number::bytes(text).map(|[red, green, blue]| [red, green, blue, 0xff])
            }
        };
        self.texts(source, name).filter_map(|text| parse(&text?)).last().unwrap_or(default)
    }

    /// Where the game finds its files: the section `Archive`, and the language.
    pub fn archives(&self) -> files::Settings {
        let default = files::Settings::default();
        let text = |name: &str, default: &str| self.text(Source::Ini, name, default);
        let [start, first, second, textures, last] = &default.archives;
        let loose = self.integer(Source::Ini, "bInvalidateOlderFiles:Archive");
        files::Settings {
            archives: [
                text("sResourceStartUpArchiveList:Archive", start),
                text("sResourceArchiveList:Archive", first),
                text("sResourceArchiveList2:Archive", second),
                text("sResourceIndexFileList:Archive", textures),
                text("sResourceArchive2List:Archive", last),
            ],
            prefer_loose: loose.map_or(default.prefer_loose, |number| number != 0),
            folders: text("sResourcePrefixList:Archive", &default.folders),
            always_loose: text("sResourceDataDirsFinal:Archive", &default.always_loose),
            language: text("sLanguage:General", &default.language),
            other_language: text("sDLCDefaultVoiceSuffix:Archive", &default.other_language),
        }
    }

    /// Writes the preferences of a group into `Fallout4Prefs.ini`, and the file itself if there is none. The game does
    /// so when the player leaves the menu of settings, and when it ends.
    ///
    /// Settings of other sources are left out. Lines stay as they are if they already give the value, or if they are
    /// for something else, also if another program has changed them in the meantime.
    ///
    /// # Errors
    ///
    /// If the file cannot be read or written, for example because the player has protected it.
    pub fn save(&mut self, mut group: impl Settings) -> Result<()> {
        let before = read_file(&self.folder, PREFERENCES)?;
        let mut file = before.clone();
        group.visit(&mut |source, name, value| {
            if source == Source::Preferences {
                store(&mut file, name, &value);
            }
        });
        if file != before {
            write_file(&self.folder, PREFERENCES, &file)?;
        }
        self.preferences = file;
        Ok(())
    }

    /// The files for settings of this source, of which the last one wins.
    fn files(&self, source: Source) -> impl Iterator<Item = &IniFile> {
        let (shared, plugins) = match source {
            Source::Game => (None, &[][..]),
            Source::Ini => (Some([&self.main, &self.custom]), &self.plugins[..]),
            Source::Preferences => (Some([&self.main, &self.preferences]), &[][..]),
        };
        shared.into_iter().flatten().chain(plugins)
    }

    /// What each file says about a setting.
    fn texts(&self, source: Source, name: &str) -> impl Iterator<Item = Option<Cow<'_, str>>> {
        let (name, section) = split(name);
        self.files(source).map(move |file| file.get(section, name))
    }

    /// A name with nothing behind it does not count, but any other text does: it is 0.
    fn integer(&self, source: Source, name: &str) -> Option<i32> {
        let texts = self.texts(source, name).flatten();
        texts.filter(|text| !text.is_empty()).last().map(|text| number::integer(&text))
    }

    /// What is no number does not count. With each file that does not have the setting, it loses decimals.
    fn float(&self, source: Source, name: &str, default: f32) -> f32 {
        self.texts(source, name).fold(default, |number, text| match text {
            Some(text) => number::float(&text).unwrap_or(number),
            None => number::with_six_decimals(number),
        })
    }
}

/// Puts the value of a setting into a file, unless the file already gives this value.
fn store(file: &mut IniFile, name: &str, value: &Value<'_>) {
    let (name, section) = split(name);
    let old = file.get(section, name);
    let old = old.as_deref().filter(|text| !text.is_empty());
    let (is_same, text) = match value {
        Value::Bool(value) => {
            (old.is_some_and(|old| (number::integer(old) != 0) == **value), u8::from(**value).to_string())
        }
        Value::Integer(value) => (old.is_some_and(|old| number::integer(old) == **value), value.to_string()),
        Value::Unsigned(value) => {
            (old.is_some_and(|old| number::integer(old).cast_unsigned() == **value), value.to_string())
        }
        Value::Float(value) => (old.and_then(number::float) == Some(**value), format!("{value:.4}")),
    };
    if !is_same {
        file.set(section, name, &text);
    }
}

/// The name of a setting in its section, and the name of the section.
fn split(name: &str) -> (&str, &str) {
    name.split_once(':').unwrap_or((name, "MAIN"))
}

/// The name of a plugin up to the first `.esp` in it, or else `.esl`, or else `.esm`.
fn without_extension(plugin: &str) -> Option<&str> {
    let lower = plugin.to_ascii_lowercase();
    let end = [".esp", ".esl", ".esm"].iter().find_map(|extension| lower.find(extension))?;
    Some(&plugin[..end])
}

/// Makes `folder` and its `Fallout4.ini` if they are missing. The file begins as a copy of `Fallout4_Default.ini`
/// in the game's folder. If that is missing as well, there is none, and all settings have their defaults.
///
/// # Errors
///
/// If something cannot be made or read.
pub fn prepare(game: &Path, folder: &Path) -> Result<()> {
    fs::create_dir_all(folder).map_err(about(folder))?;
    if find_file(folder, MAIN).is_none()
        && let Some(default) = find_file(game, DEFAULT)
    {
        fs::copy(&default, folder.join(MAIN)).map_err(about(&default))?;
    }
    Ok(())
}

/// A file without settings if there is none with this name.
fn read_file(folder: &Path, name: &str) -> Result<IniFile> {
    let Some(path) = find_file(folder, name) else { return Ok(IniFile::default()) };
    fs::read(&path).map(|data| IniFile::new(&data)).map_err(about(&path))
}

/// Writes a file so that either the old or the new one is there, whatever happens in between.
fn write_file(folder: &Path, name: &str, file: &IniFile) -> Result<()> {
    fs::create_dir_all(folder).map_err(about(folder))?;
    let path = find_file(folder, name).unwrap_or_else(|| folder.join(name));
    replace_file(&path, &file.to_bytes()).map_err(about(&path))
}

fn replace_file(path: &Path, data: &[u8]) -> io::Result<()> {
    // Links stay links: programs that manage mods use them.
    let path = if path.exists() { path.canonicalize()? } else { path.to_path_buf() };
    // A file can be replaced even if nobody may write into it. Players protect theirs so that the game keeps off.
    if path.metadata().is_ok_and(|file| file.permissions().readonly()) {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "the file is protected"));
    }
    let new = path.with_extension("ini.new");
    fs::write(&new, data)?;
    fs::rename(&new, &path)
}

/// Adds to an error which file it is about.
fn about(path: &Path) -> impl FnOnce(io::Error) -> FileError {
    |source| FileError { path: path.to_path_buf(), source }
}

#[cfg(test)]
mod tests {
    use super::temporary::Folder;
    use super::*;

    f4_core::settings::settings! {
        struct Group {
            /// A whole number.
            count: i32 = Ini("iCount:Test", 1),
            /// Never negative.
            size: u32 = Ini("uSize", 2),
            /// A small number.
            small: i32 = Ini("cSmall:Test", 3),
            /// On or off.
            on: bool = Ini("bOn:Test", true),
            /// Any number.
            speed: f32 = Ini("fSpeed:Test", 0.123_456_78),
            /// A preference.
            volume: f32 = Preferences("fVolume:Test", 0.5),
            /// Another one.
            quality: i32 = Preferences("iQuality:Test", 7),
            /// A third one.
            sharp: bool = Preferences("bSharp:Test", false),
            /// A value of plugins.
            reach: f32 = Game("fReach", 0.123_456_78),
        }
    }

    const ALL: &str = "[Test]\niCount=10\nfSpeed=10\nfVolume=10\nfReach=10\niQuality=10\n";

    fn read(files: &[(&str, &str)]) -> (Folder, SettingsFiles) {
        let files: Vec<_> = files.iter().map(|(name, text)| (*name, text.as_bytes())).collect();
        let folder = Folder::new(&files);
        let settings = SettingsFiles::read(&folder.0).unwrap();
        (folder, settings)
    }

    #[test]
    fn later_files_win() {
        let (folder, mut settings) = read(&[
            ("fallout4.INI", ALL),
            ("Fallout4Custom.ini", "[test]\niCount=20\nfVolume=20\n"),
            ("Fallout4Prefs.ini", "[Test]\niCount=30\niQuality=30\n"),
            ("data/a.esp.ini", "[Test]\niCount=70\n"),
            ("data/A.INI", "[Test]\niCount=40\nfVolume=40\n"),
            ("data/b.ini", "[Test]\niCount=50\n"),
            ("data/c.ini", "[Test]\niCount=60\nfSpeed=60\n"),
        ]);
        let group: Group = settings.group();
        assert_eq!((group.count, group.speed), (20, 10.0));
        assert_eq!((group.volume, group.quality), (10.0, 30));
        assert_eq!(group.reach, 0.123_456_78);

        settings
            .add_plugins(&folder.0.join("data"), "# *c.esp\n*b.ESL\n*a.esp.esp\nc.esm\n*B.esl\n*c\n*gone.esp")
            .unwrap();
        let group: Group = settings.group();
        assert_eq!((group.count, group.speed, group.volume), (40, 10.0, 10.0));
    }

    #[test]
    fn broken_values_are_zero_or_change_nothing() {
        let broken = "[Test]\niCount=x\nbOn=true\ncSmall=200\nfSpeed=x\n[MAIN]\nuSize=-1\n";
        let group: Group = read(&[("Fallout4.ini", ALL), ("Fallout4Custom.ini", broken)]).1.group();
        assert_eq!((group.count, group.size, group.small, group.on, group.speed), (0, u32::MAX, -56, false, 10.0));

        let empty = "[Test]\niCount=\nbOn=\ncSmall=\nfSpeed=\n";
        let group: Group = read(&[("Fallout4.ini", ALL), ("Fallout4Custom.ini", empty)]).1.group();
        assert_eq!((group.count, group.small, group.on, group.speed), (10, 3, true, 10.0));
    }

    #[test]
    fn floats_lose_decimals_in_files_without_them() {
        let group: Group = SettingsFiles::default().group();
        assert_eq!((group.speed, group.reach), (0.123_457, 0.123_456_78));
        let exact = "[Test]\nfSpeed=0.12345678\n";
        assert_eq!(read(&[("Fallout4.ini", exact)]).1.group::<Group>().speed, 0.123_457);
        assert_eq!(read(&[("Fallout4Custom.ini", exact)]).1.group::<Group>().speed, 0.123_456_78);
    }

    #[test]
    fn texts_and_colors() {
        let long = "x".repeat(2000);
        let main = format!(
            "[General]\nsLanguage=de\n[Menu]\nsLong={long}\nsEnd=\"a \"\nrText=1,2,3\naText=1,2,3,4\n[de]\nsHello=Hallo\n"
        );
        let (_folder, settings) = read(&[("Fallout4.ini", &main), ("Fallout4Custom.ini", "[Menu]\nrText=4,5\n")]);
        let text = |name: &str| settings.text(Source::Ini, name, "default ");
        assert_eq!(text("sHello:LANGUAGE"), "Hallo");
        assert_eq!(text("sLong:Menu").len(), 1023);
        assert_eq!(text("sEnd:Menu"), "a");
        assert_eq!(text("sGone:Menu"), "default");
        assert_eq!(settings.color(Source::Ini, "rText:Menu", [9; 4]), [1, 2, 3, 255]);
        assert_eq!(settings.color(Source::Ini, "aText:Menu", [9; 4]), [1, 2, 3, 4]);
        assert_eq!(settings.color(Source::Ini, "aGone:Menu", [9; 4]), [9; 4]);
        assert_eq!(settings.archives().language, "de");
        assert_eq!(settings.archives().archives, files::Settings::default().archives);
    }

    #[test]
    fn saves_preferences_only() {
        let before = "; mine\n[Test]\nfVolume=0.123456\nfSpeed=1\n; about it\n[Other]\nx=1\n";
        let (folder, mut settings) = read(&[("fallout4prefs.ini", before)]);
        let mut group: Group = settings.group();
        group.quality = -3;
        // Another program writes in between.
        let path = folder.0.join("fallout4prefs.ini");
        fs::write(&path, before.replace("x=1", "x=2")).unwrap();
        settings.save(group).unwrap();
        let after = before.replace("fSpeed=1\n", "fSpeed=1\niQuality=-3\nbSharp=0\n").replace("x=1", "x=2");
        assert_eq!(fs::read_to_string(&path).unwrap(), after);
        group.volume = 0.25;
        group.sharp = true;
        settings.save(group).unwrap();
        let after = after.replace("0.123456", "0.2500").replace("bSharp=0", "bSharp=1");
        assert_eq!(fs::read_to_string(&path).unwrap(), after);
        assert_eq!(settings.group::<Group>().volume, 0.25);
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn links_stay_links() {
        let (folder, mut settings) = read(&[("real/prefs", "[Test]\n"), ("player/x", "")]);
        settings.folder = folder.0.join("player");
        let link = settings.folder.join("Fallout4Prefs.ini");
        std::os::unix::fs::symlink("../real/prefs", &link).unwrap();
        settings.save(Group::default()).unwrap();
        assert!(link.is_symlink());
        assert!(fs::read_to_string(folder.0.join("real/prefs")).unwrap().contains("iQuality=7"));
    }

    #[test]
    fn protected_files_stay() {
        let (folder, mut settings) = read(&[("Fallout4Prefs.ini", "[Test]\n")]);
        let path = folder.0.join("Fallout4Prefs.ini");
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions).unwrap();
        let error = settings.save(Group::default()).unwrap_err();
        assert_eq!(error.source.kind(), io::ErrorKind::PermissionDenied);
        assert!(error.to_string().contains("Fallout4Prefs.ini"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "[Test]\n");
    }

    #[test]
    fn starts_without_files() {
        let folder = Folder::new(&[("game/fallout4_default.ini", ALL.as_bytes())]);
        let [game, player] = ["game", "My Games/Fallout4"].map(|name| folder.0.join(name));
        assert_eq!(SettingsFiles::read(&player).unwrap().group::<Group>().count, 1);
        prepare(&game, &player).unwrap();
        assert_eq!(SettingsFiles::read(&player).unwrap().group::<Group>().count, 10);
        fs::write(player.join("Fallout4.ini"), "").unwrap();
        prepare(&game, &player).unwrap();
        assert_eq!(fs::read(player.join("Fallout4.ini")).unwrap(), b"");

        let empty = folder.0.join("other");
        prepare(&player, &empty).unwrap();
        let mut settings = SettingsFiles::read(&empty).unwrap();
        settings.save(Group::default()).unwrap();
        let written = fs::read_to_string(empty.join("Fallout4Prefs.ini")).unwrap();
        assert_eq!(written, "[Test]\r\nfVolume=0.5000\r\niQuality=7\r\nbSharp=0\r\n");
    }
}
