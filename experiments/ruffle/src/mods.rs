//! Finds the menus of mods, and makes them readable for both players.

use std::{env, fs, path::PathBuf, sync::Arc};

use f4_oracle::scaleform::Files;
use tempfile::TempDir;

use crate::additions::with_injector;

/// The archives of the game with movies.
pub const GAME: [&str; 4] =
    ["Fallout4 - Interface.ba2", "DLCRobot - Main.ba2", "DLCCoast - Main.ba2", "DLCNukaWorld - Main.ba2"];

const HUD: &str = "HUDMenu.swf";

/// The files of the game and of two mods with menus.
pub struct Mods {
    /// Those of the mods count before those of the game.
    pub files: Arc<Files>,
    /// What is not in an archive.
    _loose: TempDir,
}

impl Mods {
    /// Reads the mods from the folder that `F4_MODS` names, or else from `private/f4-private/mods`. The HUD is changed so
    /// that it loads HUDFramework.
    ///
    /// # Panics
    ///
    /// If they are not there.
    pub fn open() -> Self {
        let hud = Files::open(&GAME[..1]).read(&format!(r"Interface\{HUD}")).expect("the game has a HUD");
        Self::with(&[(HUD, &with_injector(&hud).expect("the HUD can be changed"))])
    }

    /// The same with the HUD as the game has it.
    ///
    /// # Panics
    ///
    /// If the mods are not there.
    pub fn without_injector() -> Self {
        Self::with(&[])
    }

    fn with(files: &[(&str, &[u8])]) -> Self {
        let folder = env::var_os("F4_MODS").map_or_else(
            || PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../private/f4-private/mods")),
            PathBuf::from,
        );
        let folder = folder.canonicalize().unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
        let framework = folder.join("hudframework/AS3/HUDFramework.swf");
        let framework = fs::read(&framework).unwrap_or_else(|error| panic!("{}: {error}", framework.display()));

        let loose = TempDir::new().expect("a folder can be made");
        fs::create_dir(loose.path().join("Interface")).expect("a folder can be made");
        for (name, contents) in files.iter().copied().chain([("HUDFramework.swf", &framework[..])]) {
            fs::write(loose.path().join("Interface").join(name), contents).expect("a file can be written");
        }
        let immersive = folder.join("ihud/Immersive HUD - Main.ba2");
        let immersive = immersive.to_str().expect("the folders have ordinary names");
        // A path that begins at the root takes the place of the folder in which archives are looked for.
        let archives: Vec<_> = [immersive].into_iter().chain(GAME).collect();
        Self { files: Files::with_loose(loose.path(), &archives), _loose: loose }
    }
}
