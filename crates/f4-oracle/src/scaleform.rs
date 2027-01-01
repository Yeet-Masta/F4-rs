//! The game's own player of Flash movies, Scaleform, in the test process.
//!
//! [`Game::with_scaleform`] starts it as the game does, with the owner's fonts and the English texts. Then [`Scaleform`]
//! opens movies from the archives, and a [`Movie`] is asked what it shows, which functions of the game it calls, and
//! what it does when somebody uses mouse and keyboard. The answers are those of [`crate::player`].
//!
//! ```no_run
//! use f4_oracle::{
//!     game::game,
//!     scaleform::{Files, MENUS},
//! };
//!
//! let files = Files::open(&["Fallout4 - Interface.ba2"]);
//! game().with_scaleform(files, |scaleform| {
//!     let mut movie = scaleform.open_menu(&MENUS[0]).expect("the menu can be opened");
//!     movie.advance(1.0 / 30.0);
//!     println!("{:?} {:?}", movie.take_calls(), movie.shown());
//! });
//! ```
//!
//! Nothing is drawn, and nothing of the game is behind the movies: a function that a movie calls is written down, and
//! answered as the test says. [`scripts`] has made-up games for some menus.

mod functions;
mod menus;
mod movie;
mod pictures;
pub mod scripts;
mod text_file;
mod value;

use std::{
    cell::Cell,
    ffi::{c_char, c_int, c_void},
    fs, mem,
    path::{Path, PathBuf},
    ptr,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
};

use f4_formats::archive::Archive;

pub use self::{
    menus::{MENUS, Menu, Scale},
    movie::{FRAME, Movie, SCREEN},
};
use crate::{
    data,
    game::{Game, text},
    imports,
    player::{Message, Opening, Picture, Script, Seen},
};

/// Where movies and the files that they load are looked for.
pub struct Files {
    /// A folder with files that count before those of the archives.
    loose: Option<PathBuf>,
    archives: Vec<Archive>,
}

/// A file that a movie asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// The path, as the movie gives it.
    pub path: String,
    /// Whether it was there.
    pub is_found: bool,
}

/// The player, which has been started.
pub struct Scaleform<'a> {
    game: &'a Game,
    started: &'static Started,
}

/// What the functions have that Scaleform calls on its own. It gives them nothing to find it by.
struct Stage {
    files: Option<Arc<Files>>,
    /// The pictures of the game that the movie can load.
    pictures: Vec<Picture>,
    requests: Vec<Request>,
    messages: Vec<Message>,
}

fn stage() -> MutexGuard<'static, Stage> {
    static STAGE: Mutex<Stage> = Mutex::new(Stage::EMPTY);
    STAGE.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Stage {
    const EMPTY: Self = Self { files: None, pictures: Vec::new(), requests: Vec::new(), messages: Vec::new() };

    /// Reads a file, and writes down that it was asked for.
    fn find(&mut self, path: &str) -> Option<Vec<u8>> {
        let contents = self.files.as_ref()?.read(path);
        self.requests.push(Request { path: path.to_owned(), is_found: contents.is_some() });
        contents
    }
}

impl Files {
    /// The archives of these names in the owner's `Data` folder. The first that has a file counts.
    pub fn open(names: &[&str]) -> Arc<Self> {
        Arc::new(Self { loose: None, archives: Self::archives(names) })
    }

    /// The same, with a folder whose files count before those of the archives, as for mods that are put into `Data`
    /// without an archive.
    pub fn with_loose(folder: &Path, names: &[&str]) -> Arc<Self> {
        Arc::new(Self { loose: Some(folder.to_owned()), archives: Self::archives(names) })
    }

    fn archives(names: &[&str]) -> Vec<Archive> {
        let open = |name: &&str| {
            let path = data::folder().join(name);
            Archive::open(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        };
        names.iter().map(open).collect()
    }

    /// The contents of a file.
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        let path = path.replace('/', "\\");
        if let Some(file) = self.loose.as_deref().and_then(|folder| find_loose(folder, &path)) {
            return Some(fs::read(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display())));
        }
        let (archive, entry) =
            self.archives.iter().find_map(|archive| archive.find(&path).map(|entry| (archive, entry)))?;
        Some(archive.read(entry).unwrap_or_else(|error| panic!("{path}: {error}")))
    }

    /// The paths of all movies in archives, in the order of the archives.
    pub fn movies(&self) -> Vec<&str> {
        let is_movie = |path: &&str| {
            let path = path.to_ascii_lowercase();
            path.ends_with(".swf") || path.ends_with(".gfx")
        };
        self.archives.iter().flat_map(Archive::entries).map(data::path_of).filter(is_movie).collect()
    }
}

/// Finds a file in a folder, whatever letters are large or small in its path.
fn find_loose(folder: &Path, path: &str) -> Option<PathBuf> {
    path.split('\\').try_fold(folder.to_owned(), |folder, name| {
        let mut entries = fs::read_dir(folder).ok()?.filter_map(Result::ok);
        entries.find(|entry| entry.file_name().eq_ignore_ascii_case(name)).map(|entry| entry.path())
    })
}

/// Puts a value into the game's memory for as long as this exists.
struct Lent<T: Copy> {
    place: *mut T,
    original: T,
}

impl<T: Copy> Lent<T> {
    /// # Safety
    ///
    /// The place must hold a `T`, and the game must be able to work with the new value.
    unsafe fn new(place: *mut T, value: T) -> Self {
        // SAFETY: the caller vouches for the place, and no other thread runs the game.
        Self { place, original: unsafe { place.replace(value) } }
    }
}

impl<T: Copy> Drop for Lent<T> {
    fn drop(&mut self) {
        // SAFETY: as in `new`.
        unsafe { self.place.write(self.original) };
    }
}

/// Lets Scaleform read files from `files`, and load pictures, for as long as this exists.
struct OpenFiles {
    _opener: Lent<OpenFile>,
    _pictures: Lent<pictures::Load>,
}

impl OpenFiles {
    fn new(game: &Game, files: Arc<Files>) -> Self {
        /// Where the table of `BSScaleformFileOpener` has `OpenFileEx`. Only one function at a time can be replaced with
        /// [`Game::with_replaced`], and Scaleform's start needs that for another.
        const OPENER: usize = 0x1_42eb_9728;
        /// Where the table of `ImageCreator` has `LoadProtocolImage`. The game puts its own loader in place of it when
        /// the renderer starts, which does not happen here.
        const PICTURES: usize = 0x1_42ee_9168;

        *stage() = Stage { files: Some(files), ..Stage::EMPTY };
        // SAFETY: the signatures of both functions.
        unsafe {
            Self {
                _opener: Lent::new(game.global(OPENER), open_file as OpenFile),
                _pictures: Lent::new(game.global(PICTURES), pictures::load as pictures::Load),
            }
        }
    }
}

impl Drop for OpenFiles {
    fn drop(&mut self) {
        stage().files = None;
    }
}

/// What Scaleform's start leaves for later.
struct Started {
    /// For each of [`MENUS`], the names of the game's functions that its movie can call.
    functions: Vec<Vec<String>>,
}

impl Game {
    /// Runs `action` with Scaleform, which finds its movies in `files`. It is started when it is first asked for.
    pub fn with_scaleform<R>(&mut self, files: Arc<Files>, action: impl FnOnce(&mut Scaleform) -> R) -> R {
        let started = start(self);
        let _files = OpenFiles::new(self, files);
        action(&mut Scaleform { game: self, started })
    }
}

/// Starts Scaleform if it is not yet. It always reads the same files for this, so that it does not matter who is first.
fn start(game: &mut Game) -> &'static Started {
    const START: usize = 0x1_40d4_d7f0;
    const OPEN_TEXT_FILE: usize = 0x1_41b7_ec90;
    const PRINT_TEXT: usize = 0x1_42c1_7c98;
    static STARTED: OnceLock<Started> = OnceLock::new();

    STARTED.get_or_init(|| {
        // SAFETY: the slot is that of `_vsnprintf_s`, which has this signature, among the functions that the executable
        // takes from others.
        unsafe { game.global::<PrintText>(PRINT_TEXT).write(print_text) };
        let functions = MENUS.iter().map(|menu| function_names(game, menu)).collect();
        // SAFETY: the signature of `BSResource::TGetOrCreateStream`.
        unsafe {
            game.with_replaced(OPEN_TEXT_FILE, text_file::open_text_file as *const c_void, |game| {
                let _files = OpenFiles::new(game, Files::open(&["Fallout4 - Interface.ba2"]));
                // SAFETY: the function makes the `BSScaleformManager`, and has no arguments.
                game.function::<unsafe extern "win64" fn()>(START)();
                let missing: Vec<_> =
                    stage().requests.iter().filter(|request| !request.is_found).map(|r| r.path.clone()).collect();
                assert!(missing.is_empty(), "Scaleform starts without {missing:?}");
                listen(game);
            });
        }
        Started { functions }
    })
}

/// `_vsnprintf_s`
type PrintText = unsafe extern "win64" fn(*mut c_char, usize, most: usize, *const c_char, imports::Arguments) -> c_int;

/// The function that Scaleform writes numbers into text with: as much of it as fits, and not more than `most` letters.
///
/// # Safety
///
/// Only for the game, which gives a place with so much room, a format, and what the format needs.
unsafe extern "win64" fn print_text(
    to: *mut c_char,
    room: usize,
    most: usize,
    format: *const c_char,
    arguments: imports::Arguments,
) -> c_int {
    // SAFETY: the caller vouches for them.
    let text = unsafe { imports::formatted(format, arguments) };
    let length = text.len().min(room - 1).min(most);
    // SAFETY: there is room for so much, and for the zero byte after it.
    unsafe {
        to.cast::<u8>().copy_from_nonoverlapping(text.as_ptr(), length);
        to.add(length).write(0);
    }
    if length < text.len() { -1 } else { length as c_int }
}

/// The names of the functions that a menu of the game offers to its movie.
fn function_names(game: &mut Game, menu: &Menu) -> Vec<String> {
    /// `SWFToCodeFunctionHandler::MapCodeMethodToASFunction`
    const OFFER: usize = 0x1_4211_0390;
    static NAMES: Mutex<Vec<String>> = Mutex::new(Vec::new());

    /// # Safety
    ///
    /// Only for the game, which gives a name that ends with a zero byte.
    unsafe extern "win64" fn note(_menu: *const c_void, name: *const c_char, _number: i32) {
        // SAFETY: the caller vouches for the name.
        let name = unsafe { text(name.cast()) };
        NAMES.lock().unwrap_or_else(PoisonError::into_inner).push(name);
    }

    let Some(functions) = menu.functions else { return Vec::new() };
    // SAFETY: the signature of the function that is replaced. Those of menus only pass themselves on to it.
    unsafe {
        game.with_replaced(OFFER, note as *const c_void, |game| {
            game.function::<unsafe extern "win64" fn(*const c_void)>(functions)(ptr::null());
        });
    }
    mem::take(&mut NAMES.lock().unwrap_or_else(PoisonError::into_inner))
}

/// A `Scaleform::Log`.
#[repr(C)]
struct Log {
    table: *const LogTable,
    users: Cell<u32>,
}

#[repr(C)]
struct LogTable {
    destroy: extern "win64" fn(),
    write: unsafe extern "win64" fn(*const Log, *const u32, *const c_char, imports::Arguments),
}

/// Makes Scaleform write its messages into the [`Stage`]. The game throws them away.
fn listen(game: &Game) {
    static TABLE: LogTable = LogTable { destroy: nothing, write: write_message };
    extern "win64" fn nothing() {}

    // It stays as long as Scaleform, so there is always one more that uses it.
    let log = Box::leak(Box::new(Log { table: &TABLE, users: Cell::new(1) }));
    // SAFETY: the signature of `StateBag::SetLog`, for the loader that the start has made.
    unsafe { game.function::<unsafe extern "win64" fn(*mut c_void, *mut Log)>(0x1_4212_a0e0)(loader(game), log) };
}

/// # Safety
///
/// Only for the game, which gives a format and what it needs.
unsafe extern "win64" fn write_message(
    _: *const Log,
    kind: *const u32,
    format: *const c_char,
    arguments: imports::Arguments,
) {
    /// What `trace` writes.
    const TRACE: u32 = 0x1000;
    /// An error that no script caught.
    const ERROR: u32 = 0x34000;

    // SAFETY: the caller vouches for them.
    let (kind, text) = unsafe { (*kind, imports::formatted(format, arguments).trim_end().to_owned()) };
    stage().messages.push(match kind {
        TRACE => Message::Trace(text),
        ERROR => Message::Error(text),
        _ => Message::Player(text),
    });
}

/// The `GFx::Loader` of the game.
fn loader(game: &Game) -> *mut c_void {
    const MANAGER: usize = 0x1_458d_e410;
    const LOADER: usize = 0x10;
    // SAFETY: the start has set the address of the `BSScaleformManager`, which has the loader here.
    unsafe { (*game.global::<*const u8>(MANAGER)).add(LOADER).cast::<*mut c_void>().read() }
}

/// `FileOpenerBase::OpenFileEx`, whose last arguments are how to open it.
type OpenFile =
    unsafe extern "win64" fn(*const c_void, *const c_char, *const c_void, flags: i32, mode: i32) -> *mut c_void;

/// Gives Scaleform a file as one of its own in memory, or nothing if there is none of this name.
///
/// # Safety
///
/// Only for the game, which gives a path that ends with a zero byte.
unsafe extern "win64" fn open_file(
    _: *const c_void,
    path: *const c_char,
    _log: *const c_void,
    _flags: i32,
    _mode: i32,
) -> *mut c_void {
    /// Size of a `MemoryFile`.
    const FILE: usize = 0x30;
    const MAKE_FILE: usize = 0x1_4211_6450;

    // SAFETY: the caller vouches for the path.
    let name = unsafe { text(path.cast()) };
    let Some(contents) = stage().find(&name) else { return ptr::null_mut() };
    let size = i32::try_from(contents.len()).expect("movies are small");
    // SAFETY: the block has room for the file with its contents behind it. Scaleform frees it with the file, whose
    // constructor has this signature. The address is that of a function of the game, which is loaded.
    unsafe {
        let block = allocate(FILE + contents.len());
        block.add(FILE).copy_from_nonoverlapping(contents.as_ptr(), contents.len());
        let make: unsafe extern "win64" fn(*mut u8, *const c_char, *const u8, i32) -> *mut c_void =
            mem::transmute(MAKE_FILE);
        make(block, path, block.add(FILE), size)
    }
}

/// Memory of Scaleform's own heap.
///
/// # Safety
///
/// Scaleform must have been started.
unsafe fn allocate(size: usize) -> *mut u8 {
    const HEAP: usize = 0x1_4657_7eb0;
    /// The place of `MemoryHeap::Alloc` among the functions of a heap.
    const ALLOCATE: usize = 0x50 / 8;
    type Allocate = unsafe extern "win64" fn(*mut c_void, usize, *const c_void) -> *mut u8;

    // SAFETY: the start sets the address of the heap, whose first field is the list of its functions.
    unsafe {
        let heap = *(HEAP as *const *mut c_void);
        method::<Allocate>(heap, ALLOCATE)(heap, size, ptr::null())
    }
}

/// The function at a place in the table of an object.
///
/// # Safety
///
/// The object must have such a table, and the function this type.
unsafe fn method<F: Copy>(object: *mut c_void, place: usize) -> F {
    const { assert!(size_of::<F>() == size_of::<usize>(), "a function pointer") };
    // SAFETY: the caller vouches for the object and for the type.
    unsafe { (*object.cast::<*const F>()).add(place).read() }
}

/// Scaleform could not open a movie.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotOpened {
    /// What it had to say about it.
    pub messages: Vec<Message>,
}

impl Scaleform<'_> {
    /// Opens a movie by its path in the archives, and shows all of it.
    ///
    /// # Errors
    ///
    /// If there is no such file, or Scaleform cannot run it.
    pub fn open(&mut self, path: &str) -> Result<Movie<'_>, NotOpened> {
        Movie::open(self, path, Scale::ShowAll)
    }

    /// Opens the movie of a menu, and does with it what the game does before the menu is there: the movie gets the
    /// functions that it can call, and is told that mouse and keyboard are used and which part of the screen is safe.
    ///
    /// # Errors
    ///
    /// As for [`Self::open`].
    pub fn open_menu(&mut self, menu: &Menu) -> Result<Movie<'_>, NotOpened> {
        self.open_menu_with(menu, &Opening::default())
    }

    /// The same, with a game that answers what the movie calls in the meantime, with a gamepad, or with a script
    /// extender.
    ///
    /// # Errors
    ///
    /// As for [`Self::open`].
    pub fn open_menu_with(&mut self, menu: &Menu, opening: &Opening) -> Result<Movie<'_>, NotOpened> {
        Movie::open_menu(self, menu, opening)
    }

    /// Opens a menu and does what the script says. Gives what was seen at each [`crate::player::Step::Look`].
    ///
    /// # Errors
    ///
    /// As for [`Self::open`].
    ///
    /// # Panics
    ///
    /// If there is no such menu, or something that the script names is not there.
    pub fn play(&mut self, script: &Script) -> Result<Vec<Seen>, NotOpened> {
        let menu = MENUS.iter().find(|menu| menu.name == script.menu);
        let menu = menu.unwrap_or_else(|| panic!("there is no menu {}", script.menu));
        Ok(self.open_menu_with(menu, &script.opening)?.play(&script.steps))
    }

    /// The names of the functions that the game offers to the movie of a menu, in the game's order.
    pub fn functions(&self, menu: &Menu) -> &'static [String] {
        let index = MENUS.iter().position(|known| known.name == menu.name).expect("all menus are in the list");
        &self.started.functions[index]
    }
}
