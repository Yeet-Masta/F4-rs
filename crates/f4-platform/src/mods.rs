//! What mods have on the disk: the file that says which plugins are turned on, and which files belong to a mod.
//!
//! [`ModFolder`] is all of it for a copy of the game. Only [`ModFolder::delete`] deletes files of mods.

mod folder;

pub use self::folder::{DeleteError, Lack, ModFolder, PluginFile};

use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

use encoding_rs::WINDOWS_1252;
use f4_formats::reader::{Reader, text};

use crate::files::{find, without_extension};

/// The file that says which plugins are turned on.
const PLUGINS: &str = "Plugins.txt";

/// Reads `Plugins.txt` from the folder where the game keeps it. Without the file, the text is empty.
///
/// # Errors
///
/// If the file is there and cannot be read.
pub fn read_plugins_file(folder: &Path) -> io::Result<String> {
    find(folder, PLUGINS).map_or_else(|| Ok(String::new()), |path| Ok(text(&fs::read(path)?).into_owned()))
}

/// Writes `Plugins.txt` into the folder where the game keeps it, or deletes it if there is no text.
///
/// The file has the encoding of western Windows, or UTF-8 if it has names with other letters.
///
/// # Errors
///
/// If the folder cannot be written to. The old file is then still there, or the new one beside it as
/// `Plugins.txt.new`.
pub fn write_plugins_file(folder: &Path, contents: Option<&str>) -> io::Result<()> {
    let new = contents.map(|contents| {
        let western = WINDOWS_1252.encode(contents).0;
        let bytes = if text(&western) == contents { &*western } else { contents.as_bytes() };
        let path = folder.join("Plugins.txt.new");
        fs::write(&path, bytes).map(|()| path)
    });
    let new = new.transpose()?;
    let old = find(folder, PLUGINS);
    if let Some(old) = &old {
        // Windows would not replace a file that is marked as read-only.
        fs::remove_file(old)?;
    }
    new.map_or(Ok(()), |new| fs::rename(new, old.unwrap_or_else(|| folder.join(PLUGINS))))
}

/// The list of the files that belong to a mod which the original has downloaded. It is in `Mods/<id>-<version>.manifest`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    /// The paths of the files, such as `Data/Mod.esp`. They begin in the folder of the game.
    pub files: Vec<String>,
}

impl Manifest {
    /// Reads a manifest: paths, each with its length in front. As in the original, a path that is cut off is left out.
    pub fn read(data: &[u8]) -> Self {
        let mut reader = Reader::new(data);
        let mut files = Vec::new();
        while let Ok(length) = reader.read::<u16>()
            && let Ok(path) = reader.bytes(length.into())
        {
            files.push(text(path).into_owned());
        }
        Self { files }
    }

    /// The names of the plugins among the files.
    pub fn plugins(&self) -> impl Iterator<Item = &str> {
        self.files.iter().filter_map(|path| {
            let (_, name) = path.rsplit_once('/').or_else(|| path.rsplit_once('\\'))?;
            let (_, extension) = path.rsplit_once('.')?;
            ["esm", "esp", "esl"].iter().any(|plugin| plugin.eq_ignore_ascii_case(extension)).then_some(name)
        })
    }
}

/// The files to delete if somebody wants to get rid of the mod that a plugin belongs to.
///
/// `game` is the folder of the game. `manifests` is the folder in it with the manifests, which the setting
/// `sModsDownloadDirectory` names. If one of them has the plugin, these are all files that it lists, and the manifest
/// at the end. Otherwise they are the plugin and its two archives. Files that are not there are left out.
///
/// # Errors
///
/// If a manifest is there and cannot be read.
pub fn files_of_mod(game: &Path, manifests: &str, plugin: &str) -> io::Result<Vec<PathBuf>> {
    let is_file = |path: &PathBuf| path.is_file();
    let Some((manifest, place)) = manifest_with(game, manifests, plugin)? else {
        let name = without_extension(plugin);
        let files = [plugin, &format!("{name} - Main.ba2"), &format!("{name} - Textures.ba2")]
            .map(|file| find(game, &format!("Data/{file}")).filter(is_file));
        return Ok(files.into_iter().flatten().collect());
    };
    let mut seen = HashSet::new();
    let files = manifest.files.iter().filter_map(|path| find(game, path)).filter(is_file);
    Ok(files.chain([place]).filter(|path| seen.insert(path.clone())).collect())
}

/// The first manifest that has this plugin, and where it is.
fn manifest_with(game: &Path, manifests: &str, plugin: &str) -> io::Result<Option<(Manifest, PathBuf)>> {
    for path in manifests_in(game, manifests)? {
        let manifest = Manifest::read(&fs::read(&path)?);
        if manifest.plugins().any(|name| name.eq_ignore_ascii_case(plugin)) {
            return Ok(Some((manifest, path)));
        }
    }
    Ok(None)
}

/// Where the manifests are, in the order in which they count.
fn manifests_in(game: &Path, manifests: &str) -> io::Result<Vec<PathBuf>> {
    let Some(folder) = find(game, manifests).filter(|folder| folder.is_dir()) else { return Ok(Vec::new()) };
    let mut paths = fs::read_dir(folder)?.map(|entry| Ok(entry?.path())).collect::<io::Result<Vec<_>>>()?;
    paths.retain(|path| path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("manifest")));
    // Windows gives them in this order.
    paths.sort_by_key(|path| path.file_name().map(std::ffi::OsStr::to_ascii_uppercase));
    paths.retain(|path| path.is_file());
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use super::{Manifest, files_of_mod, read_plugins_file, write_plugins_file};
    use crate::files::tests::Folder;

    /// The names of all files in a folder.
    fn names(folder: &Folder) -> Vec<String> {
        let mut names: Vec<_> =
            fs::read_dir(&folder.0).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    #[test]
    fn the_file_keeps_its_bytes() {
        // The letter is an e with an accent in the encoding of western Windows.
        let bytes = b"# text\n*Caf\xe9.esp\nb.esp\n";
        let folder = Folder::new("plugins-bytes", &[("plugins.TXT", bytes), ("loadorder.txt", b"")]);
        let text = read_plugins_file(&folder.0).unwrap();
        assert_eq!(text, "# text\n*Café.esp\nb.esp\n");
        write_plugins_file(&folder.0, Some(&text)).unwrap();
        assert_eq!(names(&folder), ["loadorder.txt", "plugins.TXT"]);
        assert_eq!(fs::read(folder.0.join("plugins.TXT")).unwrap(), bytes);

        for text in ["*Мод.esp\n", "*Мод é.esp\n", "*Ã©.esp\n"] {
            write_plugins_file(&folder.0, Some(text)).unwrap();
            assert_eq!(read_plugins_file(&folder.0).unwrap(), text);
        }
    }

    #[test]
    fn without_mods_the_file_is_deleted() {
        let folder = Folder::new("plugins-none", &[("other", b"")]);
        assert_eq!(read_plugins_file(&folder.0).unwrap(), "");
        write_plugins_file(&folder.0, None).unwrap();
        write_plugins_file(&folder.0, Some("*a.esp\n")).unwrap();
        assert_eq!(names(&folder), ["Plugins.txt", "other"]);
        let mut read_only = fs::metadata(folder.0.join("Plugins.txt")).unwrap().permissions();
        read_only.set_readonly(true);
        fs::set_permissions(folder.0.join("Plugins.txt"), read_only).unwrap();
        write_plugins_file(&folder.0, Some("b.esp\n")).unwrap();
        assert_eq!(read_plugins_file(&folder.0).unwrap(), "b.esp\n");
        write_plugins_file(&folder.0, None).unwrap();
        assert_eq!(names(&folder), ["other"]);
        assert!(write_plugins_file(&folder.0.join("gone"), Some("")).is_err());
    }

    #[test]
    fn manifests_have_lengths_in_front_of_paths() {
        let data = b"\x0a\0Data/a.esp\0\0\x0e\0Data\\sub\\B.ESM\x0a\0Data/a.ba2\x05\0c.esl\x0e\0Data/sub\\d.esl\x0a\0Data/e.es";
        let manifest = Manifest::read(data);
        assert_eq!(manifest.files, ["Data/a.esp", "", "Data\\sub\\B.ESM", "Data/a.ba2", "c.esl", "Data/sub\\d.esl"]);
        // For the original, a plugin outside of any folder is none, and `\` counts only in a path without `/`.
        assert_eq!(manifest.plugins().collect::<Vec<_>>(), ["a.esp", "B.ESM", "sub\\d.esl"]);
        assert_eq!(Manifest::read(b"\x01"), Manifest::default());
    }

    #[test]
    fn a_mod_has_the_files_of_its_manifest() {
        let manifest =
            b"\x0a\0Data/A.esp\x10\0data\\Tex\\One.dds\x0a\0Data/a.esp\x0d\0Data/gone.nif\x09\0../secret\x08\0Data/Tex";
        let folder = Folder::new(
            "manifest",
            &[
                ("secret", b""),
                ("game/Data/a.esp", b""),
                ("game/Data/A - Main.ba2", b""),
                ("game/Data/Tex/one.dds", b""),
                ("game/Data/b.esp", b""),
                ("game/Data/B - main.ba2", b""),
                ("game/Data/b - Textures.ba2", b""),
                ("game/Data/b - Voices_en.ba2", b""),
                ("game/Mods/1-1.manifest", b"\x0a\0Data/c.esp"),
                ("game/Mods/2-7.Manifest", manifest),
                ("game/Mods/3-1.manifest", b"\x0a\0Data/a.esp"),
                ("game/Mods/b.txt", b"\x0a\0Data/b.esp"),
            ],
        );
        let game = folder.0.join("game");
        let files = |manifests, plugin| {
            let files = files_of_mod(&game, manifests, plugin).unwrap();
            files.iter().map(|path| path.strip_prefix(&game).unwrap().to_owned()).collect::<Vec<PathBuf>>()
        };
        let paths = |paths: &[&str]| paths.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(files("mods", "A.ESP"), paths(&["Data/a.esp", "Data/Tex/one.dds", "Mods/2-7.Manifest"]));
        let without = paths(&["Data/b.esp", "Data/B - main.ba2", "Data/b - Textures.ba2"]);
        assert_eq!(files("Mods", "b.esp"), without);
        assert_eq!(files("gone", "b.esp"), without);
        assert_eq!(files("Mods", "gone.esp"), paths(&[]));
        assert!(names(&folder).contains(&"secret".to_owned()));
    }
}
