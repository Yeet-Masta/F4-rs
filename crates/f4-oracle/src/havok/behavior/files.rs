//! The owner's files, as streams that the game can read.
//!
//! The game keeps a list of all files with the place that each comes from, and asks that place for a stream. Here every
//! file comes from one place, which reads the archives. What the game does with the streams is its own.

use std::{
    collections::{BTreeMap, HashMap},
    ffi::{CString, c_char, c_void},
    path::Path,
    ptr,
    sync::{LazyLock, Mutex, OnceLock, PoisonError},
};

use f4_formats::archive::Archive;

use super::BEHAVIOR_FILES;
use crate::{
    data::{archives, path_of},
    game::{Game, stop, text},
};

/// The archives of the game and its add-ons, and where each file is in them.
struct Files {
    archives: Vec<Archive>,
    /// By path in lower case: the archive, and the number of the entry in it.
    places: HashMap<String, (usize, usize)>,
}

/// Archives of mods and creations are left out, so that tests find the same files everywhere.
static FILES: LazyLock<Files> = LazyLock::new(|| {
    let (add_ons, base): (Vec<_>, Vec<_>) =
        archives().into_iter().filter(|(path, _)| is_own(path)).partition(|(path, _)| is_add_on(path));
    // What an add-on brings along stands for the file of the game.
    let archives: Vec<_> = base.into_iter().chain(add_ons).map(|(_, archive)| archive).collect();
    let mut places = HashMap::new();
    for (number, archive) in archives.iter().enumerate() {
        for (index, entry) in archive.entries().iter().enumerate() {
            let path = path_of(entry).to_ascii_lowercase();
            if path.starts_with(r"meshes\") && BEHAVIOR_FILES.iter().any(|extension| path.ends_with(extension)) {
                places.insert(path, (number, index));
            }
        }
    }
    Files { archives, places }
});

/// Files that tests have made, by path in lower case.
static MADE_UP: Mutex<BTreeMap<String, Vec<u8>>> = Mutex::new(BTreeMap::new());

/// Puts a made-up file beside those of the owner, for the rest of the process.
///
/// # Safety
///
/// The game must have started its list of files.
pub unsafe fn add(game: &Game, path: &str, contents: Vec<u8>) {
    let path = path.to_ascii_lowercase();
    assert!(!FILES.places.contains_key(&path), "{path} is a file of the owner");
    // SAFETY: the caller vouches for it.
    unsafe { list(game, [&*path]) };
    MADE_UP.lock().unwrap_or_else(PoisonError::into_inner).insert(path, contents);
}

fn is_add_on(archive: &Path) -> bool {
    archive.file_name().unwrap_or_default().to_string_lossy().starts_with("DLC")
}

fn is_own(archive: &Path) -> bool {
    is_add_on(archive) || archive.file_name().unwrap_or_default().to_string_lossy().starts_with("Fallout4 - ")
}

impl Files {
    /// The contents of a file by its path, which may be written in any case.
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let path = path.to_ascii_lowercase();
        let Some(&(archive, entry)) = self.places.get(&path) else {
            return MADE_UP.lock().unwrap_or_else(PoisonError::into_inner).get(&path).cloned();
        };
        let archive = &self.archives[archive];
        Some(archive.read(&archive.entries()[entry]).unwrap_or_else(|error| stop(format_args!("{path}: {error}"))))
    }
}

/// A file that the game knows by a path that starts with `Meshes`.
pub fn read(path: &str) -> Option<Vec<u8>> {
    FILES.read(path)
}

/// The paths of all files that behavior graphs need, in lower case and in order.
pub fn paths() -> Vec<&'static str> {
    let mut paths: Vec<_> = FILES.places.keys().map(String::as_str).collect();
    paths.sort_unstable();
    paths
}

/// Number of virtual functions that a `BSResource::Stream` has.
const STREAM_FUNCTIONS: usize = 20;

/// A `BSResource::Stream` with what comes after it here.
#[repr(C)]
struct Stream {
    functions: &'static [usize; STREAM_FUNCTIONS],
    size: u32,
    /// How many use it, above the lowest 12 bits.
    flags: u32,
    position: usize,
    contents: Vec<u8>,
}

/// One user in [`Stream::flags`].
const ONE_USER: u32 = 0x1000;

impl Stream {
    /// A stream with one user, which the game deletes after the last one.
    fn new(functions: &'static [usize; STREAM_FUNCTIONS], contents: Vec<u8>) -> *mut Self {
        let size = u32::try_from(contents.len()).expect("files of this kind are small");
        Box::into_raw(Box::new(Self { functions, size, flags: ONE_USER, position: 0, contents }))
    }
}

/// The game's answer for success.
const DONE: u32 = 0;

/// Deletes a stream.
///
/// # Safety
///
/// Only for the game, and only for the last user.
unsafe extern "win64" fn delete(stream: *mut Stream, _: u32) -> *mut Stream {
    // SAFETY: `Stream::new` has made it, and nobody uses it any more.
    drop(unsafe { Box::from_raw(stream) });
    stream
}

/// Goes back to the start, as each user begins there.
///
/// # Safety
///
/// Only for the game, with one of these streams.
unsafe extern "win64" fn open(stream: *mut Stream) -> u32 {
    // SAFETY: the caller vouches for it.
    unsafe { (*stream).position = 0 };
    DONE
}

extern "win64" fn close(_: *mut Stream) {}

/// Reads the next bytes, or as many as are left.
///
/// # Safety
///
/// Only for the game, with one of these streams, room for so many bytes, and a place for their number.
unsafe extern "win64" fn read_next(stream: *mut Stream, to: *mut u8, count: u64, done: *mut u64) -> u32 {
    // SAFETY: the caller vouches for it.
    unsafe {
        let stream = &mut *stream;
        let left = &stream.contents[stream.position..];
        let count = usize::try_from(count).map_or(left.len(), |count| count.min(left.len()));
        ptr::copy_nonoverlapping(left.as_ptr(), to, count);
        stream.position += count;
        *done = count as u64;
    }
    DONE
}

/// The functions of all streams, set when the game gets to know the files.
static STREAM: OnceLock<[usize; STREAM_FUNCTIONS]> = OnceLock::new();

/// The functions of a `BSResource::Location`, which is a place that files come from.
static LOCATION_FUNCTIONS: LazyLock<[usize; 14]> = LazyLock::new(|| {
    const CREATE_STREAM: usize = 3;
    let mut functions = [unexpected as *const () as usize; 14];
    functions[CREATE_STREAM] = create_stream as *const () as usize;
    functions
});

/// The place that all files come from: the address of its functions, and that it can be used.
static LOCATION: LazyLock<[usize; 2]> = LazyLock::new(|| [LOCATION_FUNCTIONS.as_ptr().expose_provenance(), 1]);

/// Opens a file for the game.
///
/// # Safety
///
/// Only for the game, with a path that ends with a zero byte and places for the addresses of the stream and of where it
/// comes from.
unsafe extern "win64" fn create_stream(
    object: *const c_void,
    path: *const u8,
    result: *mut *mut Stream,
    location: *mut *const c_void,
    _is_written: bool,
    _traverser: *const c_void,
) -> u32 {
    const NOT_FOUND: u32 = 3;

    // SAFETY: the caller vouches for the path.
    let Some(contents) = FILES.read(&unsafe { text(path) }) else { return NOT_FOUND };
    let functions = STREAM.get().expect("the functions are there before the game asks for files");
    // SAFETY: the caller vouches for the places, which are empty.
    unsafe {
        *result = Stream::new(functions, contents);
        *location = object;
    }
    DONE
}

extern "win64" fn unexpected() {
    stop(format_args!("the game wants more of a file for a graph than to read it from start to end"));
}

/// Lets the game know all files that behavior graphs need.
///
/// # Safety
///
/// The game must have started its list of files and the store for what it loads for graphs.
pub unsafe fn register(game: &Game) {
    /// The functions of a stream that never has anything. Most come from the class that all streams have in common.
    const EMPTY_STREAM: usize = 0x1_42e1_39a8;
    const STORE: usize = 0x1_438c_cfd0;
    const LOCATION_IN_STORE: usize = 0x100;
    /// `bInvalidateOlderFiles`: whether the game looks for files that are not on its list.
    const LOOKS_FOR_FILES: usize = 0x1_4384_767d;

    STREAM.get_or_init(|| {
        const DELETE: usize = 0;
        const OPEN: usize = 1;
        const CLOSE: usize = 2;
        const COPY: usize = 5;
        const READ: usize = 6;
        const SEEK: usize = 9;
        // SAFETY: a table of this many functions in the image.
        let mut functions = unsafe { *game.global::<[usize; STREAM_FUNCTIONS]>(EMPTY_STREAM) };
        functions[DELETE] = delete as *const () as usize;
        functions[OPEN] = open as *const () as usize;
        functions[CLOSE] = close as *const () as usize;
        functions[COPY] = unexpected as *const () as usize;
        functions[READ] = read_next as *const () as usize;
        functions[SEEK] = unexpected as *const () as usize;
        functions
    });
    // SAFETY: the store for graphs has its place of files here.
    unsafe {
        let location = LOCATION.as_ptr().cast::<c_void>();
        (*game.global::<*mut u8>(STORE)).add(LOCATION_IN_STORE).cast::<*const c_void>().write(location);
        game.global::<bool>(LOOKS_FOR_FILES).write(true);
    }
    // SAFETY: the caller vouches for the list.
    unsafe { list(game, paths()) };
}

/// Puts files on the game's list of those that there are.
///
/// # Safety
///
/// The game must have started this list.
unsafe fn list<'a>(game: &Game, paths: impl IntoIterator<Item = &'a str>) {
    let location = LOCATION.as_ptr().cast::<c_void>();
    // SAFETY: the signatures of `GetWriter`, `Register` and `ReleaseWriter` of `BSResource::SDirectory2`, and of the
    // constructor of `BSResource::ID`, which has three numbers.
    unsafe {
        let mut writer: *const c_void = ptr::null();
        game.function::<unsafe extern "win64" fn(*mut *const c_void)>(0x1_41b7_1750)(&raw mut writer);
        let identify: unsafe extern "win64" fn(*mut [u32; 3], *const c_char) = game.function(0x1_41b6_f0e0);
        type Register = unsafe extern "win64" fn(*const *const c_void, *const [u32; 3], *const c_char, *const c_void);
        let register: Register = game.function(0x1_41b7_17a0);
        for path in paths {
            let path = CString::new(path).expect("paths have no zero bytes");
            let mut id = [0; 3];
            identify(&raw mut id, path.as_ptr());
            register(&raw const writer, &raw const id, path.as_ptr(), location);
        }
        game.function::<unsafe extern "win64" fn(*const c_void)>(0x1_41b7_1640)(writer);
    }
}

/// `_strtoui64`, which reads the numbers of parts of graphs.
///
/// # Safety
///
/// As for the function of the C runtime.
pub unsafe extern "win64" fn read_number(text: *const c_char, end: *mut *mut c_char, base: i32) -> u64 {
    // SAFETY: the caller vouches for its arguments.
    unsafe { libc::strtoull(text, end, base) }
}
