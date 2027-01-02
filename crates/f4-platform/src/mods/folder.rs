//! The mods in the folder of a game.

use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    time::SystemTime,
};

use f4_formats::plugin::{self, Header};

use super::{Manifest, files_of_mod, manifests_in, read_plugins_file, write_plugins_file};
use crate::files::{find_file, find_folder, read_creations, without_extension};

/// The archives that go with a plugin by their names.
const ARCHIVES: [&str; 2] = ["Main", "Textures"];

/// Where a copy of the game has its mods.
#[derive(Clone, Debug)]
pub struct ModFolder {
    /// The folder of the game, with `Data` in it.
    pub game: PathBuf,
    /// The folder with `Plugins.txt`.
    pub chosen: PathBuf,
    /// The folder in that of the game with the manifests: the setting `sModsDownloadDirectory`.
    pub manifests: String,
    /// The language of texts: the setting `sLanguage`.
    pub language: String,
}

/// A plugin in the folder `Data`.
#[derive(Clone, Debug)]
pub struct PluginFile {
    /// Its file name.
    pub name: String,
    /// When it was changed last.
    pub written: SystemTime,
    /// How many bytes it has, together with its two archives and its settings.
    pub size: u64,
    /// What it says about itself, or why it cannot be read.
    pub header: Result<Header, String>,
    /// The archives that it should have and does not, as far as one can tell.
    pub lacks: Vec<Lack>,
}

/// An archive that a plugin cannot use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lack {
    /// The manifest of its mod lists this archive, and it is not there.
    Missing(String),
    /// The texts of the plugin are in files of their own. Those are not there, and neither is this archive, in which they
    /// could be.
    Texts(String),
    /// It is there, but it is no archive, or only the beginning of one.
    Broken(String),
}

/// A file that could not be deleted.
#[derive(Debug, thiserror::Error)]
#[error("{}: {error}", path.display())]
pub struct DeleteError {
    /// Where it is.
    pub path: PathBuf,
    /// Why.
    #[source]
    pub error: io::Error,
}

impl ModFolder {
    /// All plugins in `Data`, also those of the game itself. One that cannot be read is there, too.
    ///
    /// # Errors
    ///
    /// If the folder is not there, or it or a manifest cannot be read.
    pub fn plugins(&self) -> io::Result<Vec<PluginFile>> {
        let data = find_folder(&self.game, "Data").ok_or(io::ErrorKind::NotFound)?;
        let manifests = self.read_manifests()?;
        let mut plugins = Vec::new();
        for entry in fs::read_dir(&data)? {
            let path = entry?.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else { continue };
            let extension = path.extension().unwrap_or_default();
            if !["esm", "esp", "esl"].iter().any(|plugin| extension.eq_ignore_ascii_case(plugin)) || !path.is_file() {
                continue;
            }
            plugins.push(self.look_at(name, &path, &data, &manifests));
        }
        // Folders have no order on Linux. Windows gives files by their names.
        plugins.sort_by_cached_key(|plugin| (plugin.name.to_ascii_uppercase(), plugin.name.clone()));
        Ok(plugins)
    }

    fn look_at(&self, name: &str, path: &Path, data: &Path, manifests: &[Manifest]) -> PluginFile {
        let header = read_header(path);
        let written = path.metadata().and_then(|about| about.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
        let base = without_extension(name);
        let others = ARCHIVES.map(|kind| archive(base, kind)).into_iter().chain([format!("{base}.ini")]);
        let others = others.filter_map(|name| find_file(data, &name));
        let size = [path.to_owned()].into_iter().chain(others).filter_map(|path| path.metadata().ok());
        let size = size.map(|about| about.len()).sum();
        let lacks = self.lacks(name, header.as_ref().is_ok_and(|header| header.localized), data, manifests);
        PluginFile { name: name.to_owned(), written, size, header, lacks }
    }

    /// Which archives a plugin should have and does not.
    fn lacks(&self, plugin: &str, is_localized: bool, data: &Path, manifests: &[Manifest]) -> Vec<Lack> {
        let base = without_extension(plugin);
        let of_plugin = ARCHIVES.map(|kind| archive(base, kind));
        let mut lacks = Vec::new();
        for name in &of_plugin {
            if find_file(data, name).is_some_and(|path| !is_whole_archive(&path)) {
                lacks.push(Lack::Broken(name.clone()));
            }
        }
        let has_plugin = |manifest: &&Manifest| manifest.plugins().any(|name| name.eq_ignore_ascii_case(plugin));
        let listed = manifests.iter().find(has_plugin).map_or(&[][..], |manifest| &manifest.files);
        for path in listed {
            let is_archive = Path::new(path).extension().is_some_and(|extension| extension.eq_ignore_ascii_case("ba2"));
            if is_archive && find_file(&self.game, path).is_none() {
                let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
                lacks.push(Lack::Missing(name.to_owned()));
            }
        }
        let [main, _] = of_plugin;
        let has_texts = || {
            let text = |language: &str| find_file(data, &format!("Strings/{base}_{language}.strings"));
            text(&self.language).or_else(|| text("en")).is_some()
        };
        let is_known = lacks.contains(&Lack::Missing(main.clone()));
        if is_localized && !is_known && find_file(data, &main).is_none() && !has_texts() {
            lacks.push(Lack::Texts(main));
        }
        lacks
    }

    fn read_manifests(&self) -> io::Result<Vec<Manifest>> {
        let paths = manifests_in(&self.game, &self.manifests)?;
        paths.into_iter().map(|path| Ok(Manifest::read(&fs::read(path)?))).collect()
    }

    /// What `Plugins.txt` says. Without the file, it is empty.
    ///
    /// # Errors
    ///
    /// If the file is there and cannot be read.
    pub fn chosen(&self) -> io::Result<String> {
        read_plugins_file(&self.chosen)
    }

    /// Writes `Plugins.txt`, or deletes it if there is no text.
    ///
    /// # Errors
    ///
    /// As [`write_plugins_file`].
    pub fn choose(&self, text: Option<&str>) -> io::Result<()> {
        write_plugins_file(&self.chosen, text)
    }

    /// The plugins that `Fallout4.ccc` lists, in small letters.
    ///
    /// # Errors
    ///
    /// If the list is there and cannot be read.
    pub fn creations(&self) -> io::Result<Vec<String>> {
        read_creations(&self.game)
    }

    /// The files that are deleted with a plugin, as by [`files_of_mod`].
    ///
    /// Only those are among them that lie in `Data`, also after all links to folders are followed, and the manifest
    /// itself. Plugins in `spared` stay with all that is named after them, whatever a manifest says.
    ///
    /// # Errors
    ///
    /// If a manifest cannot be read.
    pub fn files_to_delete(&self, plugin: &str, spared: &[&str]) -> io::Result<Vec<PathBuf>> {
        let mut files = files_of_mod(&self.game, &self.manifests, plugin)?;
        files.retain(|path| self.may_delete(path) && !is_of_any(path, spared));
        Ok(files)
    }

    /// Whether a file lies where files of mods may be deleted.
    ///
    /// A link to a file counts by its own place, as deleting it leaves alone what it leads to.
    fn may_delete(&self, path: &Path) -> bool {
        let Some(folder) = path.parent().and_then(|folder| folder.canonicalize().ok()) else { return false };
        let is_in = |place: Option<PathBuf>| {
            place.and_then(|place| place.canonicalize().ok()).is_some_and(|place| folder.starts_with(place))
        };
        let is_manifest = path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("manifest"));
        // The folder with the manifests has nothing else that anybody wants deleted.
        is_in(find_folder(&self.game, "Data")) || is_manifest && is_in(self.own_manifests())
    }

    /// The folder with the manifests, unless it is a link that leads out of the game's folder.
    fn own_manifests(&self) -> Option<PathBuf> {
        let folder = find_folder(&self.game, &self.manifests)?;
        let game = self.game.canonicalize().ok()?;
        folder.canonicalize().ok()?.starts_with(game).then_some(folder)
    }

    /// Deletes these files. Nothing else in the game does that to files of the player's mods, so ask before.
    ///
    /// Files that are gone already are no error. Empty folders stay, as in the original.
    ///
    /// # Errors
    ///
    /// The files that are still there. All others are deleted. A file outside of `Data` is always among them.
    pub fn delete(&self, files: &[PathBuf]) -> Result<(), Vec<DeleteError>> {
        let delete = |path: &PathBuf| {
            let result = if path.symlink_metadata().is_err() {
                Ok(())
            } else if self.may_delete(path) {
                fs::remove_file(path)
            } else {
                Err(io::Error::new(io::ErrorKind::PermissionDenied, "this is not in the folder of the mods"))
            };
            result.err().map(|error| DeleteError { path: path.clone(), error })
        };
        let errors: Vec<_> = files.iter().filter_map(delete).collect();
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    /// The path of a file as the player knows it, from the folder of the game.
    pub fn shown<'a>(&self, path: &'a Path) -> &'a Path {
        path.strip_prefix(&self.game).unwrap_or(path)
    }
}

fn archive(base: &str, kind: &str) -> String {
    format!("{base} - {kind}.ba2")
}

/// Whether a file is one of these plugins, or belongs to one by its name, as `Mod - Main.ba2` does to `Mod.esp`.
fn is_of_any(path: &Path, plugins: &[&str]) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else { return false };
    let name = name.to_ascii_lowercase();
    plugins.iter().any(|plugin| {
        let plugin = plugin.to_ascii_lowercase();
        name == plugin || name.starts_with(&format!("{} - ", without_extension(&plugin)))
    })
}

/// Reads only the beginning of a plugin, as plugins can have hundreds of megabytes.
fn read_header(path: &Path) -> Result<Header, String> {
    /// The length of what is in front of each record, and where in it the length of the record is.
    const FRONT: usize = 24;
    const LENGTH: usize = 4;
    /// More than any header has. Something else may have any number there.
    const MOST: u64 = 1 << 24;

    let read = || {
        let mut file = File::open(path)?;
        let mut data = vec![0; FRONT];
        file.read_exact(&mut data)?;
        let length = data[LENGTH..].first_chunk().map_or(0, |bytes| u32::from_le_bytes(*bytes));
        file.take(u64::from(length).min(MOST)).read_to_end(&mut data)?;
        io::Result::Ok(data)
    };
    let data = read().map_err(|error| match error.kind() {
        io::ErrorKind::UnexpectedEof => "the file is too short".to_owned(),
        _ => error.to_string(),
    })?;
    plugin::read(&data).map(|(header, _)| header).map_err(|error| error.to_string())
}

/// Whether a file begins as an archive does, and is as long as it has to be to have the list of its names, which is last.
fn is_whole_archive(path: &Path) -> bool {
    const MAGIC: &[u8] = b"BTDX";
    /// Where the place of the names is.
    const NAMES: usize = 16;

    let read = || {
        let mut file = File::open(path)?;
        let mut front = [0; NAMES + 8];
        file.read_exact(&mut front)?;
        io::Result::Ok((front, file.metadata()?.len()))
    };
    let Ok((front, length)) = read() else { return false };
    let names = front[NAMES..].first_chunk().map_or(0, |bytes| u64::from_le_bytes(*bytes));
    front.starts_with(MAGIC) && names <= length
}

#[cfg(test)]
mod tests {
    use super::{Lack, ModFolder};
    use crate::files::tests::Folder;

    /// A plugin with this flag, and with what it says about itself.
    fn plugin(flags: u32, masters: &[&str]) -> Vec<u8> {
        let mut fields = b"HEDR\x0c\0\0\0\x80\x3f\0\0\0\0\0\0\0\0".to_vec();
        for master in masters {
            fields.extend(b"MAST");
            fields.extend((master.len() as u16 + 1).to_le_bytes());
            fields.extend(master.as_bytes());
            fields.push(0);
        }
        let front = [u32::from_le_bytes(*b"TES4"), fields.len() as u32, flags, 0, 0, 0];
        [front.iter().flat_map(|number| number.to_le_bytes()).collect(), fields].concat()
    }

    fn mods(folder: &Folder) -> ModFolder {
        ModFolder {
            game: folder.0.join("game"),
            chosen: folder.0.join("player"),
            manifests: "Mods".into(),
            language: "de".into(),
        }
    }

    /// An archive without files, whose names would begin at this place.
    fn archive(names: u64) -> Vec<u8> {
        [b"BTDX\x01\0\0\0GNRL\0\0\0\0", &names.to_le_bytes()[..]].concat()
    }

    fn manifest(paths: &[&str]) -> Vec<u8> {
        paths.iter().flat_map(|path| [&(path.len() as u16).to_le_bytes()[..], path.as_bytes()].concat()).collect()
    }

    #[test]
    fn plugins_say_what_is_wrong_with_them() {
        const LOCALIZED: u32 = 0x80;
        let whole = plugin(0, &["Fallout4.esm"]);
        let listed = manifest(&["Data/Whole.esp", "Data/whole - main.ba2", "Data\\Gone - Main.ba2", "Data/gone.dds"]);
        let folder = Folder::new(
            "mod-folder",
            &[
                ("game/Data/Whole.esp", &whole),
                ("game/Data/whole - Main.ba2", &archive(24)),
                ("game/Data/whole - Textures.ba2", &archive(25)),
                ("game/Data/WHOLE.ini", b"12345"),
                ("game/Data/Whole - Voices_en.ba2", b"1"),
                ("game/Data/a.ESL", &whole[..whole.len() - 1]),
                ("game/Data/b.esm", b"no plugin, but long enough to be one"),
                ("game/Data/c.esp", b""),
                ("game/Data/silent.esp", &plugin(LOCALIZED, &[])),
                ("game/Data/english.esp", &plugin(LOCALIZED, &[])),
                ("game/Data/strings/ENGLISH_en.STRINGS", b""),
                ("game/Data/d.esp.bak", b""),
                ("game/Data/sub/e.esp", b""),
                ("game/Mods/1-1.manifest", &listed),
            ],
        );
        let plugins = mods(&folder).plugins().unwrap();
        let names: Vec<_> = plugins.iter().map(|plugin| &*plugin.name).collect();
        assert_eq!(names, ["a.ESL", "b.esm", "c.esp", "english.esp", "silent.esp", "Whole.esp"]);
        let read: Vec<_> = plugins.iter().map(|plugin| plugin.header.is_ok()).collect();
        assert_eq!(read, [false, false, false, true, true, true]);

        let [.., english, silent, whole_plugin] = &plugins[..] else { panic!("there are six") };
        assert_eq!(english.lacks, []);
        assert_eq!(silent.lacks, [Lack::Texts("silent - Main.ba2".into())]);
        assert_eq!(
            whole_plugin.lacks,
            [Lack::Broken("Whole - Textures.ba2".into()), Lack::Missing("Gone - Main.ba2".into())]
        );
        assert_eq!(whole_plugin.header.as_ref().unwrap().masters, ["Fallout4.esm"]);
        assert_eq!(whole_plugin.size, whole.len() as u64 + 24 + 24 + 5);

        // Without the folder nobody may think that there are no plugins.
        let nowhere = ModFolder { game: folder.0.join("nowhere"), ..mods(&folder) };
        assert!(nowhere.plugins().is_err());
    }

    #[test]
    fn only_files_of_the_mod_are_deleted() {
        let listed = manifest(&[
            "Data/Mod.esp",
            "Data/Fallout4.esm",
            "Data/Fallout4 - Main.ba2",
            "Data/Tex/one.dds",
            "Fallout4.exe",
            "Data/../secret",
        ]);
        let folder = Folder::new(
            "mod-delete",
            &[
                ("secret", b""),
                ("game/Fallout4.exe", b""),
                ("game/Data/Mod.esp", b""),
                ("game/Data/Fallout4.esm", b""),
                ("game/Data/fallout4 - main.ba2", b""),
                ("game/Data/tex/One.dds", b""),
                ("game/Data/other.esp", b""),
                ("game/Mods/1-1.manifest", &listed),
            ],
        );
        let mods = mods(&folder);
        let files = mods.files_to_delete("mod.esp", &["Fallout4.esm"]).unwrap();
        let shown: Vec<_> = files.iter().map(|path| mods.shown(path).to_str().unwrap().replace('\\', "/")).collect();
        assert_eq!(shown, ["Data/Mod.esp", "Data/tex/One.dds", "Mods/1-1.manifest"]);

        let outside = [mods.game.join("Fallout4.exe"), mods.game.join("Data/../Fallout4.exe"), folder.0.join("secret")];
        let errors = mods.delete(&[&files[..], &outside].concat()).unwrap_err();
        assert_eq!(errors.into_iter().map(|error| error.path).collect::<Vec<_>>(), outside);
        assert!(files.iter().all(|path| !path.exists()) && outside.iter().all(|path| path.exists()));
        assert!(mods.game.join("Data/other.esp").exists());
        mods.delete(&files).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn links_are_not_followed_out_of_the_folder() {
        use std::os::unix::fs::symlink;

        let listed = manifest(&["Data/Mod.esp", "Data/out/file.dds", "Data/in/file.dds", "Data/linked.dds"]);
        let folder = Folder::new(
            "mod-links",
            &[
                ("elsewhere/file.dds", b""),
                ("real/Mod.esp", b""),
                ("real/tex/file.dds", b""),
                ("game/Mods/1-1.manifest", &listed),
            ],
        );
        let elsewhere = folder.0.join("elsewhere");
        // The folder itself may be a link, as some tools for mods make it.
        symlink(folder.0.join("real"), folder.0.join("game/Data")).unwrap();
        symlink(&elsewhere, folder.0.join("real/out")).unwrap();
        symlink(folder.0.join("real/tex"), folder.0.join("real/in")).unwrap();
        symlink(elsewhere.join("file.dds"), folder.0.join("real/linked.dds")).unwrap();

        let mods = mods(&folder);
        let files = mods.files_to_delete("Mod.esp", &[]).unwrap();
        let shown: Vec<_> = files.iter().map(|path| mods.shown(path).to_str().unwrap()).collect();
        assert_eq!(shown, ["Data/Mod.esp", "Data/in/file.dds", "Data/linked.dds", "Mods/1-1.manifest"]);
        mods.delete(&files).unwrap();
        assert!(elsewhere.join("file.dds").exists());
        assert!(mods.delete(&[mods.game.join("Data/out/file.dds")]).is_err());
        assert!(elsewhere.join("file.dds").exists());
    }
}
