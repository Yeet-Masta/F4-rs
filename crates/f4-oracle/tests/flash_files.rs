//! Movies in our player get the same files, fonts, texts and pictures as in the game's own.

#[path = "flash_files/pictures.rs"]
mod pictures;

use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::{CStr, CString, c_char, c_void},
    fs, mem,
    path::{Path, PathBuf},
    process,
    rc::Rc,
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use f4_flash::{Flash, Fonts, Pictures, Shared, Style, Wanted, Words};
use f4_oracle::{
    data,
    game::{Game, game},
    scaleform::{FRAME, Files, MENUS, Menu, Request, Scaleform},
};
use f4_platform::files::{self, Settings};
use f4_ui::{
    Movie,
    movie::{Nobody, fonts::FontConfig},
    translate::{Translations, path},
};

/// How long each menu runs, in frames of the game.
const FRAMES: u32 = 60;

/// Their movies are for the older kind of scripts, which the game does not run.
const NOT_OPENED: [&str; 2] = ["SafeZoneMenu", "TutorialMenu"];

const INTERFACE: &str = "Fallout4 - Interface.ba2";
const AUTOMATRON: &str = "DLCRobot - Main.ba2";
const FONT_CONFIG: &str = r"Interface\FontConfig.txt";

/// A text that a movie wanted to have translated, and what it shows in its place.
type Shown = (String, Option<String>);

/// Name, style and number of letters of a font.
type Found = (String, Style, u16);

/// What somebody asked for when looking for a font, and what came of it.
#[derive(Clone, Debug, PartialEq)]
struct FontSearch {
    /// The movie that has the text.
    movie: String,
    name: String,
    style: Style,
    found: Option<Found>,
}

/// What the game's own player asked for while somebody watched.
struct Watched {
    words: Vec<Shown>,
    fonts: Vec<FontSearch>,
    /// Names to look for as well, once in each movie.
    more_fonts: Vec<String>,
}

fn watched() -> MutexGuard<'static, Watched> {
    static WATCHED: Mutex<Watched> =
        Mutex::new(Watched { words: Vec::new(), fonts: Vec::new(), more_fonts: Vec::new() });
    WATCHED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `BSScaleformTranslator::Translate`
type Translate = unsafe extern "win64" fn(*mut c_void, *mut Question);
/// `FontManager::CreateFontHandle`
type FindFont =
    unsafe extern "win64" fn(*const FontManager, *const c_char, u32, is_list: bool, *mut c_void) -> *const FontHandle;
/// `MovieDefImpl::GetFileURL`
type PathOf = unsafe extern "win64" fn(*const c_void) -> *const c_char;

const TRANSLATE: usize = 0x1_422e_74f0;
const FIND_FONT: usize = 0x1_422e_0300;
const PATH_OF: usize = 0x1_421f_9dd0;

/// A `GFx::FontManager`, up to the `MovieDefImpl` that it belongs to.
#[repr(C)]
struct FontManager {
    unused: [u64; 6],
    movie: *const c_void,
}

/// A `TranslateInfo`.
#[repr(C)]
struct Question {
    key: *const u16,
    /// A `WStringBuffer`, which begins with the address of its text.
    result: *const *const u16,
    instance: usize,
    /// The lowest says whether there is a result.
    flags: u8,
}

/// A `GFx::FontHandle`.
#[repr(C)]
struct FontHandle {
    unused: [u64; 6],
    font: *const FontTable,
}

/// A `Render::Font`, by the table of its functions.
#[repr(C)]
struct FontTable {
    functions: *const FontFunctions,
    users: u64,
    sizes: [f32; 3],
    flags: u32,
}

#[repr(C)]
struct FontFunctions {
    destroy: usize,
    name: unsafe extern "win64" fn(*const FontTable) -> *const c_char,
    unused: [usize; 16],
    count_letters: unsafe extern "win64" fn(*const FontTable) -> u32,
}

const ITALIC: u32 = 1;
const BOLD: u32 = 2;

fn style(flags: u32) -> Style {
    Style { is_bold: flags & BOLD != 0, is_italic: flags & ITALIC != 0 }
}

/// Puts our functions into the tables of the game's classes, so that they see what the player asks for.
struct Watching {
    translate: *mut Translate,
    find_font: *mut FindFont,
}

impl Watching {
    fn new(game: &Game) -> Self {
        /// Where the tables of `BSScaleformTranslator` and `FontManager` have them.
        const PLACES: [usize; 2] = [0x1_42eb_90b8, 0x1_42ee_7c50];
        let watching = Self { translate: game.global(PLACES[0]), find_font: game.global(PLACES[1]) };
        // SAFETY: the places have functions with these signatures, and no other thread runs the game.
        unsafe {
            watching.translate.write(note_words);
            watching.find_font.write(note_font);
        }
        watching
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        // SAFETY: as in `new`. These functions of the game were there.
        unsafe {
            self.translate.write(mem::transmute::<usize, Translate>(TRANSLATE));
            self.find_font.write(mem::transmute::<usize, FindFont>(FIND_FONT));
        }
    }
}

/// # Safety
///
/// The text must end with a zero.
unsafe fn utf_16(text: *const u16) -> String {
    // SAFETY: the caller vouches for it.
    let letters: Vec<_> = (0..).map(|index| unsafe { *text.add(index) }).take_while(|letter| *letter != 0).collect();
    String::from_utf16_lossy(&letters)
}

/// # Safety
///
/// Only for the game, which gives a question without an answer.
unsafe extern "win64" fn note_words(translator: *mut c_void, question: *mut Question) {
    // SAFETY: the signature of the function, which gets what the game gave. Then the question has an answer if it says so.
    let shown = unsafe {
        let key = utf_16((*question).key);
        mem::transmute::<usize, Translate>(TRANSLATE)(translator, question);
        let question = &*question;
        (key, (question.flags & 1 != 0).then(|| utf_16(*question.result)))
    };
    watched().words.push(shown);
}

/// # Safety
///
/// Only for the game, which gives a name that ends with a zero byte.
unsafe extern "win64" fn note_font(
    manager: *const FontManager,
    name: *const c_char,
    flags: u32,
    is_list: bool,
    search: *mut c_void,
) -> *const FontHandle {
    // SAFETY: each of them belongs to a movie, whose path ends with a zero byte. So does the name.
    let (movie, name) = unsafe {
        let movie = mem::transmute::<usize, PathOf>(PATH_OF)((*manager).movie);
        (CStr::from_ptr(movie).to_string_lossy().into_owned(), CStr::from_ptr(name))
    };
    let look = |name: &CStr, flags, is_list| {
        // SAFETY: the signature of the function, and what the game gave. A handle has a font, whose table has these
        // functions, and its name ends with a zero byte.
        let (handle, found) = unsafe {
            let handle = mem::transmute::<usize, FindFont>(FIND_FONT)(manager, name.as_ptr(), flags, is_list, search);
            let found = handle.as_ref().map(|handle| {
                let (font, functions) = (handle.font, &*(*handle.font).functions);
                let name = CStr::from_ptr((functions.name)(font)).to_string_lossy().into_owned();
                (name, style((*font).flags), u16::try_from((functions.count_letters)(font)).unwrap())
            });
            (handle, found)
        };
        let name = name.to_string_lossy().into_owned();
        watched().fonts.push(FontSearch { movie: movie.clone(), name, style: style(flags), found });
        handle
    };
    let is_first = watched().fonts.iter().all(|search| search.movie != movie);
    let result = look(name, flags, is_list);
    if is_first {
        let names = watched().more_fonts.clone();
        for name in names {
            let name = CString::new(name).unwrap();
            (0..=(ITALIC | BOLD)).for_each(|style| _ = look(&name, style, false));
        }
    }
    result
}

/// Writes down which words our player asks for.
struct Listening {
    words: Translations,
    asked: Rc<RefCell<Vec<Shown>>>,
}

impl Words for Listening {
    fn shown_for(&self, text: &str) -> Option<String> {
        let shown = self.words.shown_for(text);
        self.asked.borrow_mut().push((text.to_owned(), shown.clone()));
        shown
    }
}

/// Fonts and words of the game for our player.
struct Ours {
    shared: Shared,
    config: FontConfig,
    asked: Rc<RefCell<Vec<Shown>>>,
}

impl Ours {
    fn read(files: &Files) -> Self {
        let mut words = Translations::default();
        words.add(&files.read(&path("en")).unwrap());
        let config = FontConfig::read(&files.read(FONT_CONFIG).unwrap());
        let (fonts, missing) = Fonts::new(config.clone(), |path| files.read(path));
        assert!(missing.is_empty(), "{missing:?}");
        let asked = Rc::default();
        let words = Listening { words, asked: Rc::clone(&asked) };
        Self { shared: Shared::new(fonts, words), config, asked }
    }

    /// Runs a movie, and gives it the files that are there. It gives back what it asked for, too.
    fn run(&self, files: &Files, path: &str) -> (Flash, Vec<Request>) {
        let contents = files.read(path).unwrap();
        let mut movie = Flash::open_with(path, &contents, &self.shared).unwrap();
        let mut requests = vec![Request { path: path.to_owned(), is_found: true }];
        for _ in 0..FRAMES {
            for request in movie.take_requests() {
                let Wanted::File(path) = request.wanted() else { panic!("{path} asks for {request:?}") };
                let (path, contents) = (path.clone(), files.read(path));
                requests.push(Request { path, is_found: contents.is_some() });
                request.answer(contents);
            }
            movie.advance(FRAME, &mut Nobody);
        }
        (movie, requests)
    }
}

/// Without the order, and with paths written in one way.
fn comparable(requests: &[Request]) -> Vec<(String, bool)> {
    let mut comparable: Vec<_> =
        requests.iter().map(|request| (request.path.replace('\\', "/"), request.is_found)).collect();
    comparable.sort();
    comparable
}

/// Each text once. The game's player asks for texts without `$` too, of which the game never changes one. If nobody
/// translated a text, it gives the text itself.
fn different(mut words: Vec<Shown>) -> Vec<Shown> {
    for (text, shown) in &mut words {
        assert!(text.starts_with('$') || shown.is_none(), "{text:?} becomes {shown:?}");
        shown.take_if(|shown| shown == text);
    }
    words.retain(|(text, _)| text.starts_with('$'));
    words.sort();
    words.dedup();
    words
}

fn opened_menus() -> impl Iterator<Item = &'static Menu> {
    MENUS.iter().filter(|menu| !NOT_OPENED.contains(&menu.name))
}

/// What the game's player asks for in a menu: files, words and fonts.
fn run_theirs(scaleform: &mut Scaleform, menu: &Menu) -> (Vec<Request>, Vec<Shown>, Vec<FontSearch>) {
    watched().words.clear();
    watched().fonts.clear();
    let mut movie = scaleform.open(menu.movie).unwrap();
    (0..FRAMES).for_each(|_| movie.advance(FRAME));
    let mut watched = watched();
    (movie.take_requests(), mem::take(&mut watched.words), mem::take(&mut watched.fonts))
}

#[test]
#[ignore = "needs the game's executable and files"]
fn all_menus_ask_for_the_same_and_get_it() {
    let files = Files::open(&[INTERFACE, AUTOMATRON]);
    let ours = Ours::read(&files);
    let mut game = game();
    let _watching = Watching::new(&game);
    let fonts = &ours.config.fonts;
    let names = fonts.iter().map(|font| &*font.alias).chain(fonts.iter().map(|font| &*font.name));
    let others = ["$main_font", "roboto condensed", "$Grognak", "Courier New", "Eurostile Cyr Std", "$NoSuchFont"];
    watched().more_fonts = names.chain(others).map(str::to_owned).collect();

    let (mut count, mut searches, mut translated) = (0, Vec::new(), 0);
    game.with_scaleform(files.clone(), |scaleform| {
        for menu in opened_menus() {
            let (requests, words, fonts) = run_theirs(scaleform, menu);
            ours.asked.borrow_mut().clear();
            let (_, our_requests) = ours.run(&files, menu.movie);
            assert_eq!(comparable(&our_requests), comparable(&requests), "{}", menu.name);
            let words = different(words);
            assert_eq!(different(ours.asked.take()), words, "{}", menu.name);
            translated += words.iter().filter(|(_, shown)| shown.is_some()).count();
            searches.extend(fonts);
            count += 1;
        }
    });
    assert_eq!(count, 46);
    assert!(translated > 130, "only {translated} texts were translated");

    // Each movie finds fonts on its own, also those that others load. So each is opened alone.
    let mut movies = HashMap::new();
    let (mut earlier, mut exceptions) = (HashMap::new(), 0);
    for FontSearch { movie, name, style, found } in &searches {
        let player = movies.entry(movie).or_insert_with(|| ours.run(&files, movie).0);
        let font = player.font(name, *style).map(|font| (font.name, font.style, font.letters));
        // Once a movie has found a font, the game also gives it that one for other styles, and for names that stand for
        // it. It does not look into the library then, where the same font can have more letters. So there it matters who
        // asks first. Ours always looks.
        let stands_for = fonts.iter().find(|font| font.alias.eq_ignore_ascii_case(name)).map(|font| &*font.name);
        let is_same_kind =
            font.as_ref().zip(found.as_ref()).is_some_and(|(ours, theirs)| ours.0 == theirs.0 && ours.1 == theirs.1);
        let is_known = [Some(&**name), stands_for]
            .iter()
            .flatten()
            .any(|name| is_same_kind && earlier.get(&(movie, name.to_ascii_lowercase())) == Some(found));
        assert!(font == *found || is_known, "{movie}: {name} {style:?}: {font:?}, not {found:?}");
        exceptions += usize::from(font != *found);
        earlier.entry((movie, name.to_ascii_lowercase())).or_insert_with(|| found.clone());
    }
    assert!(movies.len() > 20, "only {} movies looked for fonts", movies.len());
    assert!(exceptions < 30, "{exceptions} of {} fonts differ", searches.len());
}

/// How long this thread has worked. Other programs and tests that run at the same time do not count.
fn time_worked() -> Duration {
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: the system writes the time into the place that it gets.
    let result = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut time) };
    assert_eq!(result, 0, "the system measures the time of threads");
    Duration::new(time.tv_sec.try_into().unwrap(), time.tv_nsec.try_into().unwrap())
}

/// Opens a movie, and lets it run until its first frame.
fn open_quickly(files: &files::Files, path: &str, shared: &Shared) -> Duration {
    let begin = time_worked();
    let mut movie = Flash::open_with(path, &files.read(path).unwrap(), shared).unwrap();
    while movie.frame().is_none() {
        movie.take_requests().into_iter().for_each(|request| request.answer_from(files, &Pictures::default()));
        movie.advance(FRAME, &mut Nobody);
    }
    time_worked() - begin
}

#[test]
#[ignore = "needs the game's executable and files"]
fn most_menus_open_in_less_than_20_milliseconds() {
    /// The fastest of so many counts, as a processor with more to do is slower.
    const ATTEMPTS: u32 = 5;
    const MOST: Duration = Duration::from_millis(20);

    // The other tests wait for the game, so that none of them slows this one down.
    let _alone = game();
    let mut files = files::Files::new(data::folder());
    files.add_archive(INTERFACE).unwrap();
    files.add_archive(AUTOMATRON).unwrap();
    let (shared, problems) = Shared::read(&files, "en", &[]);
    assert!(problems.is_empty(), "{problems:?}");
    let time = |menu: &Menu| (0..ATTEMPTS).map(|_| open_quickly(&files, menu.movie, &shared)).min().unwrap();
    let times: Vec<_> = opened_menus().map(|menu| (menu.name, time(menu))).collect();
    let quick = times.iter().filter(|(_, time)| *time < MOST).count();
    // Without optimization it takes longer, and only has to work.
    assert!(cfg!(debug_assertions) || quick >= 30, "only {quick}: {times:?}");
}

/// A movie that wants a file to be there and does nothing else, made by the description of the format.
fn movie_that_imports(file: &str) -> Vec<u8> {
    const VERSION: u8 = 15;
    const IMPORT: u16 = 71;
    /// No size, 30 frames in a second, and one frame. The attributes say that its scripts are of the newer kind.
    const BEGINNING: [u8; 11] = [0, 0, 30, 1, 0, 0x44, 0x11, 8, 0, 0, 0];
    /// Shows the frame, and ends.
    const END: [u8; 4] = [0x40, 0, 0, 0];

    // Two bytes that say nothing, and the number of things that it takes by name.
    let import: Vec<_> = file.bytes().chain([0, 1, 0, 0, 0]).collect();
    let tag = IMPORT << 6 | u16::try_from(import.len()).unwrap();
    let contents = [&BEGINNING[..], &tag.to_le_bytes(), &import, &END].concat();
    let length = u32::try_from(8 + contents.len()).unwrap();
    [&b"FWS"[..], &[VERSION], &length.to_le_bytes(), &contents].concat()
}

/// An empty folder for the files of a mod, which goes away with this.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn add(&self, path: &str, contents: impl AsRef<[u8]>) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // What stays behind does no harm.
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn utf_16_file(text: &str) -> Vec<u8> {
    format!("\u{feff}{text}").encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// A mod that replaces texts, the file of fonts and a movie that the main menu loads.
#[test]
#[ignore = "needs the game's executable and files"]
fn files_of_a_mod_win() {
    let menu = MENUS.iter().find(|menu| menu.name == "MainMenu").unwrap();
    let original = Files::open(&[INTERFACE]);
    let folder = Folder::new("files_of_a_mod_win");
    std::os::unix::fs::symlink(data::folder().join(INTERFACE), folder.0.join(INTERFACE)).unwrap();
    folder.add("Interface/Main_LoginHelper.swf", movie_that_imports("OfTheMod.swf"));
    folder.add("Interface/OfTheMod.swf", movie_that_imports("Missing.swf"));
    folder.add("Interface/Translate_en.txt", utf_16_file("$CANCEL\tForget it\r\n"));
    folder.add("Interface/Translations/MyMod_en.txt", utf_16_file("$CANCEL\tNo\r\n$MyMod\tMine\r\n"));
    folder.add("Interface/Translations/Off_en.txt", utf_16_file("$Off\tNot seen\r\n"));
    folder.add("Interface/FontsOfTheMod.swf", original.read(r"Interface\fonts_console.swf").unwrap());
    let config =
        "fontlib \"Interface\\FontsOfTheMod.swf\"\nfontlib \"Gone.swf\"\nmap \"$Mine\" = \"Consolas\" Normal\n";
    folder.add("Interface/FontConfig.txt", config);

    let mut files = files::Files::new(&folder.0);
    let settings = Settings { prefer_loose: true, ..Settings::default() };
    files.add_all(&settings, &[], &["MyMod.esp"]).unwrap();
    let (shared, problems) = Shared::read(&files, "en", &["MyMod.esp"]);
    assert_eq!(problems, ["Gone.swf"]);
    let shown = ["$CANCEL", "$MyMod", "$Off", "$OK"].map(|text| shared.words().shown_for(text));
    assert_eq!(shown, [Some("Forget it".to_owned()), Some("Mine".to_owned()), None, None]);

    let mut movie = Flash::open_with(menu.movie, &files.read(menu.movie).unwrap(), &shared).unwrap();
    let mut requests = vec![Request { path: menu.movie.to_owned(), is_found: true }];
    for _ in 0..FRAMES {
        for request in movie.take_requests() {
            let Wanted::File(path) = request.wanted().clone() else { panic!("{request:?}") };
            requests.push(Request { is_found: files.exists(&path), path });
            request.answer_from(&files, &Pictures::default());
        }
        movie.advance(FRAME, &mut Nobody);
    }
    let font = movie.font("$Mine", Style { is_bold: true, is_italic: false }).unwrap();
    assert_eq!((&*font.name, font.letters), ("Consolas", 115));

    // The game has read its fonts when it started, and so never asks for them.
    requests.retain(|request| !request.path.ends_with("fonts_en.swf"));
    let theirs =
        game().with_scaleform(Files::with_loose(&folder.0, &[INTERFACE]), |scaleform| run_theirs(scaleform, menu).0);
    assert!(theirs.iter().any(|request| request.path.ends_with("Missing.swf") && !request.is_found), "{theirs:?}");
    assert_eq!(comparable(&requests), comparable(&theirs));
}
