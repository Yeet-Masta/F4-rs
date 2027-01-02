//! Where the game finds its files: in archives, or loose in the `Data` folder.

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    fs, io,
    path::{Component, Path, PathBuf},
};

use f4_formats::{
    Result,
    archive::{Archive, PathHash},
    texture::Texture,
};

/// The settings in the section `Archive` of `Fallout4.ini` that say where files are.
///
/// Lists have commas between their items.
#[derive(Clone, Debug)]
pub struct Settings {
    /// `sResourceStartUpArchiveList`, `sResourceArchiveList`, `sResourceArchiveList2`,
    /// `sResourceIndexFileList` and `sResourceArchive2List`: archives, in this order.
    pub archives: [String; 5],
    /// `bInvalidateOlderFiles`: whether loose files in `folders` replace those in archives.
    pub prefer_loose: bool,
    /// `sResourcePrefixList`: folders for `prefer_loose`.
    pub folders: String,
    /// `sResourceDataDirsFinal`: folders whose loose files replace those in archives in any case.
    pub always_loose: String,
    /// `sLanguage` of the section `General`: the language of voices.
    pub language: String,
    /// `sDLCDefaultVoiceSuffix`: the language of voices for plugins without that language.
    pub other_language: String,
}

impl Default for Settings {
    fn default() -> Self {
        let textures: Vec<_> = (1..=9).map(|number| format!("Fallout4 - Textures{number}.ba2")).collect();
        Self {
            archives: [
                "Fallout4 - Startup.ba2, Fallout4 - Shaders.ba2, Fallout4 - Interface.ba2".into(),
                "Fallout4 - Voices.ba2, Fallout4 - Meshes.ba2, Fallout4 - MeshesExtra.ba2, Fallout4 - Misc.ba2, \
                 Fallout4 - Sounds.ba2, Fallout4 - Materials.ba2"
                    .into(),
                "Fallout4 - Animations.ba2".into(),
                textures.join(", "),
                String::new(),
            ],
            prefer_loose: false,
            folders: r"TEXTURES\, MESHES\, FACEGEN\, INTERFACE\ , MUSIC\, SOUND\, SCRIPTS\, MAXHEIGHTS\, VIS\, GRASS\, STRINGS\, MATERIALS\, LODSETTINGS\, MISC\, SHADERSFX\, PROGRAMS\".into(),
            always_loose: r"STRINGS\".into(),
            language: "en".into(),
            other_language: "en".into(),
        }
    }
}

/// All files of the game.
#[derive(Debug)]
pub struct Files {
    data: PathBuf,
    archives: Vec<Archive>,
    added: HashSet<String>,
    index: HashMap<PathHash, Place>,
}

#[derive(Debug)]
enum Place {
    Archive(usize),
    Loose(PathBuf),
}

impl Files {
    /// The files of a `Data` folder, without its archives.
    pub fn new(data: impl Into<PathBuf>) -> Self {
        Self { data: data.into(), archives: Vec::new(), added: HashSet::new(), index: HashMap::new() }
    }

    /// Adds what the game adds when it starts.
    ///
    /// `add_ons` are the plugins of the official add-ons; `plugins` are those that `Fallout4.ccc` lists and
    /// then those that `Plugins.txt` lists. The ones that do not exist are left out.
    ///
    /// # Errors
    ///
    /// If an archive that is there cannot be read.
    pub fn add_all(&mut self, settings: &Settings, add_ons: &[&str], plugins: &[&str]) -> Result<()> {
        for name in settings.archives.iter().flat_map(|names| items(names)) {
            self.add_archive(name)?;
        }
        for add_on in add_ons {
            if self.exists(add_on) {
                for archive in self.archives_of_add_on(add_on)? {
                    self.add_archive(&archive)?;
                }
            }
        }
        for plugin in plugins {
            if self.exists(plugin) {
                self.add_archives_of(plugin)?;
            }
        }
        for folder in items(if settings.prefer_loose { &settings.folders } else { &settings.always_loose }) {
            self.add_loose(folder)?;
        }
        Ok(())
    }

    /// Adds what the game adds for a plugin that it loads, except for the first one.
    ///
    /// # Errors
    ///
    /// If an archive that is there cannot be read.
    pub fn add_plugin(&mut self, settings: &Settings, plugin: &str) -> Result<()> {
        self.add_archives_of(plugin)?;
        let name = |language| format!("{} - Voices_{language}.ba2", without_extension(plugin));
        let wanted = name(&settings.language);
        let found = if self.exists(&wanted) { wanted } else { name(&settings.other_language) };
        self.add_archive(&found)
    }

    /// Adds an archive of the `Data` folder, if it is there. Its files replace those that were added before.
    ///
    /// # Errors
    ///
    /// If it is there and cannot be read.
    pub fn add_archive(&mut self, name: &str) -> Result<()> {
        let Some(path) = self.loose(name) else { return Ok(()) };
        if !self.added.insert(name.to_ascii_lowercase()) {
            return Ok(());
        }
        let archive = Archive::open(path)?;
        for entry in archive.entries() {
            // Loose textures stay, whenever they were added.
            if entry.texture.is_none() || !matches!(self.index.get(&entry.hash), Some(Place::Loose(_))) {
                self.index.insert(entry.hash, Place::Archive(self.archives.len()));
            }
        }
        self.archives.push(archive);
        Ok(())
    }

    /// Makes the loose files in a folder replace those in the archives that were added before.
    ///
    /// # Errors
    ///
    /// If the folder is there and cannot be read.
    pub fn add_loose(&mut self, folder: &str) -> Result<()> {
        let Some(path) = self.loose(folder).filter(|path| path.is_dir()) else { return Ok(()) };
        let mut folders = vec![(path, parts(folder).collect::<Vec<_>>().join("\\"))];
        while let Some((path, name)) = folders.pop() {
            for entry in fs::read_dir(path)? {
                let path = entry?.path();
                let Some(last) = path.file_name().and_then(|name| name.to_str()) else { continue };
                let name = format!("{name}\\{last}");
                if path.is_dir() {
                    folders.push((path, name));
                } else {
                    self.index.insert(PathHash::new(&name), Place::Loose(path));
                }
            }
        }
        Ok(())
    }

    /// Whether there is a file with this path in the `Data` folder or an archive.
    pub fn exists(&self, path: &str) -> bool {
        self.index.contains_key(&PathHash::new(path)) || self.loose(path).is_some_and(|path| path.is_file())
    }

    /// Reads a file. If there is none with this path, the error's kind is [`io::ErrorKind::NotFound`].
    ///
    /// A loose file is used if its folder was [added](Self::add_loose), or if no archive has the file.
    ///
    /// # Errors
    ///
    /// If there is no such file, or it cannot be read.
    pub fn read(&self, path: &str) -> Result<Vec<u8>> {
        let hash = PathHash::new(path);
        let missing = || io::Error::new(io::ErrorKind::NotFound, format!("there is no file {path}"));
        match self.index.get(&hash) {
            Some(Place::Archive(index)) => {
                let archive = &self.archives[*index];
                archive.read(archive.find_hash(hash).ok_or_else(missing)?)
            }
            Some(Place::Loose(path)) => Ok(fs::read(path)?),
            None => Ok(fs::read(self.loose(path).ok_or_else(missing)?)?),
        }
    }

    /// Reads a texture, from an archive for textures or a `.dds` file.
    ///
    /// # Errors
    ///
    /// If there is no such file, or it is no texture.
    pub fn read_texture(&self, path: &str) -> Result<Texture> {
        let hash = PathHash::new(path);
        if let Some(Place::Archive(index)) = self.index.get(&hash)
            && let archive = &self.archives[*index]
            && let Some(entry) = archive.find_hash(hash)
            && let Some(about) = &entry.texture
        {
            return Texture::from_archive(about, archive.read(entry)?);
        }
        Texture::read(&self.read(path)?)
    }

    fn loose(&self, path: &str) -> Option<PathBuf> {
        find(&self.data, path)
    }

    /// The archives of an official add-on, without its voices.
    fn archives_of_add_on(&self, plugin: &str) -> Result<Vec<String>> {
        let start = without_extension(plugin).to_ascii_lowercase();
        let mut names = Vec::new();
        for entry in fs::read_dir(&self.data)? {
            let Ok(name) = entry?.file_name().into_string() else { continue };
            let lower = name.to_ascii_lowercase();
            let wanted = lower.contains("- main.") || lower.contains("- textures");
            if wanted && lower.starts_with(&start) && lower.ends_with(".ba2") {
                names.push(name);
            }
        }
        // Windows gives them in this order.
        names.sort_by_key(|name| name.to_ascii_uppercase());
        Ok(names)
    }

    fn add_archives_of(&mut self, plugin: &str) -> Result<()> {
        let name = without_extension(plugin);
        self.add_archive(&format!("{name} - Main.ba2"))?;
        self.add_archive(&format!("{name} - Textures.ba2"))
    }
}

/// Where a file or folder is in this folder. The letters of its name may differ in case.
pub(crate) fn find(folder: &Path, path: &str) -> Option<PathBuf> {
    parts(path).try_fold(folder.to_owned(), |folder, name| {
        // Names never lead out of the folder: neither `..` nor the letter of a drive.
        if !matches!(Path::new(name).components().next(), Some(Component::Normal(_))) {
            return None;
        }
        let exact = folder.join(name);
        if exact.exists() {
            return Some(exact);
        }
        let mut entries = fs::read_dir(folder).ok()?.filter_map(std::result::Result::ok);
        entries.find(|entry| entry.file_name().eq_ignore_ascii_case(name)).map(|entry| entry.path())
    })
}

/// Makes a path begin with a folder such as `Meshes\`: cuts off what is in front of the folder, or adds the
/// folder if the path does not have it.
///
/// As in the original, a path that begins with the same letter as the folder, but not with the whole folder and
/// a backslash, is not searched for it.
///
/// ```
/// # use f4_platform::files::in_folder;
/// assert_eq!(in_folder(r"Weapons\Gun.nif", r"Meshes\"), r"Meshes\Weapons\Gun.nif");
/// assert_eq!(in_folder(r"Data\meshes/Gun.nif", r"Meshes\"), r"meshes/Gun.nif");
/// assert_eq!(in_folder(r"meshes/Gun.nif", r"Meshes\"), r"Meshes\meshes/Gun.nif");
/// ```
pub fn in_folder<'a>(path: &'a str, folder: &str) -> Cow<'a, str> {
    let is_slash = |letter: &u8| matches!(letter, b'/' | b'\\');
    let [bytes, wanted] = [path.as_bytes(), folder.as_bytes()];
    let begins =
        |bytes: &[u8], wanted: &[u8]| bytes.get(..wanted.len()).is_some_and(|bytes| bytes.eq_ignore_ascii_case(wanted));
    let start = if begins(bytes, wanted) {
        Some(0)
    } else if begins(bytes, &wanted[..wanted.len().min(1)]) {
        None
    } else {
        let name = &wanted[..wanted.len().saturating_sub(1)];
        (1..bytes.len()).find(|&start| {
            let rest = &bytes[start..];
            is_slash(&bytes[start - 1]) && begins(rest, name) && rest.get(name.len()).is_some_and(is_slash)
        })
    };
    start.map_or_else(|| Cow::Owned(format!("{folder}{path}")), |start| Cow::Borrowed(&path[start..]))
}

/// The items of a list with commas.
fn items(list: &str) -> impl Iterator<Item = &str> {
    // The original keeps blanks behind an item, but Windows ignores them in names of files.
    list.split(',').map(str::trim).filter(|item| !item.is_empty())
}

fn parts(path: &str) -> impl Iterator<Item = &str> {
    path.split(['\\', '/']).filter(|part| !part.is_empty() && *part != ".")
}

pub(crate) fn without_extension(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(name, _)| name)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A folder for one test, which is deleted at the end.
    pub(crate) struct Folder(pub(crate) PathBuf);

    impl Folder {
        pub(crate) fn new(name: &str, files: &[(&str, &[u8])]) -> Self {
            let folder = std::env::temp_dir().join(format!("f4-files-{}-{name}", std::process::id()));
            for (path, contents) in files {
                let path = folder.join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, contents).unwrap();
            }
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            // It is only in the way if this fails.
            _ = fs::remove_dir_all(&self.0);
        }
    }

    /// An archive with one file that is not packed. The file is a texture if the path ends in `dds`.
    fn archive(path: &str, contents: &str) -> Vec<u8> {
        let texture = path.ends_with("dds");
        let hash = PathHash::new(path);
        let kind = if texture { b"DX10" } else { b"GNRL" };
        let mut data = [&b"BTDX\x01\0\0\0"[..], kind, b"\x01\0\0\0", &[0; 8]].concat();
        let entry = [hash.file, hash.extension, hash.folder, if texture { 0x18_0100 } else { 0x10_0100 }];
        // Height and width, then one level of details in a format without tiles.
        let look: &[u32] = if texture { &[0x4_0004, 0x0800_1c01] } else { &[] };
        let levels: &[u32] = if texture { &[0] } else { &[] };
        let start = if texture { 72 } else { 60 };
        let chunk = [start, 0, 0, contents.len() as u32];
        for number in [&entry[..], look, &chunk, levels, &[0xbaad_f00d]].concat() {
            data.extend(number.to_le_bytes());
        }
        assert_eq!(data.len(), start as usize);
        data.extend(contents.as_bytes());
        data
    }

    #[test]
    fn later_archives_win() {
        let folder = Folder::new(
            "archives",
            &[
                ("Fallout4 - Startup.ba2", &archive(r"strings\a.txt", "startup")),
                ("Fallout4 - Animations.ba2", &archive(r"meshes\a.nif", "animations")),
                ("Fallout4 - Meshes.ba2", &archive(r"meshes\a.nif", "meshes")),
                ("DLCCoast.esm", b""),
                ("dlccoast - main.ba2", &archive(r"strings\b.txt", "coast")),
                ("DLCCoast - Textures2.ba2", &archive(r"textures\c.dds", "coast")),
                ("DLCCoast - Other.ba2", &archive(r"strings\c.txt", "never")),
                ("DLCCoast - Voices_en.ba2", &archive(r"strings\a.txt", "voices")),
                ("mod.esp", b""),
                ("mod - Main.ba2", &archive(r"strings\b.txt", "mod")),
                ("mod - Textures.ba2", &archive(r"textures\a.dds", "archived")),
                ("gone - Main.ba2", &archive(r"strings\b.txt", "gone")),
                ("Strings/a.txt", b"loose"),
                ("Textures/a.dds", b"loose"),
            ],
        );
        let settings = Settings { language: "de".into(), ..Settings::default() };
        let mut files = Files::new(&folder.0);
        files.add_all(&settings, &["DLCRobot.esm", "DLCCoast.esm"], &["gone.esl", "mod.esp"]).unwrap();
        let read = |files: &Files, path: &str| files.read(path).map(|data| String::from_utf8_lossy(&data).into_owned());
        assert_eq!(read(&files, "meshes/a.nif").unwrap(), "animations");
        assert_eq!(read(&files, "strings/b.txt").unwrap(), "mod");
        assert!(files.exists("textures/c.dds"));
        assert!(!files.exists("strings/c.txt"));
        assert_eq!(read(&files, "strings/a.txt").unwrap(), "loose");
        files.add_plugin(&settings, "DLCCoast.esm").unwrap();
        assert_eq!(read(&files, "strings/a.txt").unwrap(), "voices");
        // An archive is not added again.
        assert_eq!(read(&files, "strings/b.txt").unwrap(), "mod");
        assert_ne!(read(&files, "textures/a.dds").unwrap(), "loose");

        let settings = Settings { prefer_loose: true, ..settings };
        files = Files::new(&folder.0);
        files.add_all(&settings, &[], &[]).unwrap();
        files.add_plugin(&settings, "mod.esp").unwrap();
        assert_eq!(read(&files, "textures/a.dds").unwrap(), "loose");
    }

    #[test]
    fn loose_files_need_their_folder() {
        let folder = Folder::new("loose", &[("Strings/A.txt", b"a"), ("Meshes/Chair/B.nif", b"b"), ("secret", b"")]);
        let mut files = Files::new(folder.0.join("Meshes"));
        assert!(files.exists(r"chair\b.NIF"));
        assert!(!files.exists(r"..\secret") && !files.exists("chair"));
        assert!(
            matches!(files.read("gone"), Err(f4_formats::Error::Io(error)) if error.kind() == io::ErrorKind::NotFound)
        );

        files = Files::new(&folder.0);
        files.add_all(&Settings::default(), &["DLCCoast.esm"], &["a.esp"]).unwrap();
        assert_eq!(files.index.len(), 1);
        assert_eq!(files.read("STRINGS/a.TXT").unwrap(), b"a");
        files = Files::new(&folder.0);
        files.add_all(&Settings { prefer_loose: true, ..Settings::default() }, &[], &[]).unwrap();
        assert_eq!(files.index.len(), 2);
        assert_eq!(files.read(r"meshes\chair\b.nif").unwrap(), b"b");
    }
}
