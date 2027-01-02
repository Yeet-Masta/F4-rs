//! Translates texts of menus as the game's own translator does, and reads the file of fonts as the game does.

use std::{
    ffi::{CStr, CString, c_char, c_void},
    ptr,
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_formats::archive::Archive;
use f4_oracle::{
    data,
    game::{Game, game},
    scaleform::Files,
};
use f4_ui::{
    movie::fonts::{FontConfig, FontStyle},
    translate::{self, Translations},
};
use proptest::prelude::*;

const INTERFACE: &str = "Fallout4 - Interface.ba2";

/// The languages that the owner's archive has.
const LANGUAGES: [&str; 9] = ["de", "en", "es", "esmx", "fr", "it", "pl", "ptbr", "ru"];

/// A `BSResourceNiBinaryStream` with the file in memory, as far as a parser uses it.
#[repr(C)]
struct Stream {
    table: *const StreamTable,
    absolute_position: u64,
    contents: Vec<u8>,
    position: usize,
}

#[repr(C)]
struct StreamTable {
    unused: [usize; 3],
    position: extern "win64" fn(&Stream) -> u64,
    sizes: unsafe extern "win64" fn(&Stream, *mut [u64; 6]),
    read: unsafe extern "win64" fn(&mut Stream, *mut u8, u64) -> u64,
}

static STREAM: StreamTable = StreamTable { unused: [0; 3], position, sizes, read };

extern "win64" fn position(stream: &Stream) -> u64 {
    stream.position as u64
}

/// # Safety
///
/// Only for the game, which gives a place for the sizes. The second is that of the whole file.
unsafe extern "win64" fn sizes(stream: &Stream, sizes: *mut [u64; 6]) {
    // SAFETY: the game gives the place.
    unsafe { (*sizes)[1] = stream.contents.len() as u64 };
}

/// # Safety
///
/// Only for the game, which gives room for so many bytes.
unsafe extern "win64" fn read(stream: &mut Stream, to: *mut u8, most: u64) -> u64 {
    let rest = &stream.contents[stream.position..];
    let count = rest.len().min(most as usize);
    // SAFETY: the game gives the room.
    unsafe { to.copy_from_nonoverlapping(rest.as_ptr(), count) };
    stream.position += count;
    count as u64
}

/// A `BSStreamParserData`, which gives a parser its stream.
#[repr(C)]
struct Source {
    table: *const SourceTable,
    stream: *mut Stream,
}

#[repr(C)]
struct SourceTable {
    destroy: extern "win64" fn(),
    begin: extern "win64" fn() -> bool,
    end: extern "win64" fn(),
    stream: extern "win64" fn(&Source) -> *mut Stream,
}

static SOURCE: SourceTable = SourceTable { destroy: nothing, begin: succeed, end: nothing, stream: stream_of };

extern "win64" fn nothing() {}

extern "win64" fn succeed() -> bool {
    true
}

extern "win64" fn stream_of(source: &Source) -> *mut Stream {
    source.stream
}

/// A `BSStreamParser<wchar_t>`.
#[repr(C)]
struct Parser {
    buffer: [u16; 256],
    position: *mut u16,
    source: *mut Source,
    size: u64,
}

const _: () = assert!(size_of::<Parser>() == 0x218);

/// The game's `BSScaleformTranslator`, without what only Scaleform uses.
#[repr(C)]
struct Translator {
    unused: [u64; 5],
    table: Table,
}

/// The hash table of a `BSTranslator`.
#[repr(C)]
struct Table {
    unused: u32,
    size: u32,
    free: u32,
    last_free: u32,
    end: usize,
    unused_too: u64,
    entries: usize,
}

const _: () = assert!(size_of::<Translator>() == 0x50);

impl Translator {
    fn new() -> Self {
        /// What an entry without another one after it points to.
        const END: usize = 0x1_4386_6c68;
        let table = Table { unused: 0, size: 0, free: 0, last_free: 0, end: END, unused_too: 0, entries: 0 };
        Self { unused: [0; 5], table }
    }

    fn add(&mut self, game: &Game, file: &[u8]) {
        let mut stream = Stream { table: &STREAM, absolute_position: 0, contents: file.to_vec(), position: 0 };
        let mut source = Source { table: &SOURCE, stream: &mut stream };
        let size = file.len() as u64;
        let mut parser = Parser { buffer: [0; 256], position: ptr::null_mut(), source: &mut source, size };
        // SAFETY: the signature of `BSScaleformTranslator::AddTranslations`. All that it uses is there.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut Self, *mut Parser)>(0x1_422e_7340)(self, &mut parser);
        }
    }

    /// What the game shows for a text. `SetResult` has to be [`note_result`].
    fn translate(&mut self, game: &Game, text: &str) -> String {
        /// A `TranslateInfo`.
        #[repr(C)]
        struct Question {
            key: *const u16,
            result: usize,
            instance: usize,
            flags: u8,
        }

        let key: Vec<_> = text.encode_utf16().chain([0]).collect();
        let mut question = Question { key: key.as_ptr(), result: 0, instance: 0, flags: 0 };
        *lock(&RESULT) = None;
        // SAFETY: the signature of `BSScaleformTranslator::Translate`.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut Self, *mut Question)>(0x1_422e_74f0)(self, &mut question);
        }
        // Without a result, Scaleform goes on with the text itself.
        lock(&RESULT).take().unwrap_or_else(|| text.to_owned())
    }
}

/// The last thing that the game gave as the result of a translation.
static RESULT: Mutex<Option<String>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `TranslateInfo::SetResult`
const SET_RESULT: usize = 0x1_4212_f840;

/// # Safety
///
/// Only for the game, which gives a text that ends with a zero.
unsafe extern "win64" fn note_result(_: *mut c_void, text: *const u16, _length: u64) {
    // SAFETY: the game vouches for the text.
    let letters: Vec<_> = (0..).map(|index| unsafe { *text.add(index) }).take_while(|letter| *letter != 0).collect();
    *lock(&RESULT) = Some(String::from_utf16_lossy(&letters));
}

/// A text in all the ways in which a movie may ask for it.
///
/// After `$$`, the game looks for white space with `isspace`, which reads beyond its table for letters above 255. What
/// comes out is chance, so that such texts are left out there.
fn variants(text: &str) -> impl Iterator<Item = String> {
    let is_defined = |text: &String| !text.starts_with("$$") || text.chars().all(|letter| letter <= '\u{ff}');
    [
        text.to_owned(),
        format!("${text}"),
        format!("${text} 12 {{0}}"),
        format!("${text}\tx"),
        format!("{text}\r"),
        text.to_lowercase(),
        text.trim_start_matches('$').to_owned(),
    ]
    .into_iter()
    .filter(is_defined)
}

/// The first of these texts for which the two do not show the same.
fn difference(game: &mut Game, ours: &Translations, theirs: &mut Translator, texts: &[String]) -> Option<String> {
    // SAFETY: the signature of the function that is replaced.
    unsafe {
        game.with_replaced(SET_RESULT, note_result as *const c_void, |game| {
            texts.iter().flat_map(|text| variants(text)).find_map(|text| {
                let (ours, theirs) = (ours.translate(&text), theirs.translate(game, &text));
                (ours != theirs).then(|| format!("{text:?}: ours {ours:?}, theirs {theirs:?}"))
            })
        })
    }
}

fn utf_16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// All words of a file, with those that are not meant to be keys.
fn words(file: &[u8]) -> Vec<String> {
    let letters: Vec<_> = file.as_chunks().0.iter().map(|letter| u16::from_le_bytes(*letter)).collect();
    String::from_utf16_lossy(&letters)
        .split(['\u{feff}', '\t', '\r', '\n'])
        .filter(|word| !word.is_empty() && !word.contains('\0'))
        .map(str::to_owned)
        .collect()
}

#[test]
#[ignore = "needs the game and its archives"]
fn every_text_of_the_game_is_translated_the_same() {
    let archive = Archive::open(&data::folder().join(INTERFACE)).unwrap();
    for language in LANGUAGES {
        let path = translate::path(language);
        let file = archive.read(archive.find(&path).expect("the archive has the language")).unwrap();
        let mut game = game();
        let (mut ours, mut theirs) = (Translations::default(), Translator::new());
        ours.add(&file);
        theirs.add(&game, &file);
        let words = words(&file);
        assert!(ours.len() > 700 && words.len() > 1400, "{language}: {} texts, {} words", ours.len(), words.len());
        assert_eq!(difference(&mut game, &ours, &mut theirs, &words), None, "{language}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, failure_persistence: None, ..ProptestConfig::default() })]

    /// Files of mods, which may lack translations, have empty lines, zeros and letters of any kind, and come one after the
    /// other.
    #[test]
    #[ignore = "needs the game"]
    fn made_up_files_are_translated_the_same(
        files in prop::collection::vec(prop::collection::vec(0..18_usize, 0..120), 1..4),
        odd in any::<bool>(),
    ) {
        const PARTS: [&str; 18] = [
            "$A", "$B", "$a", "$Long", "$", "$$A", "A", "x y", "Ä€😀", "{0} of {1}", "\t", "\t", "\r\n", "\r\n", "\n",
            "\u{feff}", "\0", "a text that is somewhat longer, so that files have several pieces",
        ];
        let (mut ours, mut theirs) = (Translations::default(), Translator::new());
        let mut game = game();
        let mut texts: Vec<_> = PARTS.map(str::to_owned).into();
        for parts in files {
            let text: String = parts.into_iter().map(|part| PARTS[part]).collect();
            let mut file = utf_16(&text);
            if odd {
                file.push(b'$');
            }
            texts.extend(words(&file));
            ours.add(&file);
            theirs.add(&game, &file);
        }
        texts.retain(|text| !text.contains(['\0', '\n', '\t', '\r', '\u{feff}']));
        prop_assert_eq!(difference(&mut game, &ours, &mut theirs, &texts), None);
    }
}

/// Functions of the game that others stand for, until this is dropped.
struct Replaced(Vec<(usize, [u8; 12])>);

impl Replaced {
    /// # Safety
    ///
    /// As for [`Game::replace`], for each.
    unsafe fn new<const N: usize>(game: &mut Game, functions: [(usize, *const c_void); N]) -> Self {
        let mut originals = Self(Vec::new());
        for (address, function) in functions {
            // SAFETY: the address is that of a function, and the caller vouches for the signature.
            unsafe {
                originals.0.push((address, *game.global(address)));
                game.replace(address, function);
            }
        }
        originals
    }
}

impl Drop for Replaced {
    fn drop(&mut self) {
        for (address, start) in &self.0 {
            // SAFETY: the code can be written, and the caller of `new` holds the game.
            unsafe { (*address as *mut [u8; 12]).write(*start) };
        }
    }
}

/// What the game read from a file of fonts.
#[derive(Debug, Default, PartialEq)]
struct Fonts {
    libraries: Vec<String>,
    /// Alias, name and number of the style.
    fonts: Vec<(String, String, u32)>,
    letters_for_names: String,
}

/// The file that the game reads now, and how far it is.
static FILE: Mutex<(Vec<u8>, usize)> = Mutex::new((Vec::new(), 0));
static FONTS: Mutex<Fonts> =
    Mutex::new(Fonts { libraries: Vec::new(), fonts: Vec::new(), letters_for_names: String::new() });

/// Stands for the functions that `ParseFontConfig` uses, and for those of its stream.
mod stand_ins {
    use super::*;

    pub extern "win64" fn open(stream: *mut c_void) -> *mut c_void {
        stream
    }

    pub extern "win64" fn position() -> u64 {
        lock(&FILE).1 as u64
    }

    /// # Safety
    ///
    /// As for [`super::sizes`].
    pub unsafe extern "win64" fn sizes(_: *mut c_void, sizes: *mut [u64; 6]) {
        // SAFETY: the game gives the place.
        unsafe { (*sizes)[1] = lock(&FILE).0.len() as u64 };
    }

    /// # Safety
    ///
    /// As for [`super::read`].
    pub unsafe extern "win64" fn read(_: *mut c_void, to: *mut u8, most: u64) -> u64 {
        let (contents, position) = &mut *lock(&FILE);
        let rest = &contents[*position..];
        let count = rest.len().min(most as usize);
        // SAFETY: the game gives the room.
        unsafe { to.copy_from_nonoverlapping(rest.as_ptr(), count) };
        *position += count;
        count as u64
    }

    /// Stands for `Loader::CreateMovie`, and finds no movie.
    ///
    /// # Safety
    ///
    /// Only for the game, which gives a path that ends with a zero byte.
    pub unsafe extern "win64" fn open_library(_: *mut c_void, path: *const c_char) -> *mut c_void {
        // SAFETY: the game vouches for the path.
        lock(&FONTS).libraries.push(unsafe { latin_1(path) });
        ptr::null_mut()
    }

    /// Stands for `FontMap::MapFont`.
    ///
    /// # Safety
    ///
    /// Only for the game, which gives two names that end with a zero byte.
    pub unsafe extern "win64" fn map_font(
        _: *mut c_void,
        alias: *const c_char,
        name: *const c_char,
        style: u32,
    ) -> bool {
        // SAFETY: the game vouches for the names.
        let (alias, name) = unsafe { (latin_1(alias), latin_1(name)) };
        lock(&FONTS).fonts.push((alias, name, style));
        true
    }
}

/// Text of the game, as we read it.
///
/// # Safety
///
/// It must end with a zero byte.
unsafe fn latin_1(text: *const c_char) -> String {
    // SAFETY: the caller vouches for it.
    f4_ui::movie::decode(unsafe { CStr::from_ptr(text) }.to_bytes()).into_owned()
}

/// The `GFx::Loader` that the game has after Scaleform was started.
fn loader(game: &mut Game) -> *mut c_void {
    const MANAGER: usize = 0x1_458d_e410;
    game.with_scaleform(Files::open(&[INTERFACE]), |_| ());
    // SAFETY: the start has set the address of the `BSScaleformManager`, which has the loader here.
    unsafe { (*game.global::<*const *mut c_void>(MANAGER)).add(2).read() }
}

/// Lets the game read a file of fonts.
fn read_fonts(game: &mut Game, file: &[u8]) -> Fonts {
    /// A `BSScaleformManager`, as far as this uses it.
    #[repr(C)]
    struct Manager {
        unused: [usize; 2],
        loader: *mut c_void,
        unused_too: [usize; 3],
        letters_for_names: *const c_char,
        length: [u16; 2],
    }

    let loader = loader(game);
    *lock(&FILE) = (file.to_vec(), 0);
    *lock(&FONTS) = Fonts::default();
    let mut manager =
        Manager { unused: [0; 2], loader, unused_too: [0; 3], letters_for_names: ptr::null(), length: [0; 2] };
    // SAFETY: the signatures of `BSResourceNiBinaryStream`, its destructor and its functions, of `Loader::CreateMovie`
    // and `FontMap::MapFont`, without arguments that we do not look at. Then that of `ParseFontConfig`.
    unsafe {
        let _replaced = Replaced::new(
            game,
            [
                (0x1_41b9_3740, stand_ins::open as *const c_void),
                (0x1_4211_2a80, stand_ins::open as *const c_void),
                (0x1_4297_7190, succeed as *const c_void),
                (0x1_4297_71a0, nothing as *const c_void),
                (0x1_41b9_3b90, stand_ins::position as *const c_void),
                (0x1_41b9_3ba0, stand_ins::sizes as *const c_void),
                (0x1_41b9_3d00, stand_ins::read as *const c_void),
                (0x1_4204_1120, stand_ins::open_library as *const c_void),
                (0x1_422e_5180, stand_ins::map_font as *const c_void),
            ],
        );
        game.function::<unsafe extern "win64" fn(*mut Manager)>(0x1_4211_13e0)(&mut manager);
    }
    let mut fonts = std::mem::take(&mut *lock(&FONTS));
    // If the file ends right after this word, the game looks for a movie with that name, which nobody has.
    fonts.libraries.retain(|path| !path.eq_ignore_ascii_case("fontlib"));
    if !manager.letters_for_names.is_null() {
        // SAFETY: a text of the game.
        fonts.letters_for_names = unsafe { latin_1(manager.letters_for_names) };
    }
    fonts
}

/// What we read, in the same form.
fn our_fonts(config: &FontConfig) -> Fonts {
    let number = |style| match style {
        FontStyle::Normal => 0,
        FontStyle::Italic => 1,
        FontStyle::Bold => 2,
        FontStyle::BoldItalic => 3,
        FontStyle::AsAsked => 0x10,
    };
    let fonts = config.fonts.iter().map(|font| (font.alias.clone(), font.name.clone(), number(font.style)));
    Fonts {
        libraries: config.libraries.clone(),
        fonts: fonts.collect(),
        letters_for_names: config.letters_for_names.clone(),
    }
}

/// Leaves out the fonts that the game's map would not take, as `the_first_font_of_a_name_counts` shows.
fn without_repetitions(mut fonts: Fonts) -> Fonts {
    let mut known = Vec::new();
    fonts.fonts.retain(|(alias, ..)| {
        let alias = alias.to_ascii_lowercase();
        let is_new = !known.contains(&alias);
        known.push(alias);
        is_new
    });
    fonts
}

#[test]
#[ignore = "needs the game and its archives"]
fn the_first_font_of_a_name_counts() {
    type Map = unsafe extern "win64" fn(*mut c_void, *const c_char, *const c_char, u32, f32) -> bool;

    let mut game = game();
    let _ = loader(&mut game);
    // `FontMap::FontMap` in memory of our own, which is larger than it.
    let mut map = [0u64; 16];
    // SAFETY: the signatures of the constructor and of `MapFont`. Scaleform has been started.
    let taken = unsafe {
        game.function::<unsafe extern "win64" fn(*mut u64)>(0x1_422e_4910)(map.as_mut_ptr());
        let add: Map = game.function(0x1_422e_5180);
        [c"$Test", c"$TEST", c"$Other"]
            .map(|alias| add(map.as_mut_ptr().cast(), alias.as_ptr(), c"Arial".as_ptr(), 0, 1.0))
    };
    assert_eq!(taken, [true, false, true]);
}

#[test]
#[ignore = "needs the game and its archives"]
fn the_file_of_fonts_says_the_same() {
    let archive = Archive::open(&data::folder().join(INTERFACE)).unwrap();
    let file = archive.read(archive.find(r"Interface\FontConfig.txt").unwrap()).unwrap();
    let config = FontConfig::read(&file);
    let theirs = read_fonts(&mut game(), &file);
    assert!(!config.libraries.is_empty() && config.fonts.len() > 5 && config.letters_for_names.len() > 50);
    assert_eq!(our_fonts(&config), without_repetitions(theirs));
}

#[test]
#[ignore = "needs the game and its archives"]
fn the_same_names_are_allowed() {
    /// A `BSScaleformManager` that has only these letters.
    #[repr(C)]
    struct Manager {
        unused: [usize; 6],
        letters: *const c_char,
        length: [u16; 2],
    }

    let game = game();
    let letters = "aäЖ 😀b\"";
    let config = FontConfig { letters_for_names: letters.to_owned(), ..FontConfig::default() };
    let letters = CString::new(letters).unwrap();
    let length = [letters.count_bytes() as u16; 2];
    let manager = Manager { unused: [0; 6], letters: letters.as_ptr(), length };
    for name in ["", "a", "ab", "äЖ", "ö", "aö", "Ж😀", "😁", "a\"", "A"] {
        let text = CString::new(name).unwrap();
        // SAFETY: the signature of `IsNameValidUTF8` and `IsNameValidANSI`.
        let [utf_8, bytes] = unsafe {
            [0x1_4211_1b60, 0x1_4211_1a90].map(|address| {
                let is_valid: unsafe extern "win64" fn(*const Manager, *const c_char) -> bool = game.function(address);
                is_valid(&manager, text.as_ptr())
            })
        };
        assert_eq!(config.allows_name(name), utf_8, "{name:?}");
        if name.is_ascii() {
            assert_eq!(config.allows_name(name), bytes, "{name:?} as bytes");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    #[ignore = "needs the game and its archives"]
    fn made_up_files_of_fonts_say_the_same(parts in prop::collection::vec(0..19_usize, 0..80)) {
        const PARTS: [&str; 19] = [
            "fontlib \"Interface\\a.swf\"", "FontLib \"b.swf\"", "map \"$A\" = \"One\" Normal", "MAP \"$B\" = \"Two\" bold",
            "map \"$a\" = \"Three\" Italic", "map \"$C\"  \"Four\" BoldItalic", "map \"$D\" = \"Five\" Thin", "map",
            "validNameChars \"abc ÄÖ\"", "fontlib", "\"", " ", "\n", "\r\n", "\r\n", "\n", "nothing", "x[", "\0",
        ];
        let mut file: Vec<u8> = parts.iter().flat_map(|part| PARTS[*part].bytes()).collect();
        // A bracket ends the file, so that there is one only now and then.
        if parts.len() % 5 == 0 {
            file.extend(b"\n[end]\nfontlib \"c.swf\"\n");
        }
        let theirs = read_fonts(&mut game(), &file);
        prop_assert_eq!(our_fonts(&FontConfig::read(&file)), without_repetitions(theirs));
    }
}
