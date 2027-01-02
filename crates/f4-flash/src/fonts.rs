//! The fonts of movies, which are in movies themselves.
//!
//! A text names its font by what it is for, such as `$MAIN_Font`. The game looks for that name in the movies that the
//! one with the text imports. If none has it, `Interface\FontConfig.txt` says what the name stands for, and in which
//! movies to look: the libraries, which the game reads when it starts.

use std::{cell::RefCell, collections::HashMap, fmt, iter::from_fn, ops::Range, rc::Rc};

use f4_ui::movie::fonts::{Font, FontConfig, FontStyle};
use ruffle_core::{
    backend::ui::{
        DialogResultFuture, FileFilter, FontDefinition, FullscreenError, MouseCursor, MultiDialogResultFuture,
        NullUiBackend, UiBackend,
    },
    font::FontQuery,
    swf::{
        self, Compression, Font2, FontFlag, SwfBuf, SwfStr, Tag, TagCode, UTF_8,
        error::Error,
        extensions::ReadSwfExt,
        read::Reader,
        write::{write_swf, write_swf_raw_tags},
    },
};
use unic_langid::LanguageIdentifier;
use url::Url;

use crate::requests::{address, path_of};

/// Whether letters are bold or slanted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Style {
    /// Whether they are bold.
    pub is_bold: bool,
    /// Whether they are slanted.
    pub is_italic: bool,
}

impl Style {
    const PLAIN: Self = Self { is_bold: false, is_italic: false };

    /// The style to look for when a menu asks for `self`, and the file of fonts says something about it.
    fn changed_by(self, style: FontStyle) -> Self {
        match style {
            FontStyle::AsAsked => self,
            FontStyle::Normal => Self::PLAIN,
            FontStyle::Bold => Self { is_bold: true, is_italic: false },
            FontStyle::Italic => Self { is_bold: false, is_italic: true },
            FontStyle::BoldItalic => Self { is_bold: true, is_italic: true },
        }
    }
}

/// A font within a movie.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundFont {
    /// Its own name, such as `Roboto Condensed`.
    pub name: String,
    /// How its letters are drawn.
    pub style: Style,
    /// How many letters it has.
    pub letters: u16,
    /// Where it is among the bytes of the movie, as a tag.
    place: Range<usize>,
}

/// A movie that has fonts. They are only read when somebody needs them, as some have thousands of letters.
pub struct FontMovie {
    movie: SwfBuf,
    fonts: Vec<FoundFont>,
    /// The names under which it gives its fonts to others, each with the place of the font in the list.
    exported: Vec<(String, usize)>,
}

impl fmt::Debug for FontMovie {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("FontMovie").field("fonts", &self.fonts).finish_non_exhaustive()
    }
}

impl FontMovie {
    fn new(movie: SwfBuf) -> Self {
        let mut fonts = Vec::new();
        let mut ids = HashMap::new();
        let mut exported = Vec::new();
        for tag in tags(&movie) {
            if let Some((id, font)) = tag.font() {
                ids.insert(id, fonts.len());
                fonts.push(font);
            }
            exported.extend(tag.exports().filter_map(|(id, name)| Some((name, *ids.get(&id)?))));
        }
        Self { movie, fonts, exported }
    }

    /// The font with this name, which is its own or one that others know it by.
    fn find(&self, name: &str, style: Style) -> Option<&FoundFont> {
        let of_this_name = self.fonts.iter().filter(|font| font.name.eq_ignore_ascii_case(name));
        let exported = self.exported.iter().filter(|(known, _)| known == name).map(|(_, place)| &self.fonts[*place]);
        of_this_name.chain(exported).find(|font| font.style == style)
    }

    /// Reads one of its fonts, with all letters.
    fn read(&self, font: &FoundFont) -> Option<Font2<'_>> {
        let version = self.movie.header.version();
        match Reader::new(&self.movie.data[font.place.clone()], version).read_tag() {
            Ok(Tag::DefineFont2(font)) => Some(*font),
            _ => None,
        }
    }
}

/// The fonts that are there for all movies. They are read once.
#[derive(Debug, Default)]
pub struct Fonts {
    /// What the names of fonts in menus stand for.
    aliases: Vec<Font>,
    /// By their paths, as [`key`] makes them.
    libraries: Vec<(String, Rc<FontMovie>)>,
}

impl Fonts {
    /// Takes what the file of fonts says, and its libraries out of `read`, which has the contents of a path. Gives the
    /// paths of libraries that are not there or broken, too. Those are left out.
    pub fn new(config: FontConfig, mut read: impl FnMut(&str) -> Option<Vec<u8>>) -> (Self, Vec<String>) {
        let (mut libraries, mut missing) = (Vec::new(), Vec::new());
        for path in config.libraries {
            let movie = read(&path).and_then(|contents| swf::decompress_swf(&contents[..]).ok());
            match movie.zip(address(&path).ok().and_then(|address| path_of(&address))) {
                Some((movie, place)) => libraries.push((key(&place), Rc::new(FontMovie::new(movie)))),
                None => missing.push(path),
            }
        }
        (Self { aliases: config.fonts, libraries }, missing)
    }

    fn library(&self, key: &str) -> Option<&Rc<FontMovie>> {
        self.libraries.iter().find(|(known, _)| known == key).map(|(_, movie)| movie)
    }

    /// The font in the libraries that a name stands for, or that has this name itself.
    fn find(&self, name: &str, style: Style) -> Option<(Rc<FontMovie>, FoundFont)> {
        let alias = self.aliases.iter().find(|font| font.alias.eq_ignore_ascii_case(name));
        let (name, style) = alias.map_or((name, style), |font| (&font.name, style.changed_by(font.style)));
        self.libraries.iter().find_map(|(_, movie)| {
            let mut fonts = movie.fonts.iter();
            let font = fonts.find(|font| font.style == style && font.name.eq_ignore_ascii_case(name))?;
            Some((Rc::clone(movie), font.clone()))
        })
    }
}

/// A movie from which others import something, and that was not asked for yet.
#[derive(Debug, Default)]
struct Expected {
    /// How often it will be asked for.
    times: usize,
    /// Whether anybody takes something out of it by name. If not, they only want its fonts to be there.
    is_named: bool,
}

/// What the movies in one player import from others.
pub struct Imports {
    /// The address of the first movie, from which all others start.
    movie: Url,
    fonts: Rc<Fonts>,
    /// By their paths, as [`key`] makes them.
    expected: RefCell<HashMap<String, Expected>>,
    /// The movies in which texts look for fonts, by their paths: the first one, and then the imports in their order.
    arrived: RefCell<Vec<(String, Rc<FontMovie>)>>,
}

impl Imports {
    /// For a player whose first movie has this address and these contents.
    pub fn new(movie: Url, contents: &[u8], fonts: Rc<Fonts>) -> Result<Self, Error> {
        let path = path_of(&movie).unwrap_or_default();
        let imports = Self { movie, fonts, expected: RefCell::default(), arrived: RefCell::default() };
        let first = swf::decompress_swf(contents)?;
        imports.expect_those_of(&first);
        imports.keep(key(&path), &Rc::new(FontMovie::new(first)));
        Ok(imports)
    }

    /// The address of the first movie.
    pub fn movie(&self) -> &Url {
        &self.movie
    }

    fn expect_those_of(&self, movie: &SwfBuf) {
        let mut expected = self.expected.borrow_mut();
        for (address, is_named) in tags(movie).filter_map(|tag| tag.import()) {
            let Some(path) = self.movie.join(&address).ok().as_ref().and_then(path_of) else { continue };
            let import = expected.entry(key(&path)).or_default();
            import.times += 1;
            import.is_named |= is_named;
        }
    }

    /// A movie that somebody asks for, if it is an import that was read before: a library, or one that others import too.
    ///
    /// If nobody takes anything out of a library by name, an empty movie is enough, as texts find their fonts without it.
    /// To go through thousands of letters for each menu would take longer than all the rest.
    pub fn known(&self, path: &str) -> Option<Vec<u8>> {
        let key = key(path);
        let library = self.fonts.library(&key);
        let arrived =
            || self.arrived.borrow().iter().find(|(known, _)| *known == key).map(|(_, movie)| Rc::clone(movie));
        let movie = library.cloned().or_else(arrived)?;
        let is_named = {
            let mut expected = self.expected.borrow_mut();
            let import = expected.get_mut(&key).filter(|import| import.times > 0)?;
            import.times -= 1;
            import.is_named
        };
        let contents = if is_named || library.is_none() { uncompressed(&movie.movie) } else { empty() };
        self.keep(key, &movie);
        contents.ok()
    }

    fn keep(&self, key: String, movie: &Rc<FontMovie>) {
        let mut arrived = self.arrived.borrow_mut();
        if arrived.iter().all(|(known, _)| *known != key) {
            arrived.push((key, Rc::clone(movie)));
        }
    }

    /// Looks at a file that somebody asked for, before the player gets it. Movies come back uncompressed, so that it is
    /// done only once.
    pub fn arrive(&self, path: &str, contents: Vec<u8>) -> Vec<u8> {
        let Ok(movie) = swf::decompress_swf(&contents[..]) else { return contents };
        self.expect_those_of(&movie);
        let contents = uncompressed(&movie).unwrap_or(contents);
        let key = key(path);
        let is_import = self.expected.borrow_mut().get_mut(&key).is_some_and(|import| {
            let is_import = import.times > 0;
            import.times = import.times.saturating_sub(1);
            is_import
        });
        if is_import {
            self.keep(key, &Rc::new(FontMovie::new(movie)));
        }
        contents
    }

    /// The font that texts get which ask for this name. Without one in this style they get the plain one.
    pub fn font(&self, name: &str, style: Style) -> Option<(Rc<FontMovie>, FoundFont)> {
        let arrived = self.arrived.borrow();
        let find = |style| {
            let imported =
                arrived.iter().find_map(|(_, movie)| Some((Rc::clone(movie), movie.find(name, style)?.clone())));
            imported.or_else(|| self.fonts.find(name, style))
        };
        find(style).or_else(|| find(Style::PLAIN))
    }
}

/// Gives Ruffle the fonts that it asks for. All else that a desktop has is not there for movies.
pub struct Desktop {
    imports: Rc<Imports>,
    nothing: NullUiBackend,
}

impl Desktop {
    pub fn new(imports: Rc<Imports>) -> Self {
        Self { imports, nothing: NullUiBackend::new() }
    }
}

impl UiBackend for Desktop {
    /// The font gets the name and style that were asked for, as Ruffle finds it by them.
    fn load_device_font(&self, query: &FontQuery, register: &mut dyn FnMut(FontDefinition)) {
        let style = Style { is_bold: query.is_bold, is_italic: query.is_italic };
        let Some((movie, found)) = self.imports.font(&query.name, style) else { return };
        if let Some(mut font) = movie.read(&found) {
            font.name = SwfStr::from_utf8_str(&query.name);
            font.flags.set(FontFlag::IS_BOLD, query.is_bold);
            font.flags.set(FontFlag::IS_ITALIC, query.is_italic);
            register(FontDefinition::SwfTag(font, UTF_8));
        }
    }

    fn sort_device_fonts(&self, query: &FontQuery, register: &mut dyn FnMut(FontDefinition)) -> Vec<FontQuery> {
        self.nothing.sort_device_fonts(query, register)
    }

    fn mouse_visible(&self) -> bool {
        self.nothing.mouse_visible()
    }

    fn set_mouse_visible(&mut self, is_visible: bool) {
        self.nothing.set_mouse_visible(is_visible);
    }

    fn set_mouse_cursor(&mut self, cursor: MouseCursor) {
        self.nothing.set_mouse_cursor(cursor);
    }

    fn clipboard_content(&mut self) -> String {
        self.nothing.clipboard_content()
    }

    fn set_clipboard_content(&mut self, content: String) {
        self.nothing.set_clipboard_content(content);
    }

    fn set_fullscreen(&mut self, is_full: bool) -> Result<(), FullscreenError> {
        self.nothing.set_fullscreen(is_full)
    }

    fn display_root_movie_download_failed_message(&self, is_invalid: bool, error: String) {
        self.nothing.display_root_movie_download_failed_message(is_invalid, error);
    }

    fn message(&self, message: &str) {
        self.nothing.message(message);
    }

    fn open_virtual_keyboard(&self) {
        self.nothing.open_virtual_keyboard();
    }

    fn close_virtual_keyboard(&self) {
        self.nothing.close_virtual_keyboard();
    }

    fn language(&self) -> LanguageIdentifier {
        self.nothing.language()
    }

    fn display_unsupported_video(&self, address: Url) {
        self.nothing.display_unsupported_video(address);
    }

    fn display_file_open_dialog(&mut self, filters: Vec<FileFilter>) -> Option<DialogResultFuture> {
        self.nothing.display_file_open_dialog(filters)
    }

    fn display_file_open_dialog_multiple(&mut self, filters: Vec<FileFilter>) -> Option<MultiDialogResultFuture> {
        self.nothing.display_file_open_dialog_multiple(filters)
    }

    fn display_file_save_dialog(&mut self, name: String, title: String) -> Option<DialogResultFuture> {
        self.nothing.display_file_save_dialog(name, title)
    }

    fn close_file_dialog(&mut self) {
        self.nothing.close_file_dialog();
    }
}

/// A path as it is compared with others, as their case does not count.
fn key(path: &str) -> String {
    path.to_ascii_lowercase()
}

/// A part of a movie that was not read yet.
struct RawTag<'a> {
    code: u16,
    contents: &'a [u8],
    /// Where it is in the movie, with its code and length.
    place: Range<usize>,
    version: u8,
}

/// The parts of a movie, up to one that is cut off.
fn tags(movie: &SwfBuf) -> impl Iterator<Item = RawTag<'_>> {
    let version = movie.header.version();
    let mut reader = Reader::new(&movie.data, version);
    from_fn(move || {
        let begin = reader.pos(&movie.data);
        let (code, length) = reader.read_tag_code_and_length().ok()?;
        let contents = reader.read_slice(length).ok()?;
        Some(RawTag { code, contents, place: begin..reader.pos(&movie.data), version })
    })
}

impl<'a> RawTag<'a> {
    fn is(&self, code: TagCode) -> bool {
        self.code == code as u16
    }

    fn reader(&self) -> Reader<'a> {
        Reader::new(self.contents, self.version)
    }

    /// The font and its number in the movie, if this is one with a name.
    fn font(&self) -> Option<(u16, FoundFont)> {
        if !self.is(TagCode::DefineFont2) && !self.is(TagCode::DefineFont3) {
            return None;
        }
        let mut reader = self.reader();
        let id = reader.read_u16().ok()?;
        let flags = FontFlag::from_bits_retain(reader.read_u8().ok()?);
        let _language = reader.read_u8().ok()?;
        let length = reader.read_u8().ok()?;
        let name = String::from_utf8_lossy(reader.read_slice(length.into()).ok()?);
        let letters = reader.read_u16().ok()?;
        let style =
            Style { is_bold: flags.contains(FontFlag::IS_BOLD), is_italic: flags.contains(FontFlag::IS_ITALIC) };
        let name = name.trim_end_matches('\0').to_owned();
        Some((id, FoundFont { name, style, letters, place: self.place.clone() }))
    }

    /// The numbers and names of what it gives to other movies.
    fn exports(&self) -> impl Iterator<Item = (u16, String)> + use<'a> {
        let is_list = self.is(TagCode::ExportAssets) || self.is(TagCode::SymbolClass);
        let mut reader = self.reader();
        let count = if is_list { reader.read_u16().unwrap_or(0) } else { 0 };
        (0..count).map_while(move |_| Some((reader.read_u16().ok()?, text(reader.read_str().ok()?))))
    }

    /// The address of a movie from which it imports something, and whether it says what.
    fn import(&self) -> Option<(String, bool)> {
        let has_digest = self.is(TagCode::ImportAssets2);
        if !has_digest && !self.is(TagCode::ImportAssets) {
            return None;
        }
        let mut reader = self.reader();
        let address = text(reader.read_str().ok()?);
        if has_digest {
            let _reserved = reader.read_u16().ok()?;
        }
        let count = reader.read_u16().ok()?;
        // Ruffle does not ask for such a movie.
        (!address.is_empty()).then_some((address, count > 0))
    }
}

fn text(text: &SwfStr) -> String {
    text.to_str_lossy(UTF_8).into_owned()
}

/// The file of a movie, without compression.
fn uncompressed(movie: &SwfBuf) -> Result<Vec<u8>, Error> {
    let mut header = movie.header.swf_header().clone();
    header.compression = Compression::None;
    let mut file = Vec::new();
    write_swf_raw_tags(&header, &movie.data, &mut file)?;
    Ok(file)
}

/// The file of a movie with nothing in it.
fn empty() -> Result<Vec<u8>, Error> {
    const VERSION: u8 = 15;
    let header = swf::HeaderExt::default_with_swf_version(VERSION).swf_header().clone();
    let mut file = Vec::new();
    write_swf(&swf::Header { compression: Compression::None, ..header }, &[], &mut file)?;
    Ok(file)
}
