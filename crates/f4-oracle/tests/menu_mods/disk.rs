//! Folders with made-up mods, and what the game does with files.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    env,
    ffi::{c_char, c_int, c_void},
    fs,
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, SystemTime},
};

use f4_core::random::Random;
use f4_forms::load_order::{ADD_ONS, MAIN};

use super::world::{Address, set, text_at};

/// A creation that `Fallout4.ccc` lists.
pub const CREATION: &str = "cc1.esl";

/// A made-up plugin.
#[derive(Clone, Debug)]
pub struct Plugin {
    pub name: String,
    pub masters: Vec<String>,
}

impl Plugin {
    pub fn is_master(&self) -> bool {
        !self.name.ends_with(".esp")
    }

    /// The file: a header, and then something that has no meaning.
    pub fn contents(&self) -> Vec<u8> {
        let mut fields = b"HEDR\x0c\0\0\0\x80\x3f\0\0\0\0\0\0\0\0".to_vec();
        for master in &self.masters {
            fields.extend(b"MAST");
            fields.extend((master.len() as u16 + 1).to_le_bytes());
            fields.extend(master.as_bytes());
            fields.push(0);
        }
        let front = [u32::from_le_bytes(*b"TES4"), fields.len() as u32, u32::from(self.is_master()), 0, 0, 0];
        [front.iter().flat_map(|number| number.to_le_bytes()).collect(), fields].concat()
    }
}

/// Everything that is in the folder of a made-up game.
#[derive(Clone, Debug)]
pub struct Mods {
    /// The plugins in the order of their names, also those of the game.
    pub plugins: Vec<Plugin>,
    /// The other files by their paths.
    files: BTreeMap<String, Vec<u8>>,
}

impl Mods {
    /// Only these plugins besides that of the game, and a `Plugins.txt`.
    pub fn new(mods: &[(&str, &[&str])], chosen: &str) -> Self {
        let plugin = |&(name, masters): &(&str, &[&str])| Plugin {
            name: name.into(),
            masters: masters.iter().map(|&master| master.into()).collect(),
        };
        let plugins: Vec<_> = [(MAIN, &[][..])].iter().chain(mods).map(plugin).collect();
        let files = plugins.iter().map(|plugin| (format!("game/Data/{}", plugin.name), plugin.contents()));
        let choice = ("player/Plugins.txt".to_owned(), chosen.as_bytes().to_vec());
        Self { files: files.chain([choice]).collect(), plugins }
    }
}

/// Mods with all that can be special about them.
pub fn any_mods(random: &mut Random) -> Mods {
    let official = |name: &str| Plugin { name: name.into(), masters: vec![MAIN.into()] };
    let mut plugins = vec![Plugin { name: MAIN.into(), masters: Vec::new() }];
    plugins.extend([ADD_ONS[2], ADD_ONS[0], CREATION].map(official));
    let mut files = BTreeMap::new();
    let mut listed = Vec::new();
    for number in 0..1 + random.below(9) {
        let extension = ["esm", "esp", "esp", "esl"][random.below(4) as usize];
        // Names in other orders than the numbers.
        let base = format!("{}Mod{number}", ["a", "B", "c"][random.below(3) as usize]);
        let name = format!("{base}.{extension}");
        // A master that builds on another plugin changes its place each time that the game reads the order.
        let usable: Vec<_> = plugins.iter().filter(|plugin| extension == "esp" || plugin.is_master()).collect();
        let count = random.below(4);
        let any = |_| usable[random.below(usable.len() as u32) as usize].name.to_uppercase();
        let mut masters: Vec<_> = (0..count).map(any).collect();
        // What needs nothing has a test of its own.
        if masters.is_empty() || random.below(10) != 0 {
            masters.insert(0, MAIN.into());
        }
        if random.below(8) == 0 {
            masters.push("gone.esm".into());
        }
        for (kind, size) in [(" - Main.ba2", 30), (" - Textures.ba2", 40), (".ini", 3)] {
            if random.below(3) == 0 {
                files.insert(format!("game/Data/{base}{kind}"), vec![b'x'; size]);
            }
        }
        if random.below(3) == 0 {
            listed.push((name.clone(), base));
        }
        plugins.push(Plugin { name, masters });
    }
    for (number, mods) in listed.chunks(2).enumerate() {
        let mut paths = Vec::new();
        for (name, base) in mods {
            let texture = format!("Data/Textures/{base}.dds");
            files.insert(format!("game/{texture}"), vec![b't'; 5]);
            paths.extend([
                format!("Data/{name}"),
                texture,
                format!("data/{base} - main.ba2"),
                format!("Data/{base}.gone"),
            ]);
        }
        let manifest = paths.iter().flat_map(|path| [&(path.len() as u16).to_le_bytes()[..], path.as_bytes()].concat());
        files.insert(format!("game/Mods/{number}-7.manifest"), manifest.collect());
    }
    files.insert("game/Data/other.txt".into(), b"stays".to_vec());
    files.insert("game/Fallout4.ccc".into(), format!("{CREATION}\r\nccGone.esl\r\n").into_bytes());
    if random.below(8) != 0 {
        files.insert("player/Plugins.txt".into(), any_choice(random, &plugins).into_bytes());
    }
    plugins.sort_by_key(|plugin| plugin.name.to_ascii_uppercase());
    for plugin in &plugins {
        files.insert(format!("game/Data/{}", plugin.name), plugin.contents());
    }
    Mods { plugins, files }
}

/// A `Plugins.txt` that somebody may have written.
fn any_choice(random: &mut Random, plugins: &[Plugin]) -> String {
    let mut text = String::new();
    for _ in 0..random.below(16) {
        let name = &plugins[random.below(plugins.len() as u32) as usize].name;
        text += &match random.below(8) {
            0 => "# Mod1.esp\n".to_owned(),
            1 => "*unknown.esp\r\n".to_owned(),
            2 => format!("{name}\n"),
            3 => format!("*{}\r\n", name.to_lowercase()),
            _ => format!("*{name}\n"),
        };
    }
    text
}

/// A folder that is deleted at the end. Its path has neither `-` nor `.`, which the game looks for in paths.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(mods: &Mods) -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let folder = Self(env::temp_dir().join(format!("f4mods{}x{number}", process::id())));
        fs::create_dir_all(folder.0.join("player")).unwrap();
        for (path, contents) in &mods.files {
            let path = folder.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, contents).unwrap();
            // The time says in which order plugins come that nobody has put in one.
            let file = fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1000)).unwrap();
        }
        folder
    }

    /// All files with their contents.
    pub fn contents(&self) -> BTreeMap<String, Vec<u8>> {
        let (mut found, mut folders) = (BTreeMap::new(), vec![self.0.clone()]);
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let name = path.strip_prefix(&self.0).unwrap().to_str().unwrap().to_owned();
                    found.insert(name, fs::read(path).unwrap());
                }
            }
        }
        found
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // It is only in the way if this fails.
        _ = fs::remove_dir_all(&self.0);
    }
}

thread_local! {
    /// The folder of the original.
    static ROOT: RefCell<PathBuf> = RefCell::default();
    /// Files and folders that the original has opened, by the address of its object.
    static OPEN: RefCell<HashMap<usize, Open>> = RefCell::default();
}

/// Something that the original has opened.
enum Open {
    File { path: PathBuf, position: usize },
    Folder(Vec<PathBuf>),
}

/// Says where the original has its files.
pub fn set_root(root: &Path) {
    ROOT.set(root.to_owned());
    OPEN.take();
}

/// Where a file of the original is. On Windows, upper and lower case are the same.
fn place_of(path: *const c_char) -> PathBuf {
    let path = text_at(path).replace('\\', "/");
    let root = ROOT.with_borrow(Clone::clone);
    if path.to_ascii_lowercase().ends_with("plugins.txt") {
        return root.join("player/Plugins.txt");
    }
    let Some(names) = path.strip_prefix(root.to_str().unwrap()) else {
        panic!("the game wants {path}");
    };
    names.split('/').filter(|name| !name.is_empty()).fold(root, |folder, name| {
        let entries = fs::read_dir(&folder).into_iter().flatten().map(|entry| entry.unwrap());
        let found =
            entries.filter(|entry| entry.file_name().eq_ignore_ascii_case(name)).map(|entry| entry.path()).min();
        found.unwrap_or_else(|| folder.join(name))
    })
}

/// The contents and the position of an open file.
fn with_file<R>(object: usize, action: impl FnOnce(&Path, &mut usize) -> R) -> R {
    OPEN.with_borrow_mut(|open| match open.get_mut(&object) {
        Some(Open::File { path, position }) => action(path, position),
        _ => panic!("no open file"),
    })
}

/// The only number that `fopen_s` gives here.
const STREAM: usize = 1;

const GOOD: u32 = 0;
const BAD: u32 = 1;

extern "win64" fn attributes(path: *const c_char) -> u32 {
    const NO_FILE: u32 = u32::MAX;
    if place_of(path).exists() { 0 } else { NO_FILE }
}

extern "win64" fn set_attributes(_: *const c_char, _: u32) -> c_int {
    1
}

extern "win64" fn open_text(file: &mut usize, name: *const c_char, _mode: *const c_char) -> c_int {
    let path = place_of(name);
    if !path.exists() {
        *file = 0;
        return 2;
    }
    OPEN.with_borrow_mut(|open| open.insert(STREAM, Open::File { path, position: 0 }));
    *file = STREAM;
    0
}

/// As `fgets` of Microsoft's library for a file of text: the end of a line is one letter.
extern "win64" fn read_line(to: *mut u8, room: c_int, file: usize) -> *mut u8 {
    with_file(file, |path, position| {
        let contents = fs::read(path).unwrap();
        let rest = &contents[*position..];
        if rest.is_empty() {
            return std::ptr::null_mut();
        }
        let end = rest.iter().position(|&letter| letter == b'\n').map_or(rest.len(), |end| end + 1);
        assert!(end < room as usize, "the lines here are short");
        *position += end;
        let line: Vec<u8> = rest[..end].iter().copied().filter(|&letter| letter != b'\r').chain([0]).collect();
        // SAFETY: the caller has this much room.
        unsafe { to.copy_from(line.as_ptr(), line.len()) };
        to
    })
}

extern "win64" fn close_text(file: usize) -> c_int {
    OPEN.with_borrow_mut(|open| open.remove(&file));
    0
}

/// The constructor of `BSSystemFile`. The object begins with its state.
extern "win64" fn open_file(file: Address, path: *const c_char, access: u32) -> Address {
    const READ_ONLY: u32 = 0;
    let path = place_of(path);
    if access != READ_ONLY {
        fs::write(&path, "").unwrap();
    }
    set(file, 0, if path.is_file() { GOOD } else { BAD });
    OPEN.with_borrow_mut(|open| open.insert(file as usize, Open::File { path, position: 0 }));
    file
}

extern "win64" fn read(file: Address, to: *mut u8, size: u32, count: &mut u64) -> u32 {
    with_file(file as usize, |path, position| {
        let contents = fs::read(path).unwrap();
        let rest = &contents[*position..];
        let rest = &rest[..rest.len().min(size as usize)];
        *position += rest.len();
        // SAFETY: the caller has room for `size` bytes.
        unsafe { to.copy_from(rest.as_ptr(), rest.len()) };
        *count = rest.len() as u64;
    });
    GOOD
}

extern "win64" fn write(file: Address, data: *const u8, size: u32, count: &mut u64) -> u32 {
    // SAFETY: the caller has this much data.
    let data = unsafe { std::slice::from_raw_parts(data, size as usize) };
    with_file(file as usize, |path, _| fs::write(path, [&fs::read(path).unwrap(), data].concat()).unwrap());
    *count = size.into();
    GOOD
}

extern "win64" fn to_start(file: Address) -> u32 {
    with_file(file as usize, |_, position| *position = 0);
    GOOD
}

extern "win64" fn size_of_file(file: Address, size: &mut u64) -> u32 {
    with_file(file as usize, |path, _| *size = path.metadata().unwrap().len());
    GOOD
}

extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn close(object: Address) {
    OPEN.with_borrow_mut(|open| open.remove(&(object as usize)));
}

extern "win64" fn delete(path: *const c_char) -> u32 {
    if fs::remove_file(place_of(path)).is_ok() { GOOD } else { BAD }
}

extern "win64" fn exists(_finder: usize, path: *const c_char) -> u32 {
    place_of(path).exists().into()
}

/// Where `BSSystemDir` has its state, and what Windows says about a file.
mod folder {
    pub const ATTRIBUTES: usize = 0x110;
    pub const NAME: usize = 0x13c;
    pub const STATE: usize = 0x254;
}

extern "win64" fn open_folder(object: Address, path: *const c_char) -> Address {
    let entries = fs::read_dir(place_of(path));
    set(object, folder::STATE, if entries.is_ok() { GOOD } else { BAD });
    let mut entries: Vec<_> = entries.into_iter().flatten().map(|entry| entry.unwrap().path()).collect();
    // The next one is taken from the end. Windows gives them by their names.
    entries.sort_by_key(|path| std::cmp::Reverse(path.to_str().unwrap().to_ascii_uppercase()));
    OPEN.with_borrow_mut(|open| open.insert(object as usize, Open::Folder(entries)));
    object
}

extern "win64" fn next_entry(object: Address, is_done: &mut bool) -> u32 {
    const FILE: u32 = 0x20;
    const DIRECTORY: u32 = 0x10;
    let next = OPEN.with_borrow_mut(|open| match open.get_mut(&(object as usize)) {
        Some(Open::Folder(entries)) => entries.pop(),
        _ => panic!("no open folder"),
    });
    *is_done = next.is_none();
    if let Some(path) = next {
        set(object, folder::ATTRIBUTES, if path.is_dir() { DIRECTORY } else { FILE });
        for (index, letter) in path.file_name().unwrap().to_str().unwrap().bytes().chain([0]).enumerate() {
            set(object, folder::NAME + index, letter);
        }
    }
    GOOD
}

/// What the original asks Windows, by the place in its table of imports.
pub fn imports() -> [(usize, *const c_void); 5] {
    [
        (0x1_42c1_7520, attributes as *const c_void),
        (0x1_42c1_7518, set_attributes as *const c_void),
        (0x1_42c1_7fe8, open_text as *const c_void),
        (0x1_42c1_8000, read_line as *const c_void),
        (0x1_42c1_8008, close_text as *const c_void),
    ]
}

/// The original's own functions for files and folders.
pub fn functions() -> [(usize, *const c_void); 12] {
    [
        // `BSSystemFile`: the constructor, `DoRead`, `DoWrite`, `DoSeek`, `DoFlush`, its size, the destructor, and
        // `DeleteFileA`.
        (0x1_41b4_6f50, open_file as *const c_void),
        (0x1_41b4_77e0, read as *const c_void),
        (0x1_41b4_7920, write as *const c_void),
        (0x1_41b4_7a60, to_start as *const c_void),
        (0x1_41b4_7b50, nothing as *const c_void),
        (0x1_41b4_7b00, size_of_file as *const c_void),
        (0x1_41b4_6fa0, close as *const c_void),
        (0x1_41b4_74c0, delete as *const c_void),
        // `FileFinder::Exist`
        (0x1_41b4_f6e0, exists as *const c_void),
        // `BSSystemDir`: the constructor, `NextEntry` and the destructor.
        (0x1_41b5_6a10, open_folder as *const c_void),
        (0x1_41b5_6b40, next_entry as *const c_void),
        (0x1_41b5_6a40, close as *const c_void),
    ]
}
