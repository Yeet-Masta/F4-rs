//! Finds the menus of mods, and makes them readable for both players.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

use f4_formats::archive::PathHash;
use f4_oracle::scaleform::Files;
use tempfile::TempDir;

use crate::additions::with_injector;

/// The archives of the game with movies.
pub const GAME: [&str; 4] =
    ["Fallout4 - Interface.ba2", "DLCRobot - Main.ba2", "DLCCoast - Main.ba2", "DLCNukaWorld - Main.ba2"];

const HUD: &str = r"Interface\HUDMenu.swf";

/// The files of the game and of two mods with menus.
pub struct Mods {
    /// Those of the mods count before those of the game.
    pub files: Arc<Files>,
    /// Holds what is a loose file for the game, as archives are all that [`Files`] reads.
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
        let hud = Files::open(&GAME[..1]).read(HUD).expect("the game has a HUD");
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
        let archive = loose.path().join("loose.ba2");
        let files: Vec<_> = files.iter().copied().chain([(r"Interface\HUDFramework.swf", &framework[..])]).collect();
        write_archive(&archive, &files).expect("the archive can be written");
        let immersive = folder.join("ihud/Immersive HUD - Main.ba2");
        let paths = [archive, immersive];
        // A path that begins at the root takes the place of the folder in which archives are looked for.
        let paths = paths.iter().map(|path| path.to_str().expect("the folders have ordinary names"));
        Self { files: Files::open(&paths.chain(GAME).collect::<Vec<_>>()), _loose: loose }
    }
}

/// Writes an archive of the kind for general files, without compression.
///
/// # Errors
///
/// If the file cannot be written.
fn write_archive(path: &Path, files: &[(&str, &[u8])]) -> io::Result<()> {
    const HEADER: usize = 24;
    const ENTRY: usize = 36;
    /// How much of an entry comes before the part that says where the file is.
    const START: u16 = 16;
    /// At the end of each entry.
    const GUARD: u32 = 0xbaad_f00d;

    let size = |length: usize| u32::try_from(length).expect("movies are small");
    let mut position = (HEADER + ENTRY * files.len()) as u64;
    let names_at = position + files.iter().map(|(_, contents)| contents.len() as u64).sum::<u64>();
    let mut archive = b"BTDX\x01\0\0\0GNRL".to_vec();
    archive.extend(size(files.len()).to_le_bytes());
    archive.extend(names_at.to_le_bytes());
    for (name, contents) in files {
        let hash = PathHash::new(name);
        archive.extend([hash.file, hash.extension, hash.folder].map(u32::to_le_bytes).as_flattened());
        archive.extend([0, 1]);
        archive.extend(START.to_le_bytes());
        archive.extend(position.to_le_bytes());
        // Nothing is compressed.
        archive.extend(0_u32.to_le_bytes());
        archive.extend(size(contents.len()).to_le_bytes());
        archive.extend(GUARD.to_le_bytes());
        position += contents.len() as u64;
    }
    for (_, contents) in files {
        archive.extend(*contents);
    }
    for (name, _) in files {
        archive.extend(u16::try_from(name.len()).expect("names are short").to_le_bytes());
        archive.extend(name.as_bytes());
    }
    fs::write(path, archive)
}

#[cfg(test)]
mod tests {
    use f4_formats::archive::Archive;

    use super::*;

    #[test]
    fn a_written_archive_can_be_read() {
        let folder = TempDir::new().unwrap();
        let path = folder.path().join("loose.ba2");
        write_archive(&path, &[(r"Interface\One.swf", b"first"), (r"Interface\Two.swf", b"and second")]).unwrap();
        let archive = Archive::open(&path).unwrap();
        for (name, contents) in [("interface/one.SWF", &b"first"[..]), (r"Interface\Two.swf", b"and second")] {
            let entry = archive.find(name).unwrap();
            assert_eq!(archive.read(entry).unwrap(), contents, "{name}");
        }
    }
}
