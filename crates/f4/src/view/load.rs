//! Finds the game and what the player has chosen, and loads it.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::Read,
    path::{self, Path, PathBuf},
    sync::{Arc, Mutex},
};

use anyhow::{Context, Result, bail};
use f4_core::settings::settings;
use f4_formats::{
    plugin::{self, Group, GroupKind, Header, Item, Record},
    strings::{StringTable, TextEnds},
};
use f4_forms::{
    FormId, FormType, Forms,
    load_order::{ADD_ONS, Found, LoadOrder, LoadOrderError, MAIN, Plugin, Slot},
    person::Person,
    record::Texts,
};
use f4_platform::{
    files::{Files, read_creations},
    mods::read_plugins_file,
    settings::{
        SettingsFiles,
        folders::{Folders, data_folder, find_game},
        prepare,
    },
};
use f4_world::cells::CellRecords;

/// What somebody says about where things are. What is missing is looked for.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// The `Data` folder of the game, or the folder that it is in.
    pub data: Option<PathBuf>,
    /// The folder with `Fallout4.ini` and the files beside it.
    pub settings: Option<PathBuf>,
    /// The folder with `Plugins.txt`.
    pub plugins: Option<PathBuf>,
    /// The language of texts and voices, such as `de`, in place of the one in the settings.
    pub language: Option<String>,
}

settings! {
    /// What the game starts with.
    pub struct AtStart {
        /// Whether the archives of official add-ons come before those of mods. The add-ons are loaded in any case.
        add_ons_first: bool = Ini("bAutoloadDLC:General", true),
    }

    /// The window of the game.
    pub struct WindowSettings {
        /// Its width without the frame, in pixels.
        width: i32 = Preferences("iSize W:Display", 1280),
        /// Its height without the frame, in pixels.
        height: i32 = Preferences("iSize H:Display", 720),
        /// Whether it fills the screen.
        fills_screen: bool = Preferences("bFull Screen:Display", false),
        /// Whether it has no frame.
        is_borderless: bool = Preferences("bBorderless:Display", false),
        /// Whether it is as large as the screen.
        is_maximized: bool = Preferences("bMaximizeWindow:Display", false),
    }
}

/// What is installed and chosen, before any forms are loaded.
pub struct Installed {
    /// The settings of the player and of plugins.
    pub settings: SettingsFiles,
    /// The archives and loose files.
    pub files: Arc<Files>,
    /// The plugins that are loaded.
    pub order: LoadOrder,
    /// The names of the plugins that are creations.
    pub creations: Vec<String>,
    /// What is missing or broken and was left out, a line for each.
    pub problems: Vec<String>,
    data: PathBuf,
    language: String,
}

/// What the owner's copy of the game has.
pub struct Game {
    /// All forms but those that are in cells. The running game reads them too.
    pub forms: Arc<Forms>,
    /// What they come from.
    pub installed: Installed,
    contents: HashMap<String, Vec<u8>>,
    /// The place in the load order of the last plugin that has something about a person.
    last_about: HashMap<FormId, usize>,
}

impl Installed {
    /// Finds everything in the same order as the game does when it starts.
    ///
    /// Only without the game itself it stops. Whatever else is missing or broken is one of the [problems](Self::problems).
    pub fn find(options: &Options) -> Result<Self> {
        let data = find_data(options.data.as_deref())?;
        let game = data.parent().unwrap_or(&data);
        let mut problems = Problems(Vec::new());
        let folders = Folders::find(game);
        if folders.is_none() && (options.settings.is_none() || options.plugins.is_none()) {
            problems.add("the folder of the player is not known, so nothing of it is used");
        }

        let settings = options.settings.clone().or_else(|| {
            let found = folders.as_ref()?.documents.clone();
            problems.take(prepare(game, &found));
            Some(found)
        });
        let mut settings = settings.and_then(|folder| problems.take(SettingsFiles::read(folder))).unwrap_or_default();
        let chosen = options.plugins.clone().or_else(|| Some(folders?.local)).and_then(|folder| {
            let place = folder.join("Plugins.txt");
            problems.take(read_plugins_file(&folder).with_context(|| place.display().to_string()))
        });
        let chosen = chosen.unwrap_or_default();
        problems.take(settings.add_plugins(&data, &chosen));
        let list = read_creations(game).with_context(|| game.join("Fallout4.ccc").display().to_string());
        let listed = problems.take(list).unwrap_or_default();

        let mut archives = settings.archives();
        if let Some(language) = &options.language {
            archives.language.clone_from(language);
        }
        let mut files = Files::new(&data);
        let add_ons = if settings.group::<AtStart>().add_ons_first { &ADD_ONS[..] } else { &[] };
        let creations: Vec<&str> = listed.iter().map(|name| &**name).filter(|name| files.exists(name)).collect();
        let plugins: Vec<&str> = creations.iter().copied().chain(turned_on(&chosen)).collect();
        files.add_all(&archives, add_ons, &plugins)?;

        let order = put_in_order(find_plugins(&data, &mut problems)?, &creations, &chosen, &data, &mut problems)?;
        for plugin in order.plugins().iter().filter(|plugin| plugin.slot != Slot::Normal(0)) {
            files.add_plugin(&archives, &plugin.name);
        }
        problems.0.extend(files.problems().iter().map(ToString::to_string));
        let creations = creations.into_iter().map(ToOwned::to_owned).collect();
        let (files, problems, language) = (Arc::new(files), problems.0, archives.language);
        Ok(Self { settings, files, order, creations, problems, data, language })
    }

    /// The folder of the game, in which its program is.
    pub fn folder(&self) -> &Path {
        self.data.parent().unwrap_or(&self.data)
    }

    /// The folder of plugins and archives.
    pub fn data(&self) -> &Path {
        &self.data
    }

    /// The texts of a plugin that has them in files of their own.
    fn texts(&mut self, plugin: &Plugin) -> Option<Texts> {
        if !plugin.header.localized {
            return None;
        }
        // The original cannot do without the files of the language that is chosen.
        let language = self.language.clone();
        let texts = self.texts_in(&plugin.name, &language).or_else(|| self.texts_in(&plugin.name, "en"));
        if texts.is_none() {
            self.problems.push(format!("{}: it has no texts", self.data.join(&plugin.name).display()));
        }
        texts
    }

    /// The texts of a plugin in a language. Nothing is found if there is none of the three files.
    fn texts_in(&mut self, plugin: &str, language: &str) -> Option<Texts> {
        let name = plugin.rsplit_once('.').map_or(plugin, |(name, _)| name);
        let mut count = 0;
        let mut read = |extension, ends| {
            let path = format!(r"Strings\{name}_{language}.{extension}");
            let Ok(data) = self.files.read(&path) else { return StringTable::default() };
            count += 1;
            StringTable::read(&data, ends).unwrap_or_else(|error| {
                self.problems.push(format!("{path}: {error}"));
                StringTable::default()
            })
        };
        let texts = Texts {
            names: read("strings", TextEnds::Zero),
            descriptions: read("dlstrings", TextEnds::Size),
            speech: read("ilstrings", TextEnds::Size),
        };
        (count > 0).then_some(texts)
    }
}

impl Game {
    /// Loads what the player has chosen. What cannot be loaded is among the [problems](Installed::problems).
    pub fn load(options: &Options) -> Result<Self> {
        let mut installed = Installed::find(options)?;
        let (mut contents, mut last_about) = (HashMap::new(), HashMap::new());
        let mut forms = Forms::default();
        for (place, plugin) in installed.order.clone().plugins().iter().enumerate() {
            let path = installed.data.join(&plugin.name);
            let texts = installed.texts(plugin);
            let content = fs::read(&path).with_context(|| path.display().to_string())?;
            match forms.load(plugin, &content, texts.as_ref()) {
                Ok(()) => {
                    last_about.extend(people(plugin, &content)?.into_iter().map(|person| (person, place)));
                    contents.insert(plugin.name.clone(), content);
                }
                Err(error) => {
                    installed.problems.push(format!("{}: {error}. The rest of it is left out", path.display()));
                }
            }
        }
        Ok(Self { forms: Arc::new(forms), installed, contents, last_about })
    }

    /// Where the contents of cells are in the plugins. They are read from the disk when the player comes near.
    pub fn records(&self) -> Result<CellRecords> {
        let mut records = CellRecords::default();
        for (plugin, contents) in self.plugins() {
            let path = self.installed.data.join(&plugin.name);
            let file = File::open(&path).with_context(|| path.display().to_string())?;
            let added = records.add(plugin, contents, Box::new(Mutex::new(file)), &self.forms);
            added.with_context(|| path.display().to_string())?;
        }
        Ok(records)
    }

    /// The plugin that made somebody, and the last one that changed them, or else the same.
    pub fn plugins_of(&self, person: FormId) -> Option<[&Plugin; 2]> {
        let plugins = self.installed.order.plugins();
        let made_by = plugins.iter().find(|plugin| plugin.slot.form_id(person.0) == person)?;
        Some([made_by, plugins.get(*self.last_about.get(&person)?)?])
    }

    /// The plugins in their order, with their contents. Broken ones are left out.
    pub fn plugins(&self) -> impl Iterator<Item = (&Plugin, &[u8])> {
        let plugins = self.installed.order.plugins().iter();
        plugins.filter_map(|plugin| Some((plugin, &**self.contents.get(&plugin.name)?)))
    }
}

/// Lines about what was left out.
struct Problems(Vec<String>);

impl Problems {
    fn add(&mut self, problem: impl ToString) {
        self.0.push(problem.to_string());
    }

    /// Takes what is there and remembers what is wrong.
    fn take<T, E: Into<anyhow::Error>>(&mut self, result: Result<T, E>) -> Option<T> {
        result.map_err(|error| self.add(format!("{:#}", error.into()))).ok()
    }
}

/// The `Data` folder of the game, in the folder that somebody names or where the game is found.
fn find_data(named: Option<&Path>) -> Result<PathBuf> {
    let Some(named) = named else {
        let game = find_game().context("cannot find Fallout 4. Name its Data folder")?;
        return data_folder(&game).context("the game has no Data folder");
    };
    // The folder above counts as well, which a relative path may not have. Links stay, as they can lead elsewhere.
    let folder = path::absolute(named).with_context(|| named.display().to_string())?;
    let data = data_folder(&folder).unwrap_or(folder);
    if !Files::new(&data).exists(MAIN) {
        bail!("{}: there is no {MAIN}", data.display());
    }
    Ok(data)
}

/// The names with a star in `Plugins.txt`.
fn turned_on(chosen: &str) -> impl Iterator<Item = &str> {
    chosen.lines().filter_map(|line| line.strip_prefix('*'))
}

/// The plugins in the `Data` folder, as far as they can be read.
fn find_plugins(data: &Path, problems: &mut Problems) -> Result<Vec<Found>> {
    let entries = fs::read_dir(data).with_context(|| data.display().to_string())?;
    let mut names: Vec<_> = entries.filter_map(|entry| entry.ok()?.file_name().into_string().ok()).collect();
    names.retain(|name| {
        let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
        ["esm", "esp", "esl"].iter().any(|known| known.eq_ignore_ascii_case(extension))
    });
    // Windows gives them in this order, which counts if two were changed at the same time.
    names.sort_by_key(|name| name.to_ascii_uppercase());
    let mut found = Vec::new();
    for name in names {
        let path = data.join(&name);
        let plugin = path.metadata().map_err(anyhow::Error::from).and_then(|file| {
            // The original skips empty files without a word.
            let header = if file.len() > 0 && file.is_file() { Some(read_header(&path)?) } else { None };
            Ok(header.map(|header| (file.modified(), header)))
        });
        if let Some(Some((written, header))) = problems.take(plugin.with_context(|| path.display().to_string())) {
            found.push(Found { name, written: written?, header });
        }
    }
    Ok(found)
}

/// What a plugin says about itself, without reading all of it.
fn read_header(path: &Path) -> Result<Header> {
    /// The tag of a record, how long it is, and 16 bytes more.
    const START: u64 = 24;
    let mut file = File::open(path)?;
    let mut data = Vec::new();
    file.by_ref().take(START).read_to_end(&mut data)?;
    if let Some(&size) = data.get(4..).and_then(|rest| rest.first_chunk()) {
        file.take(u32::from_le_bytes(size).into()).read_to_end(&mut data)?;
    }
    Ok(plugin::read(&data)?.0)
}

/// Chooses the plugins to load, and leaves out those that cannot be loaded and what builds on them.
///
/// The original loads nothing at all if one of them needs a plugin that in turn needs one that is not there, or if all
/// that are chosen are for a newer version of the game.
fn put_in_order(
    mut found: Vec<Found>,
    creations: &[&str],
    chosen: &str,
    data: &Path,
    problems: &mut Problems,
) -> Result<LoadOrder> {
    let mut left_out = Vec::new();
    let has_main = |order: &LoadOrder| order.plugins().iter().any(|plugin| plugin.name.eq_ignore_ascii_case(MAIN));
    let with_main = format!("{chosen}\n*{MAIN}\n");
    let mut wanted = chosen;
    let order = loop {
        let (plugin, reason) = match LoadOrder::new(found.clone(), creations, wanted) {
            Ok(order) if has_main(&order) => break order,
            Ok(_) if wanted == with_main => bail!("{}: it cannot be loaded", data.join(MAIN).display()),
            Ok(_) => {
                wanted = &with_main;
                continue;
            }
            Err(LoadOrderError::MissingMaster { plugin, master }) => {
                let reason = format!("it needs {master}, which is not there or cannot be loaded");
                (plugin, reason)
            }
            Err(LoadOrderError::Circle(plugin)) => (plugin, "it builds on itself".to_owned()),
            Err(error @ LoadOrderError::TooMany) => return Err(error.into()),
        };
        found.retain(|other| other.name != plugin);
        problems.add(format!("{}: {reason}", data.join(&plugin).display()));
        left_out.push(plugin);
    };
    let is_known = |name: &str| {
        let loaded = order.plugins().iter().map(|plugin| &plugin.name);
        loaded.chain(&left_out).any(|known| known.eq_ignore_ascii_case(name))
    };
    let mut seen = HashSet::new();
    for name in turned_on(chosen).filter(|name| !is_known(name) && seen.insert(name.to_ascii_lowercase())) {
        let reason = match found.iter().find(|plugin| plugin.name.eq_ignore_ascii_case(name)) {
            None => "Plugins.txt turns it on, but it is not there or cannot be read".to_owned(),
            Some(plugin) => {
                let is_there = |name: &&String| found.iter().any(|other| other.name.eq_ignore_ascii_case(name));
                plugin.header.masters.iter().find(|name| !is_there(name)).map_or_else(
                    || "it is for a newer version of the game".to_owned(),
                    |master| format!("it needs {master}, which is not there or cannot be loaded"),
                )
            }
        };
        problems.add(format!("{}: {reason}", data.join(name).display()));
    }
    Ok(order)
}

/// Everybody of whom a plugin says something.
fn people(plugin: &Plugin, content: &[u8]) -> f4_formats::Result<Vec<FormId>> {
    let mut people = Vec::new();
    for item in plugin::read(content)?.1 {
        if let Item::Group(Group { kind: GroupKind::Type(Person::TAG), items, .. }) = item? {
            for item in items {
                match item? {
                    Item::Record(record) if record.flags & Record::IGNORED == 0 => {
                        people.push(plugin.form_id(record.id));
                    }
                    Item::Record(_) | Item::Group(_) => {}
                }
            }
        }
    }
    Ok(people)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;

    /// A folder for one test, which is deleted at the end.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("f4-load-{}-{name}", std::process::id()));
            fs::create_dir_all(&folder).unwrap();
            // The system's folder for temporary files can be behind a link.
            Self(folder.canonicalize().unwrap())
        }

        fn write(&self, path: &str, data: impl AsRef<[u8]>) {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        }

        /// Writes a plugin without forms into `Data`, which was changed in this second of 1970.
        fn plugin(&self, name: &str, second: u64, version: f32, masters: &[&str]) {
            let mut fields = [&b"HEDR\x0c\0"[..], &version.to_le_bytes(), &[0; 8]].concat();
            for master in masters {
                fields
                    .extend([b"MAST", &(master.len() as u16 + 1).to_le_bytes()[..], master.as_bytes(), b"\0"].concat());
                fields.extend(b"DATA\x08\0\0\0\0\0\0\0\0\0");
            }
            let size = (fields.len() as u32).to_le_bytes();
            self.write(&format!("game/Data/{name}"), [&b"TES4"[..], &size, &[0; 16], &fields].concat());
            let file = File::options().write(true).open(self.0.join("game/Data").join(name)).unwrap();
            file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(second)).unwrap();
        }

        /// Adds people to a plugin that is there.
        fn people(&self, plugin: &str, people: &[u32]) {
            let path = self.0.join("game/Data").join(plugin);
            let people = people.iter().flat_map(|id| [&b"NPC_"[..], &[0; 8], &id.to_le_bytes(), &[0; 8]].concat());
            let people: Vec<u8> = people.collect();
            let size = (people.len() as u32 + 24).to_le_bytes();
            let group = [&b"GRUP"[..], &size, b"NPC_", &[0; 12], &people].concat();
            fs::write(&path, [fs::read(&path).unwrap(), group].concat()).unwrap();
        }

        fn options(&self) -> Options {
            let player = self.0.join("player");
            fs::create_dir_all(&player).unwrap();
            Options {
                data: Some(self.0.join("game")),
                settings: Some(player.clone()),
                plugins: Some(player),
                language: None,
            }
        }

        /// The names of the plugins that are loaded, and the problems without those of archives that the settings name.
        fn find(&self) -> (Vec<String>, Vec<String>) {
            let Installed { order, problems, .. } = Installed::find(&self.options()).unwrap();
            let names = order.plugins().iter().map(|plugin| plugin.name.clone()).collect();
            let start = format!("{}/", self.0.join("game/Data").display());
            let problems = problems.iter().filter(|problem| !problem.ends_with("but the settings name it"));
            (names, problems.map(|problem| problem.replace(&start, "")).collect())
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            // It is only in the way if this fails.
            _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn loads_what_is_chosen() {
        let folder = Folder::new("chosen");
        folder.plugin(MAIN, 9, 1.0, &[]);
        folder.plugin("DLCCoast.esm", 8, 1.0, &[MAIN]);
        folder.plugin("ccOne.esl", 7, 1.0, &[MAIN]);
        folder.plugin("Off.esp", 1, 1.0, &[MAIN]);
        folder.plugin("b.esp", 2, 1.0, &["fallout4.esm"]);
        folder.plugin("A.ESP", 3, 1.0, &[MAIN, "late.esm"]);
        folder.plugin("late.esm", 4, 1.0, &[MAIN]);
        folder.write("game/Data/empty.esp", "");
        folder.write("game/fallout4.ccc", "ccone.ESL\r\nccgone.esl\r\n");
        folder.write("player/plugins.txt", "# mine\r\n*a.esp\r\nOff.esp\r\n*b.esp\r\n");
        let (names, problems) = folder.find();
        assert_eq!(names, [MAIN, "DLCCoast.esm", "ccOne.esl", "late.esm", "A.ESP", "b.esp"]);
        assert_eq!(problems, [""; 0]);
    }

    #[test]
    fn what_is_missing_or_broken_does_not_stop_the_rest() {
        let folder = Folder::new("missing");
        folder.plugin(MAIN, 0, 1.0, &[]);
        folder.plugin("DLCCoast.esm", 0, 1.0, &["gone.esm"]);
        folder.plugin("direct.esp", 1, 1.0, &[MAIN, "Gone.esm"]);
        folder.plugin("between.esm", 2, 1.0, &["gone.esm"]);
        folder.plugin("indirect.esp", 3, 1.0, &["between.esm"]);
        folder.plugin("new.esp", 4, 1.1, &[MAIN]);
        folder.plugin("fine.esp", 5, 1.0, &[MAIN]);
        folder.plugin("one.esm", 6, 1.0, &["two.esm"]);
        folder.plugin("two.esm", 7, 1.0, &["one.esm"]);
        folder.write("game/Data/broken.esp", "TES4\x30\0\0\0");
        folder.write("game/Data/fine - main.ba2", "BTDX");
        let chosen = ["direct", "indirect", "new", "gone", "broken", "fine"];
        folder.write("player/Plugins.txt", chosen.map(|name| format!("*{name}.esp\n")).concat());
        let (names, problems) = folder.find();
        assert_eq!(names, [MAIN, "fine.esp"]);
        let expected = [
            ("broken.esp", ""),
            ("one.esm", "it builds on itself"),
            ("DLCCoast.esm", "it needs gone.esm, "),
            ("between.esm", "it needs gone.esm, "),
            ("indirect.esp", "it needs between.esm, "),
            ("direct.esp", "it needs Gone.esm, "),
            ("new.esp", "it is for a newer version"),
            ("gone.esp", "Plugins.txt turns it on, but it is not there"),
            ("broken.esp", "Plugins.txt turns it on, but it is not there"),
            ("fine - main.ba2", ""),
        ];
        for (name, reason) in expected {
            let start = format!("{name}: {reason}");
            assert!(problems.iter().any(|problem| problem.starts_with(&start)), "{start} is not in {problems:#?}");
        }
        assert_eq!(problems.len(), expected.len(), "{problems:#?}");
    }

    #[test]
    fn of_plugins_with_the_same_time_the_last_name_is_first() {
        let folder = Folder::new("times");
        folder.plugin(MAIN, 0, 1.0, &[]);
        for name in ["one.esm", "Two.esm", "ccCreation.esl"] {
            folder.plugin(name, 5, 1.0, &[MAIN]);
        }
        folder.plugin("mod.esp", 5, 1.0, &["one.esm", "two.esm"]);
        folder.write("game/Fallout4.ccc", "cccreation.esl\n");
        // Creations come first, whatever `Plugins.txt` says.
        folder.write("player/Plugins.txt", "*mod.esp\n*ccCreation.esl\n");
        assert_eq!(folder.find().0, [MAIN, "ccCreation.esl", "Two.esm", "one.esm", "mod.esp"]);
    }

    #[test]
    fn the_last_plugin_about_somebody_counts() {
        let folder = Folder::new("people");
        folder.plugin(MAIN, 0, 1.0, &[]);
        folder.people(MAIN, &[0x900, 0x901]);
        folder.plugin("one.esp", 1, 1.0, &[MAIN]);
        folder.people("one.esp", &[0x900, 0x0100_0900]);
        folder.plugin("two.esp", 2, 1.0, &[MAIN]);
        folder.people("two.esp", &[0x900]);
        folder.write("player/Plugins.txt", "*one.esp\n*two.esp\n");
        let game = Game::load(&folder.options()).unwrap();
        let plugins = |id| game.plugins_of(FormId(id)).map(|plugins| plugins.map(|plugin| &*plugin.name));
        assert_eq!(plugins(0x900), Some([MAIN, "two.esp"]));
        assert_eq!(plugins(0x901), Some([MAIN; 2]));
        assert_eq!(plugins(0x0100_0900), Some(["one.esp"; 2]));
        assert_eq!(plugins(0x902), None);
    }

    #[test]
    fn the_main_plugin_is_always_loaded() {
        let folder = Folder::new("main");
        folder.plugin(MAIN, 0, 1.0, &[]);
        folder.plugin("new.esp", 1, 1.1, &[MAIN]);
        folder.write("player/Plugins.txt", "*new.esp\n");
        assert_eq!(folder.find().0, [MAIN]);
    }

    #[test]
    fn options_win_over_files() {
        let folder = Folder::new("options");
        folder.plugin(MAIN, 0, 1.0, &[]);
        folder.write("player/Fallout4.ini", "[General]\nsLanguage=de\n");
        folder.write("player/Fallout4Prefs.ini", "[Display]\niSize W=800\n");
        let installed = Installed::find(&folder.options()).unwrap();
        assert_eq!(installed.language, "de");
        assert_eq!(installed.settings.group::<WindowSettings>().width, 800);
        let installed = Installed::find(&Options { language: Some("fr".into()), ..folder.options() }).unwrap();
        assert_eq!(installed.language, "fr");
    }

    #[test]
    fn texts_are_in_the_language_or_else_english() {
        let folder = Folder::new("texts");
        folder.plugin(MAIN, 0, 1.0, &[]);
        let table = |text: &str| {
            [1, text.len() as u32 + 1, 7, 0]
                .iter()
                .flat_map(|number| number.to_le_bytes())
                .chain(text.bytes())
                .chain([0])
                .collect::<Vec<u8>>()
        };
        folder.write("game/Data/Strings/One_en.strings", table("one"));
        folder.write("game/Data/Strings/One_de.STRINGS", table("eins"));
        folder.write("game/Data/Strings/Two_en.strings", table("two"));
        folder.write("game/Data/Strings/Two_de.dlstrings", "");
        folder.write("game/Data/Strings/Three_en.strings", table("three"));
        let mut installed = Installed::find(&Options { language: Some("de".into()), ..folder.options() }).unwrap();
        installed.problems.clear();
        let mut name = |plugin: &str, localized| {
            let header = Header { localized, ..Header::default() };
            let plugin = Plugin { name: plugin.into(), header, slot: Slot::Normal(0), masters: Vec::new() };
            installed.texts(&plugin).map(|texts| texts.names.get(7).unwrap_or_default().to_owned())
        };
        assert_eq!(name("One.esm", true).as_deref(), Some("eins"));
        assert_eq!(name("One.esm", false), None);
        // One file of the language is enough to take it, and a broken one is a problem.
        assert_eq!(name("Two.esm", true).as_deref(), Some(""));
        assert_eq!(name("three.esp", true).as_deref(), Some("three"));
        assert_eq!(name("Four.esp", true), None);
        assert_eq!(installed.problems.len(), 2);
        assert!(installed.problems[0].starts_with(r"Strings\Two_de.dlstrings: "));
        assert!(installed.problems[1].ends_with("Four.esp: it has no texts"));
    }

    #[test]
    fn without_the_game_there_is_an_error() {
        let folder = Folder::new("nothing");
        let problem = |folder: &Folder| Installed::find(&folder.options()).err().unwrap().to_string();
        folder.write("game/Data/other.esm", "");
        assert!(problem(&folder).ends_with("game/Data: there is no Fallout4.esm"));
        folder.plugin(MAIN, 0, 2.0, &[]);
        assert!(problem(&folder).ends_with("Fallout4.esm: it cannot be loaded"));
    }
}
