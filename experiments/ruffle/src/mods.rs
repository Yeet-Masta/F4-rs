//! Finds the menus of mods, and makes them readable for both players.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

use f4_oracle::scaleform::Files;
use tempfile::TempDir;

use crate::additions::{widget, with_injector, with_trials};

/// The archives of the game with movies.
pub const GAME: [&str; 4] =
    ["Fallout4 - Interface.ba2", "DLCRobot - Main.ba2", "DLCCoast - Main.ba2", "DLCNukaWorld - Main.ba2"];

/// Where the game looks for movies.
const INTERFACE: &str = "Interface";
const HUD: &str = "HUDMenu.swf";
const FRAMEWORK: &str = "HUDFramework.swf";
/// The name of a movie of our own that HUDFramework can load.
pub const WIDGET: &str = "Widget.swf";
/// Where MCM, the menu of settings for mods, keeps them.
const SETTINGS: &str = "MCM/Settings";
/// What a text with two bytes for each letter begins with.
const UTF_16: u16 = 0xfeff;

/// The files of the game and of mods with menus.
pub struct Mods {
    /// Those of the mods count before those of the game.
    pub files: Arc<Files>,
    /// What is not in an archive.
    loose: TempDir,
}

/// How FallUI's HUD is set up.
#[derive(Clone, Copy, Debug, Default)]
pub struct FallUi<'a> {
    /// The name of a layout that comes with it, in place of its own.
    pub layout: Option<&'a str>,
    /// Whether HUDFramework is there as well.
    pub has_framework: bool,
}

impl Mods {
    /// HUDFramework, and a HUD of the game that is changed so that it loads it.
    ///
    /// # Panics
    ///
    /// If the mod is not there.
    pub fn framework() -> Self {
        let hud = Files::open(&GAME[..1]).read(&format!(r"{INTERFACE}\{HUD}")).expect("the game has a HUD");
        let mods = Self::framework_without_injector();
        mods.add(HUD, &with_injector(&hud).expect("the HUD can be changed"));
        mods
    }

    /// HUDFramework, and the HUD as the game has it.
    ///
    /// # Panics
    ///
    /// If the mod is not there.
    pub fn framework_without_injector() -> Self {
        let mods = Self::with(|_| Ok(()));
        mods.add_framework();
        mods
    }

    /// No mod, but `Trials.as` in the movie of the cursor.
    ///
    /// # Panics
    ///
    /// If the movie cannot be changed.
    pub fn trials() -> Self {
        const CURSOR: &str = "CursorMenu.swf";
        let cursor = Files::open(&GAME[..1]).read(&format!(r"{INTERFACE}\{CURSOR}")).expect("the game has a cursor");
        let mods = Self::with(|_| Ok(()));
        mods.add(CURSOR, &with_trials(&cursor).expect("the cursor can be changed"));
        mods
    }

    /// FallUI's HUD, which takes the place of three movies of the game.
    ///
    /// # Panics
    ///
    /// If the mod, its layout or HUDFramework is not there.
    pub fn fallui(setup: &FallUi) -> Self {
        let mods = Self::with(|loose| {
            let mod_folder = folder().join("fallui-hud");
            copy(&mod_folder, loose)?;
            copy(&mod_folder.join("Settings"), &loose.join(SETTINGS))
        });
        if setup.has_framework {
            mods.add_framework();
        }
        if let Some(name) = setup.layout {
            mods.choose_layout(name);
        }
        mods
    }

    /// Puts something into an empty folder whose files count before those of the game.
    fn with(fill: impl FnOnce(&Path) -> io::Result<()>) -> Self {
        let loose = TempDir::new().expect("a folder can be made");
        fill(loose.path()).unwrap_or_else(|error| panic!("the mod cannot be copied: {error}"));
        fs::create_dir_all(loose.path().join(INTERFACE)).expect("a folder can be made");
        Self { files: Files::with_loose(loose.path(), &GAME), loose }
    }

    /// Adds HUDFramework, and something for it to load.
    fn add_framework(&self) {
        self.add(FRAMEWORK, &framework());
        self.add(WIDGET, &widget().expect("the movie can be written"));
    }

    /// Adds a movie, or takes another one for it.
    fn add(&self, name: &str, movie: &[u8]) {
        fs::write(self.loose.path().join(INTERFACE).join(name), movie).expect("a file can be written");
    }

    /// Does what MCM does when somebody imports a layout: its places take those of the settings of the mod, and
    /// everything else there stays.
    fn choose_layout(&self, name: &str) {
        let layouts = self.loose.path().join(INTERFACE).join("FallUI HUD/Importable HUD Layouts");
        let layout = read_text(&layouts.join(format!("{name}.ini")));
        let settings = self.loose.path().join(SETTINGS).join("FallUIHUD.ini");
        let text = with_places(&read_text(&settings), &layout);
        let units = [UTF_16].into_iter().chain(text.encode_utf16());
        fs::write(settings, units.flat_map(u16::to_le_bytes).collect::<Vec<_>>()).expect("a file can be written");
    }
}

/// Settings with the section of places of a layout in place of their own.
fn with_places(settings: &str, layout: &str) -> String {
    const PLACES: &str = "[HUDConfig]";
    let parts = |text: &str| {
        let start = text.find(PLACES).unwrap_or_else(|| panic!("{PLACES} is missing"));
        let end = text[start + 1..].find("\n[").map_or(text.len(), |end| start + 1 + end + 1);
        [text[..start].to_owned(), format!("{}\r\n", text[start..end].trim_end()), text[end..].to_owned()]
    };
    let [before, _, after] = parts(settings);
    let [_, places, _] = parts(layout);
    [before, places, after].concat()
}

/// The folder that `F4_MODS` names, or else `private/f4-private/mods`.
fn folder() -> PathBuf {
    let folder = env::var_os("F4_MODS").map_or_else(
        || PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../private/f4-private/mods")),
        PathBuf::from,
    );
    folder.canonicalize().unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
}

fn framework() -> Vec<u8> {
    let path = folder().join("hudframework/AS3").join(FRAMEWORK);
    fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// Text with two bytes for each letter, as MCM writes it, or with one.
fn read_text(path: &Path) -> String {
    let contents = fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let units: Vec<_> = contents.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    match &units[..] {
        [UTF_16, letters @ ..] => String::from_utf16_lossy(letters),
        _ => String::from_utf8_lossy(&contents).into_owned(),
    }
}

/// Copies what is in a folder into another one.
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layout_changes_only_the_places() {
        let settings = "; a\r\n[FallUIHUD]\r\nbA=1\r\n[HUDConfig]\r\nsB=x\r\nsC=y\r\n\r\n[Editor]\r\nbD=0\r\n";
        let layout = "[ExportInfo]\r\nsB=never\r\n[HUDConfig]\r\nsB=z\r\n";
        let expected = "; a\r\n[FallUIHUD]\r\nbA=1\r\n[HUDConfig]\r\nsB=z\r\n[Editor]\r\nbD=0\r\n";
        assert_eq!(with_places(settings, layout), expected);
    }
}
