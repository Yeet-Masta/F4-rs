//! Movies in our player get the same files, fonts and words as in the game's own.

use std::{
    cell::RefCell,
    ffi::{CStr, c_char, c_void},
    mem,
    rc::Rc,
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_flash::{Flash, Fonts, FoundFont, Shared, Style, Wanted, Words};
use f4_oracle::{
    game::{Game, game},
    scaleform::{FRAME, Files, MENUS, Request},
};
use f4_ui::{
    movie::fonts::FontConfig,
    translate::{Translations, path},
};

/// How long each menu runs, in frames of the game.
const FRAMES: u32 = 60;

/// Their movies are for the older kind of scripts, which the game does not run.
const NOT_OPENED: [&str; 2] = ["SafeZoneMenu", "TutorialMenu"];

const FONT_CONFIG: &str = r"Interface\FontConfig.txt";

/// A text that a movie wanted to have translated, and what it shows in its place.
type Shown = (String, Option<String>);

/// What somebody asked for when looking for a font, and what came of it.
#[derive(Clone, Debug, PartialEq)]
struct FontSearch {
    name: String,
    style: Style,
    /// Name, style and number of letters.
    found: Option<(String, Style, u16)>,
}

/// What the game's own player asked for while somebody watched.
#[derive(Default)]
struct Watched {
    words: Vec<Shown>,
    fonts: Vec<FontSearch>,
    /// Names to look for as well, once in each movie.
    more_fonts: Vec<String>,
    /// The one that looked for a font last. Each movie has one.
    last_manager: usize,
}

fn watched() -> MutexGuard<'static, Watched> {
    static WATCHED: Mutex<Watched> =
        Mutex::new(Watched { words: Vec::new(), fonts: Vec::new(), more_fonts: Vec::new(), last_manager: 0 });
    WATCHED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `BSScaleformTranslator::Translate`
type Translate = unsafe extern "win64" fn(*mut c_void, *mut Question);
/// `FontManager::CreateFontHandle`
type FindFont =
    unsafe extern "win64" fn(*mut c_void, *const c_char, u32, is_list: bool, *mut c_void) -> *const FontHandle;

const TRANSLATE: usize = 0x1_422e_74f0;
const FIND_FONT: usize = 0x1_422e_0300;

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
    manager: *mut c_void,
    name: *const c_char,
    flags: u32,
    is_list: bool,
    search: *mut c_void,
) -> *const FontHandle {
    let look = |name: &CStr, flags, is_list| {
        // SAFETY: the signature of the function, and what the game gave. A handle has a font, whose table has these
        // functions, and its name ends with a zero byte.
        let (handle, found) = unsafe {
            let find = mem::transmute::<usize, FindFont>(FIND_FONT);
            let handle = find(manager, name.as_ptr(), flags, is_list, search);
            let found = handle.as_ref().map(|handle| {
                let (font, functions) = (handle.font, &*(*handle.font).functions);
                let name = CStr::from_ptr((functions.name)(font)).to_string_lossy().into_owned();
                (name, style((*font).flags), u16::try_from((functions.count_letters)(font)).unwrap())
            });
            (handle, found)
        };
        watched().fonts.push(FontSearch { name: name.to_string_lossy().into_owned(), style: style(flags), found });
        handle
    };
    // SAFETY: the game vouches for the name.
    let result = look(unsafe { CStr::from_ptr(name) }, flags, is_list);
    let is_new = mem::replace(&mut watched().last_manager, manager.addr()) != manager.addr();
    if is_new {
        let names = watched().more_fonts.clone();
        for name in names {
            let name = std::ffi::CString::new(name).unwrap();
            (0..=(ITALIC | BOLD)).for_each(|style| _ = look(&name, style, false));
        }
    }
    result
}

/// Writes down which words our player asks for.
#[derive(Clone)]
struct Listening {
    words: Rc<Translations>,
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
        let words = Listening { words: Rc::new(words), asked: Rc::clone(&asked) };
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
            movie.advance(FRAME);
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

fn sorted(mut words: Vec<Shown>) -> Vec<Shown> {
    words.sort();
    words
}

fn about(font: &FoundFont) -> (String, Style, u16) {
    (font.name.clone(), font.style, font.letters)
}

#[test]
#[ignore = "needs the game's executable and files"]
fn scratch_all() {
    let files = Files::open(&["Fallout4 - Interface.ba2", "DLCRobot - Main.ba2"]);
    let ours = Ours::read(&files);
    let mut game = game();
    let _watching = Watching::new(&game);
    watched().more_fonts = ours.config.fonts.iter().map(|font| font.alias.clone()).chain(ours.config.fonts.iter().map(|font| font.name.clone()))
        .chain(["Courier New", "$main_font", "roboto condensed", "Eurostile LT Cyr Std", "Eurostile Cyr Std", "$None", "$ConsoleFont", "$OPHeader_Font"].map(str::to_owned)).collect();
    let mut bad = std::collections::BTreeMap::new();
    game.with_scaleform(files.clone(), |scaleform| {
        for menu in MENUS.iter().filter(|menu| !NOT_OPENED.contains(&menu.name)) {
            watched().words.clear();
            watched().fonts.clear();
            watched().last_manager = 0;
            let theirs = {
                let mut movie = scaleform.open(menu.movie).unwrap();
                (0..FRAMES).for_each(|_| movie.advance(FRAME));
                movie.take_requests()
            };
            ours.asked.borrow_mut().clear();
            let (movie, requests) = ours.run(&files, menu.movie);
            if comparable(&requests) != comparable(&theirs) { println!("{} files ours {:?}\n theirs {:?}", menu.name, comparable(&requests), comparable(&theirs)); }
            let (a, b) = (sorted(ours.asked.take()), sorted(mem::take(&mut watched().words)));
            println!("{} words {} {} fonts {}", menu.name, a.len(), b.len(), watched().fonts.len());
            let mut ad = a.clone(); ad.dedup(); let mut bd = b.clone(); bd.dedup();
            if ad != bd { println!("  words only ours {:?}\n  only theirs {:?}", ad.iter().filter(|x| !bd.contains(x)).collect::<Vec<_>>(), bd.iter().filter(|x| !ad.contains(x)).collect::<Vec<_>>()); }
            for f in mem::take(&mut watched().fonts) {
                let o = movie.font(&f.name, f.style).map(|f| about(&f));
                if o != f.found { bad.entry(format!("{f:?} ours {o:?}")).or_insert_with(Vec::new).push(menu.name); }
            }
        }
    });
    for (b, m) in bad { println!("{b} in {} {:?}", m.len(), &m[..m.len().min(4)]); }
}
