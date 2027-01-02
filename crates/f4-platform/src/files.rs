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
    reader::text,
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
    /// `bInvalidateOlderFiles`: whether loose files in `folders` replace those in archives, and whether other loose
    /// files are found at all.
    pub prefer_loose: bool,
    /// `sResourcePrefixList`: folders for `prefer_loose`, or nothing for the whole `Data` folder.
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
    /// Where an archive is in the list, by its name in small letters.
    opened: HashMap<String, usize>,
    /// The archives of plugins that were added, by their names in small letters.
    of_plugins: HashSet<String>,
    /// The official add-ons whose archives were added.
    add_ons: Vec<String>,
    index: HashMap<PathHash, Place>,
    /// Whether a loose file is found although its folder was not added.
    finds_all_loose: bool,
    problems: Vec<Problem>,
}

/// An archive that is left out.
#[derive(Debug, thiserror::Error)]
pub enum Problem {
    /// The settings name it, but it is not there.
    #[error("{}: there is no such archive, but the settings name it", .0.display())]
    Missing(PathBuf),
    /// It is there and cannot be read.
    #[error("{}: {error}", path.display())]
    Broken {
        /// Where it is.
        path: PathBuf,
        /// What is wrong with it.
        error: f4_formats::Error,
    },
}

#[derive(Debug)]
enum Place {
    Archive(usize),
    Loose(PathBuf),
}

impl Files {
    /// The files of a `Data` folder, without its archives.
    pub fn new(data: impl Into<PathBuf>) -> Self {
        Self {
            data: data.into(),
            archives: Vec::new(),
            opened: HashMap::new(),
            of_plugins: HashSet::new(),
            add_ons: Vec::new(),
            index: HashMap::new(),
            finds_all_loose: true,
            problems: Vec::new(),
        }
    }

    /// Adds what the game adds when it starts. Archives that are missing or broken are [left out](Self::problems).
    ///
    /// `add_ons` are the plugins of the official add-ons, which are left out if they do not exist. `plugins` are those
    /// that `Fallout4.ccc` lists, if they exist, and then those that `Plugins.txt` turns on. The archives of the latter
    /// count even if the plugin itself is not there.
    ///
    /// # Errors
    ///
    /// If a folder that is there cannot be read.
    pub fn add_all(&mut self, settings: &Settings, add_ons: &[&str], plugins: &[&str]) -> Result<()> {
        for name in settings.archives.iter().flat_map(|names| items(names)) {
            if self.loose(name).is_none() {
                self.problems.push(Problem::Missing(self.data.join(name)));
            }
            self.add_or_note(name);
        }
        for add_on in add_ons {
            if self.loose(add_on).is_none() {
                continue;
            }
            for archive in self.archives_of_add_on(add_on)? {
                self.add_or_note(&archive);
                // One archive is enough for the game to think that it has those of all add-ons.
                self.add_ons = add_ons.iter().map(|name| name.to_ascii_lowercase()).collect();
            }
        }
        for plugin in plugins {
            self.add_archives_of(plugin);
        }
        let folders = if settings.prefer_loose { &settings.folders } else { &settings.always_loose };
        if settings.prefer_loose && folders.is_empty() {
            self.add_loose("")?;
        }
        // What is behind the last backslash does not count. So `STRINGS` without one is the whole folder, and so is
        // nothing between two commas.
        let (last, others) = folders.rsplit_once(',').map_or((&**folders, None), |(others, last)| (last, Some(others)));
        let last = Some(last).filter(|last| !last.trim().is_empty());
        for folder in others.iter().flat_map(|others| others.split(',')).chain(last) {
            let end = folder.rfind(['\\', '/']).map_or(0, |end| end + 1);
            self.add_loose(folder[..end].trim_start())?;
        }
        self.finds_all_loose = settings.prefer_loose;
        Ok(())
    }

    /// Adds what the game adds for a plugin that it loads, except for the first one. Archives that are broken are
    /// [left out](Self::problems).
    pub fn add_plugin(&mut self, settings: &Settings, plugin: &str) {
        if !self.add_ons.contains(&plugin.to_ascii_lowercase()) {
            self.add_archives_of(plugin);
        }
        let name = |language| format!("{} - Voices_{language}.ba2", without_extension(plugin));
        let wanted = name(&settings.language);
        let found = if self.exists(&wanted) { wanted } else { name(&settings.other_language) };
        self.add_or_note(&found);
    }

    /// The archives that were left out.
    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    /// Adds an archive of the `Data` folder, if it is there. Its files replace those that were added before.
    ///
    /// # Errors
    ///
    /// If it is there and cannot be read.
    pub fn add_archive(&mut self, name: &str) -> Result<()> {
        let place = match self.opened.get(&name.to_ascii_lowercase()) {
            Some(&place) => place,
            None => {
                let Some(path) = self.loose(name) else { return Ok(()) };
                self.archives.push(Archive::open(path)?);
                self.opened.insert(name.to_ascii_lowercase(), self.archives.len() - 1);
                self.archives.len() - 1
            }
        };
        for entry in self.archives[place].entries() {
            // Loose textures stay, whenever they were added.
            if entry.texture.is_none() || !matches!(self.index.get(&entry.hash), Some(Place::Loose(_))) {
                self.index.insert(entry.hash, Place::Archive(place));
            }
        }
        Ok(())
    }

    fn add_or_note(&mut self, name: &str) {
        if let Err(error) = self.add_archive(name) {
            let path = self.loose(name).unwrap_or_else(|| self.data.join(name));
            self.problems.push(Problem::Broken { path, error });
        }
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
                let name = if name.is_empty() { last.to_owned() } else { format!("{name}\\{last}") };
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
    /// A loose file is used if its folder was [added](Self::add_loose). If not, and no archive has the file, it is only
    /// found if [`Settings::prefer_loose`] is on or [`Self::add_all`] was not called yet. [`Self::exists`] finds it in
    /// any case, as in the original.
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
            None => {
                let path = if self.finds_all_loose { self.loose(path) } else { None };
                Ok(fs::read(path.ok_or_else(missing)?)?)
            }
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

    /// Adds the archives that go with the name of a plugin, unless that was done before.
    fn add_archives_of(&mut self, plugin: &str) {
        let Some((name, extension)) = plugin.rsplit_once('.') else { return };
        if !["esp", "esm", "esl"].iter().any(|known| known.eq_ignore_ascii_case(extension)) {
            return;
        }
        for kind in ["Main", "Textures"] {
            let archive = format!("{name} - {kind}.ba2");
            if self.of_plugins.insert(archive.to_ascii_lowercase()) {
                self.add_or_note(&archive);
            }
        }
    }
}

/// Where a file or folder is in this folder. Upper and lower case are the same, as on Windows.
pub(crate) fn find(folder: &Path, path: &str) -> Option<PathBuf> {
    find_if(folder, path, Path::exists)
}

/// Where a file is in this folder, as [`find`] does it.
pub(crate) fn find_file(folder: &Path, path: &str) -> Option<PathBuf> {
    find_if(folder, path, Path::is_file)
}

/// Where a folder is in this folder, as [`find`] does it.
pub(crate) fn find_folder(folder: &Path, path: &str) -> Option<PathBuf> {
    find_if(folder, path, Path::is_dir)
}

fn find_if(folder: &Path, path: &str, is_wanted: fn(&Path) -> bool) -> Option<PathBuf> {
    let mut names = parts(path).peekable();
    let mut place = folder.to_owned();
    while let Some(name) = names.next() {
        let is_wanted = if names.peek().is_some() { Path::is_dir } else { is_wanted };
        place = find_entry(&place, name, is_wanted)?;
    }
    Some(place)
}

fn find_entry(folder: &Path, name: &str, is_wanted: fn(&Path) -> bool) -> Option<PathBuf> {
    // Names never lead out of the folder: neither `..` nor the letter of a drive.
    if !matches!(Path::new(name).components().next(), Some(Component::Normal(_))) {
        return None;
    }
    let exact = folder.join(name);
    if is_wanted(&exact) {
        return Some(exact);
    }
    let entries = fs::read_dir(folder).ok()?.filter_map(std::result::Result::ok);
    let found = entries.filter(|entry| entry.file_name().eq_ignore_ascii_case(name)).map(|entry| entry.path());
    // Linux can have several. The first one by name counts, not one by chance.
    found.filter(|path| is_wanted(path)).min()
}

/// The plugins that `Fallout4.ccc` lists, in small letters: those of creations, which the game loads if they are there.
///
/// `game` is the folder of the game. As in the original, a list in `Data` counts before the one beside the game. Without
/// any there are no such plugins.
///
/// # Errors
///
/// If the list is there and cannot be read.
pub fn read_creations(game: &Path) -> io::Result<Vec<String>> {
    const LIST: &str = "Fallout4.ccc";

    let path = find_file(game, &format!("Data/{LIST}")).or_else(|| find_file(game, LIST));
    let list = path.map_or_else(|| Ok(Vec::new()), fs::read)?;
    let lines = list.split(|letter| matches!(letter, b'\r' | b'\n')).filter(|line| !line.is_empty());
    Ok(lines.map(|line| text(line).to_ascii_lowercase()).collect())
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
        files.add_plugin(&settings, "DLCCoast.esm");
        assert_eq!(read(&files, "strings/a.txt").unwrap(), "voices");
        // The archives of a plugin are not added again.
        assert_eq!(read(&files, "strings/b.txt").unwrap(), "mod");
        assert_ne!(read(&files, "textures/a.dds").unwrap(), "loose");

        let settings = Settings { prefer_loose: true, ..settings };
        files = Files::new(&folder.0);
        files.add_all(&settings, &[], &[]).unwrap();
        files.add_plugin(&settings, "mod.esp");
        assert_eq!(read(&files, "textures/a.dds").unwrap(), "loose");
    }

    #[test]
    fn loose_files_need_their_folder() {
        let folder = Folder::new("loose", &[("Strings/A.txt", b"a"), ("Meshes/Chair/B.nif", b"b"), ("secret", b"")]);
        let is_missing =
            |result| matches!(result, Err(f4_formats::Error::Io(error)) if error.kind() == io::ErrorKind::NotFound);
        let files = Files::new(folder.0.join("Meshes"));
        assert!(files.exists(r"chair\b.NIF") && files.read(r"chair\b.NIF").is_ok());
        assert!(!files.exists(r"..\secret") && !files.exists("chair"));
        assert!(is_missing(files.read("gone")));

        let files = |prefer_loose, folders: &str| {
            let mut files = Files::new(&folder.0);
            let settings = Settings { prefer_loose, folders: folders.into(), ..Settings::default() };
            files.add_all(&settings, &["DLCCoast.esm"], &["a.esp"]).unwrap();
            files
        };
        let few = files(false, r"MESHES\");
        assert_eq!(few.index.len(), 1);
        assert_eq!(few.read("STRINGS/a.TXT").unwrap(), b"a");
        // As in the original, this one is seen, but not read.
        assert!(few.exists(r"meshes\chair\b.nif") && is_missing(few.read(r"meshes\chair\b.nif")));
        for (folders, count) in
            [(r"MESHES\, GONE\", 1), (r"MESHES\CHAIR\ ,STRINGS\", 2), ("MESHES", 3), (r"GONE\,,", 3), ("", 3)]
        {
            let all = files(true, folders);
            assert_eq!(all.index.len(), count, "{folders}");
            assert_eq!(all.read(r"meshes\chair\b.nif").unwrap(), b"b");
            assert_eq!(all.read(r"strings\a.txt").unwrap(), b"a");
        }
    }

    #[test]
    fn broken_archives_are_left_out() {
        let folder = Folder::new(
            "broken",
            &[
                ("one.ba2", &archive("a.txt", "one")),
                ("Two.ba2", &archive("a.txt", "two")),
                ("half.ba2", b"BTDX"),
                ("mod - main.ba2", &archive("b.txt", "mod")),
                ("mod - Textures.ba2", b""),
            ],
        );
        let archives = ["one.ba2, two.ba2, gone.ba2, half.ba2, ONE.ba2"].map(String::from);
        let [lists] = archives;
        let settings = Settings {
            archives: [lists, String::new(), String::new(), String::new(), String::new()],
            ..Settings::default()
        };
        let mut files = Files::new(&folder.0);
        // The plugin itself is not there. Its name has to end as those of plugins do.
        files.add_all(&settings, &[], &["Mod.esp", "one.txt"]).unwrap();
        files.add_plugin(&settings, "mod.ESP");
        assert_eq!(files.read("a.txt").unwrap(), b"one");
        assert_eq!(files.read("b.txt").unwrap(), b"mod");
        let problems: Vec<_> = files.problems().iter().map(ToString::to_string).collect();
        let starts = ["gone.ba2: there is no such archive", "half.ba2: ", "mod - Textures.ba2: "];
        assert_eq!(problems.len(), starts.len(), "{problems:?}");
        for (problem, start) in problems.iter().zip(starts) {
            assert!(problem.starts_with(&format!("{}{start}", folder.0.join("").display())), "{problem}");
        }
    }

    #[test]
    fn creations_are_listed_by_line() {
        let folder = Folder::new("creations", &[("fallout4.CCC", b"One.esl\r\n\r\nccTWO.esm"), ("data/x", b"")]);
        assert_eq!(read_creations(&folder.0).unwrap(), ["one.esl", "cctwo.esm"]);
        fs::write(folder.0.join("data/Fallout4.ccc"), "three.esl\n").unwrap();
        assert_eq!(read_creations(&folder.0).unwrap(), ["three.esl"]);
        assert_eq!(read_creations(&folder.0.join("data/gone")).unwrap(), [""; 0]);
    }

    #[test]
    fn names_are_found_in_any_case() {
        let folder = Folder::new("case", &[("A.ini", b""), ("a.INI", b""), ("a.ini", b""), ("b/C/x", b""), ("B", b"")]);
        let inside = |path: &str| Some(folder.0.join(path));
        assert_eq!(find_file(&folder.0, "a.ini"), inside("a.ini"));
        assert_eq!(find_file(&folder.0, "a.Ini"), inside("A.ini"));
        assert_eq!((find_file(&folder.0, "b"), find_folder(&folder.0, "B")), (inside("B"), inside("b")));
        assert_eq!(find(&folder.0, r"B\c/X"), inside("b/C/x"));
        assert_eq!(find(&folder.0, r"B\gone"), None);
        assert_eq!(find(&folder.0, r"b\..\a.ini"), None);
        assert_eq!(find(&folder.0, ""), Some(folder.0.clone()));
    }
}
