//! The fonts of movies, which are in movies themselves.
//!
//! A text names its font by what it is for, such as `$MAIN_Font`. The game looks for that name in the movie with the
//! text, and in those that it imports. If none has it, `Interface\FontConfig.txt` says what the name stands for, and in
//! which movies to look: the libraries, which the game reads when it starts.

mod desktop;
mod movie;

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use f4_ui::movie::fonts::{Font, FontConfig, FontStyle};
use ruffle_core::swf::{
    self, Compression, SwfBuf,
    error::Error,
    write::{write_swf, write_swf_raw_tags},
};
use url::Url;

use self::movie::{FontMovie, imports};
pub use self::{desktop::Desktop, movie::FoundFont};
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
            let font = movie.find_own(name, style)?;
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
        let first = FontMovie::new(first);
        // Few menus have fonts of their own. The others can be large, and nobody needs them a second time.
        if first.has_fonts() {
            imports.keep(key(&path), &Rc::new(first));
        }
        Ok(imports)
    }

    /// The address of the first movie.
    pub fn movie(&self) -> &Url {
        &self.movie
    }

    fn expect_those_of(&self, movie: &SwfBuf) {
        let mut expected = self.expected.borrow_mut();
        for (address, is_named) in imports(movie) {
            let Some(path) = self.movie.join(&address).ok().as_ref().and_then(path_of) else { continue };
            let import = expected.entry(key(&path)).or_default();
            import.times += 1;
            import.is_named |= is_named;
        }
    }

    /// A movie that somebody asks for, if it is an import that was read before: a library, or one that others import too.
    ///
    /// If nobody takes anything out of it by name, an empty movie is enough, as texts find their fonts without it. To go
    /// through thousands of letters for each menu would take longer than all the rest. It also ends the search if movies
    /// import each other.
    pub fn known(&self, path: &str) -> Option<Vec<u8>> {
        let key = key(path);
        let library = self.fonts.library(&key);
        let mut expected = self.expected.borrow_mut();
        let import = expected.get_mut(&key).filter(|import| import.times > 0)?;
        let is_here = || self.arrived.borrow().iter().any(|(known, _)| *known == key);
        let contents = match library {
            Some(library) if import.is_named => uncompressed(library.contents()),
            None if import.is_named || !is_here() => return None,
            _ => empty(),
        };
        import.times -= 1;
        if let Some(library) = library {
            self.keep(key, library);
        }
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

/// A path as it is compared with others, as their case does not count.
fn key(path: &str) -> String {
    path.to_ascii_lowercase()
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

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use f4_ui::movie::fonts::FontConfig;
    use ruffle_core::swf::{self, ExportedAsset, SwfStr, Tag};

    use super::{Fonts, Imports, address, empty};

    /// A movie with these parts.
    fn movie(tags: &[Tag]) -> Vec<u8> {
        let mut file = Vec::new();
        swf::write_swf(swf::HeaderExt::default_with_swf_version(15).swf_header(), tags, &mut file).unwrap();
        file
    }

    fn import(url: &'static str, names: &[&'static str]) -> Tag<'static> {
        let asset = |name: &&'static str| ExportedAsset { id: 7, name: SwfStr::from_utf8_str(name) };
        Tag::ImportAssets2 { url: SwfStr::from_utf8_str(url), imports: names.iter().map(asset).collect() }
    }

    #[test]
    fn libraries_are_empty_if_nobody_takes_anything_out_of_them_by_name() {
        let library = movie(&[Tag::ShowFrame, Tag::ShowFrame]);
        let config = FontConfig::read(b"fontlib \"Interface\\Fonts.swf\"\n");
        let fonts = Rc::new(Fonts::new(config, |_| Some(library.clone())).0);
        for (names, expected) in [(&[][..], empty().unwrap()), (&["$Font"], library.clone())] {
            let first = movie(&[import("FONTS.swf", names), import("fonts.swf", &[]), import("other.swf", &[])]);
            let imports = Imports::new(address("Interface/Menu.swf").unwrap(), &first, Rc::clone(&fonts)).unwrap();
            assert_eq!(imports.known("Interface/Other.swf"), None);
            assert_eq!(imports.known("Interface/fonts.swf").as_ref(), Some(&expected));
            assert_eq!(imports.known("Interface/Fonts.swf").as_ref(), Some(&expected));
            // Whoever asks now wants to show it.
            assert_eq!(imports.known("Interface/fonts.swf"), None);
        }
    }
}
