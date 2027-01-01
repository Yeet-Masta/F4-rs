//! A made-up disk, which the game reads through the functions of Windows, and our own code in a real folder.

use std::{
    collections::BTreeMap,
    env,
    ffi::{c_char, c_int, c_void},
    fs::{self, File},
    path::PathBuf,
    process, ptr,
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, SystemTime},
};

use f4_oracle::game::{Game, text};
use f4_platform::settings::ini::IniFile;

/// Where the game is, for its own code.
const GAME: &str = r"C:\GAME\";

/// Files have handles from here on, and searches from twice this on.
const HANDLES: usize = 0x1000_0000;

/// A file of the folder of the game. Its path has backslashes.
#[derive(Clone, Debug)]
pub struct Entry {
    pub path: String,
    pub data: Vec<u8>,
    /// The second of 1970 in which it was changed.
    pub second: u32,
}

impl Entry {
    /// The same time as Windows counts it: in steps of 100 nanoseconds since 1601.
    fn time(&self) -> u64 {
        const YEAR_1970: u64 = 116_444_736_000_000_000;
        YEAR_1970 + u64::from(self.second) * 10_000_000
    }
}

/// What a search finds, or what is asked about one file.
struct About {
    name: String,
    is_folder: bool,
    size: usize,
    time: u64,
}

/// What the game sees of Windows.
#[derive(Default)]
struct Disk {
    /// By path in capital letters.
    files: BTreeMap<String, Entry>,
    /// Those that end in `.ini`, by the same path.
    settings: BTreeMap<String, IniFile>,
    /// The open files, by path, and how much of each was read.
    open: Vec<(String, usize)>,
    /// What is still to be given, the next one last.
    searches: Vec<Vec<About>>,
    /// What the game has written into files with settings: file, section, name and value.
    written: Vec<[String; 4]>,
}

fn disk() -> MutexGuard<'static, Disk> {
    static DISK: Mutex<Disk> = Mutex::new(Disk {
        files: BTreeMap::new(),
        settings: BTreeMap::new(),
        open: Vec::new(),
        searches: Vec::new(),
        written: Vec::new(),
    });
    DISK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Gives the game these files in place of those that it had.
pub fn insert(files: &[Entry]) {
    let files: BTreeMap<_, _> = files.iter().map(|file| (key(&file.path), file.clone())).collect();
    let settings = files.iter().filter(|(path, _)| path.ends_with(".INI"));
    let settings = settings.map(|(path, file)| (path.clone(), IniFile::new(&file.data))).collect();
    *disk() = Disk { files, settings, ..Disk::default() };
}

/// What the game has written into files with settings since [`insert`]: file, section, name and value.
pub fn take_written() -> Vec<[String; 4]> {
    std::mem::take(&mut disk().written)
}

/// A path in the folder of the game as [`Disk`] has it.
fn key(path: &str) -> String {
    let path = path.replace('/', r"\").to_ascii_uppercase();
    let path = path.strip_prefix(GAME).unwrap_or(&path);
    path.split('\\').filter(|name| !name.is_empty() && *name != ".").collect::<Vec<_>>().join(r"\")
}

/// Whether a name fits a pattern with `*` and `?`.
fn fits(pattern: &[u8], name: &[u8]) -> bool {
    match (pattern, name) {
        ([], []) => true,
        ([b'*', pattern @ ..], _) => (0..=name.len()).any(|skipped| fits(pattern, &name[skipped..])),
        ([b'?', pattern @ ..], [_, name @ ..]) => fits(pattern, name),
        ([wanted, pattern @ ..], [letter, name @ ..]) => wanted == letter && fits(pattern, name),
        _ => false,
    }
}

// SAFETY of all stand-ins: the signatures are Microsoft's, and the game vouches for its arguments: texts end with a zero
// byte, buffers are as large as it says, and handles are those that it got.
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
mod stand_ins {
    use super::*;

    pub unsafe extern "win64" fn open(
        path: *const u8,
        _access: u32,
        _share: u32,
        _security: usize,
        _mode: u32,
        _flags: u32,
        _template: usize,
    ) -> usize {
        let path = key(&unsafe { text(path) });
        let mut disk = disk();
        if !disk.files.contains_key(&path) {
            return usize::MAX;
        }
        disk.open.push((path, 0));
        HANDLES + disk.open.len() - 1
    }

    pub unsafe extern "win64" fn read(file: usize, to: *mut u8, size: u32, count: *mut u32, at: *const u32) -> c_int {
        /// Where the position is in what Microsoft calls `OVERLAPPED`.
        const POSITION: usize = 4;

        let Disk { files, open, .. } = &mut *disk();
        let (path, position) = &mut open[file - HANDLES];
        if !at.is_null() {
            *position = unsafe { at.add(POSITION).read() } as usize;
        }
        let data = &files[path].data;
        let rest = &data[(*position).min(data.len())..];
        let rest = &rest[..rest.len().min(size as usize)];
        *position += rest.len();
        unsafe {
            to.copy_from(rest.as_ptr(), rest.len());
            if let Some(count) = count.as_mut() {
                *count = rest.len() as u32;
            }
        }
        1
    }

    pub unsafe extern "win64" fn size(file: usize, size: *mut u64) -> c_int {
        let disk = disk();
        unsafe { size.write(disk.files[&disk.open[file - HANDLES].0].data.len() as u64) };
        1
    }

    pub unsafe extern "win64" fn seek(file: usize, distance: i64, to: *mut i64, from: u32) -> c_int {
        let Disk { files, open, .. } = &mut *disk();
        let (path, position) = &mut open[file - HANDLES];
        let start = match from {
            0 => 0,
            1 => *position,
            _ => files[path].data.len(),
        };
        *position = start.strict_add_signed(distance as isize);
        if let Some(to) = unsafe { to.as_mut() } {
            *to = *position as i64;
        }
        1
    }

    pub unsafe extern "win64" fn times(file: usize, made: *mut u64, read: *mut u64, written: *mut u64) -> c_int {
        let disk = disk();
        let time = disk.files[&disk.open[file - HANDLES].0].time();
        for to in [made, read, written].into_iter().filter(|to| !to.is_null()) {
            unsafe { to.write_unaligned(time) };
        }
        1
    }

    pub unsafe extern "win64" fn is_there(path: *const u8, _mode: c_int) -> c_int {
        if disk().files.contains_key(&key(&unsafe { text(path) })) { 0 } else { -1 }
    }

    pub extern "win64" fn close(_file: usize) -> c_int {
        1
    }

    pub unsafe extern "win64" fn compare_times(left: *const u64, right: *const u64) -> c_int {
        unsafe { left.read_unaligned().cmp(&right.read_unaligned()) as c_int }
    }

    /// The only thing that goes wrong here is that a file is not there.
    pub extern "win64" fn last_error() -> u32 {
        2
    }

    /// Writes what is the same at the start of both structures about files.
    unsafe fn describe(to: *mut u8, about: &About) {
        const FOLDER: u32 = 0x10;
        const FILE: u32 = 0x20;
        const TIMES: [usize; 3] = [4, 12, 20];
        const LOW_SIZE: usize = 32;
        unsafe {
            to.write_bytes(0, LOW_SIZE + 4);
            to.cast::<u32>().write(if about.is_folder { FOLDER } else { FILE });
            for place in TIMES {
                to.add(place).cast::<u64>().write_unaligned(about.time);
            }
            to.add(LOW_SIZE).cast::<u32>().write(about.size as u32);
        }
    }

    pub unsafe extern "win64" fn attributes(path: *const u8, _level: c_int, to: *mut u8) -> c_int {
        let path = key(&unsafe { text(path) });
        let disk = disk();
        let about = match disk.files.get(&path) {
            Some(file) => About { name: path, is_folder: false, size: file.data.len(), time: file.time() },
            None if disk.files.keys().any(|file| inside(file, &path).is_some()) => {
                About { name: path, is_folder: true, size: 0, time: 0 }
            }
            None => return 0,
        };
        unsafe { describe(to, &about) };
        1
    }

    /// The rest of a path in a folder.
    fn inside<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
        if folder.is_empty() { Some(path) } else { path.strip_prefix(folder)?.strip_prefix('\\') }
    }

    unsafe fn give(to: *mut u8, about: &About) {
        const NAME: usize = 44;
        unsafe {
            describe(to, about);
            to.add(NAME).copy_from(about.name.as_ptr(), about.name.len());
            to.add(NAME + about.name.len()).write(0);
        }
    }

    pub unsafe extern "win64" fn find_first(pattern: *const u8, to: *mut u8) -> usize {
        let path = key(&unsafe { text(pattern) });
        let (folder, pattern) = path.rsplit_once('\\').unwrap_or(("", &path));
        let mut disk = disk();
        // In the order of names in capital letters, as a disk of Windows gives them.
        let mut found = BTreeMap::new();
        for (path, file) in &disk.files {
            let Some(rest) = inside(path, folder) else { continue };
            let rest = &file.path[file.path.len() - rest.len()..];
            let (name, is_folder) = rest.split_once('\\').map_or((rest, false), |(name, _)| (name, true));
            let upper = name.to_ascii_uppercase();
            if fits(pattern.as_bytes(), upper.as_bytes()) {
                let size = if is_folder { 0 } else { file.data.len() };
                found.insert(upper, About { name: name.to_owned(), is_folder, size, time: file.time() });
            }
        }
        let mut found: Vec<_> = found.into_values().rev().collect();
        let Some(first) = found.pop() else { return usize::MAX };
        unsafe { give(to, &first) };
        disk.searches.push(found);
        2 * HANDLES + disk.searches.len() - 1
    }

    pub unsafe extern "win64" fn find_next(search: usize, to: *mut u8) -> c_int {
        let Some(next) = disk().searches[search - 2 * HANDLES].pop() else { return 0 };
        unsafe { give(to, &next) };
        1
    }

    unsafe fn answer(to: *mut u8, room: usize, text: &[u8]) -> u32 {
        let length = text.len().min(room - 1);
        unsafe {
            to.copy_from(text.as_ptr(), length);
            to.add(length).write(0);
        }
        length as u32
    }

    /// Takes a path without a drive apart. The name has to have an extension.
    #[expect(clippy::too_many_arguments, reason = "the function of Microsoft has them")]
    pub unsafe extern "win64" fn split_path(
        path: *const u8,
        _drive: *mut u8,
        _drive_room: usize,
        folder: *mut u8,
        folder_room: usize,
        name: *mut u8,
        name_room: usize,
        extension: *mut u8,
        extension_room: usize,
    ) -> c_int {
        unsafe {
            let path = text(path);
            let (start, end) = path.split_at(path.rfind('.').unwrap());
            let (start, middle) = start.split_at(start.rfind('\\').map_or(0, |last| last + 1));
            answer(folder, folder_room, start.as_bytes());
            answer(name, name_room, middle.as_bytes());
            answer(extension, extension_room, end.as_bytes());
        }
        0
    }

    pub unsafe extern "win64" fn program(_module: usize, to: *mut u8, room: u32) -> u32 {
        unsafe { answer(to, room as usize, br"C:\Game\Fallout4.exe") }
    }

    pub unsafe extern "win64" fn current_folder(room: u32, to: *mut u8) -> u32 {
        unsafe { answer(to, room as usize, br"C:\Game") }
    }

    pub unsafe extern "win64" fn open_text(file: *mut usize, path: *const u8, _mode: *const c_char) -> c_int {
        let opened = unsafe { open(path, 0, 0, 0, 0, 0, 0) };
        let is_there = opened != usize::MAX;
        unsafe { file.write(if is_there { opened } else { 0 }) };
        if is_there { 0 } else { 2 }
    }

    /// For a file of text, the two letters that end a line of Windows are one.
    pub unsafe extern "win64" fn read_line(to: *mut u8, room: c_int, file: usize) -> *mut u8 {
        let Disk { files, open, .. } = &mut *disk();
        let (path, position) = &mut open[file - HANDLES];
        let Some(line) = files[path].data[*position..].split_inclusive(|&letter| letter == b'\n').next() else {
            return ptr::null_mut();
        };
        *position += line.len();
        let line = String::from_utf8_lossy(line).replace("\r\n", "\n");
        unsafe { answer(to, room as usize, line.as_bytes()) };
        to
    }

    /// What a file says, by our own reader, which the test `settings_files` compares with Windows.
    unsafe fn look_up(section: *const u8, name: *const u8, file: *const u8) -> Option<String> {
        let [section, name, file] = [section, name, file].map(|part| unsafe { text(part) });
        disk().settings.get(&key(&file))?.get(&section, &name).map(Into::into)
    }

    pub unsafe extern "win64" fn setting_text(
        section: *const u8,
        name: *const u8,
        default: *const u8,
        to: *mut u8,
        room: u32,
        file: *const u8,
    ) -> u32 {
        unsafe {
            let found = look_up(section, name, file).unwrap_or_else(|| text(default).trim_end_matches(' ').to_owned());
            answer(to, room as usize, found.as_bytes())
        }
    }

    pub unsafe extern "win64" fn write_setting(
        section: *const u8,
        name: *const u8,
        value: *const u8,
        file: *const u8,
    ) -> c_int {
        let [section, name, value, file] = [section, name, value, file].map(|part| unsafe { text(part) });
        disk().written.push([key(&file), section, name, value]);
        1
    }

    /// Reads one number, or several whole ones.
    pub unsafe extern "win64" fn scan(
        from: *const c_char,
        format: *const c_char,
        first: *mut c_void,
        second: *mut c_void,
        third: *mut c_void,
        fourth: *mut c_void,
    ) -> c_int {
        unsafe { libc::sscanf(from, format, first, second, third, fourth) }
    }

    pub unsafe extern "win64" fn setting_number(
        section: *const u8,
        name: *const u8,
        default: u32,
        file: *const u8,
    ) -> u32 {
        let found = unsafe { look_up(section, name, file) };
        // The numbers in this test are plain ones.
        found.filter(|text| !text.is_empty()).map_or(default, |text| text.parse::<i64>().unwrap_or(0) as u32)
    }
}

/// Gives the game our stand-ins, by the places in its table of imports.
pub fn link(game: &Game) {
    let functions: [(usize, *const c_void); 23] = [
        (0x1_42c1_73b8, stand_ins::open as _),
        (0x1_42c1_73d8, stand_ins::read as _),
        (0x1_42c1_73b0, stand_ins::size as _),
        (0x1_42c1_7390, stand_ins::seek as _),
        (0x1_42c1_73a8, stand_ins::times as _),
        (0x1_42c1_7ab8, stand_ins::is_there as _),
        (0x1_42c1_7580, stand_ins::compare_times as _),
        (0x1_42c1_7938, stand_ins::split_path as _),
        (0x1_42c1_7508, stand_ins::close as _),
        (0x1_42c1_7560, stand_ins::last_error as _),
        (0x1_42c1_7588, stand_ins::attributes as _),
        (0x1_42c1_7568, stand_ins::find_first as _),
        (0x1_42c1_7168, stand_ins::find_next as _),
        (0x1_42c1_7570, stand_ins::close as _),
        (0x1_42c1_7458, stand_ins::program as _),
        (0x1_42c1_7348, stand_ins::current_folder as _),
        (0x1_42c1_7fe8, stand_ins::open_text as _),
        (0x1_42c1_8000, stand_ins::read_line as _),
        (0x1_42c1_8008, stand_ins::close as _),
        (0x1_42c1_7308, stand_ins::setting_text as _),
        (0x1_42c1_7310, stand_ins::setting_number as _),
        (0x1_42c1_7190, stand_ins::write_setting as _),
        (0x1_42c1_79e0, stand_ins::scan as _),
    ];
    for (place, function) in functions {
        // SAFETY: the place holds a pointer to a function with this signature.
        unsafe { *game.global(place) = function };
    }
}

/// A folder for one try, which is deleted at the end.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(files: &[Entry]) -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let folder = Self(env::temp_dir().join(format!("f4-start-{}-{number}", process::id())));
        fs::create_dir_all(&folder.0).unwrap();
        files.iter().for_each(|file| folder.write(file));
        folder
    }

    pub fn write(&self, Entry { path, data, second }: &Entry) {
        let (folders, name) = path.rsplit_once('\\').unwrap_or(("", path));
        // Names that only differ in case are the same folder on Windows.
        let folder = folders.split('\\').filter(|name| !name.is_empty()).fold(self.0.clone(), |folder, name| {
            let entries = fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().file_name());
            let there = entries.into_iter().find(|there| there.eq_ignore_ascii_case(name));
            let folder = folder.join(there.unwrap_or_else(|| name.into()));
            fs::create_dir_all(&folder).unwrap();
            folder
        });
        let path = folder.join(name);
        fs::write(&path, data).unwrap();
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs((*second).into());
        File::options().write(true).open(&path).unwrap().set_modified(time).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // It is only in the way if this fails.
        _ = fs::remove_dir_all(&self.0);
    }
}
