//! Movies that have fonts for others.

use std::{cell::RefCell, collections::HashMap, fmt, iter::from_fn, ops::Range, rc::Rc};

use ruffle_core::{
    font::{self, FontMetrics, FontRenderer},
    swf::{Font2, FontFlag, Glyph, SwfBuf, SwfStr, Tag, TagCode, Twips, UTF_8, extensions::ReadSwfExt, read::Reader},
};

use super::Style;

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
    /// The fonts that were read, by where they are.
    read: RefCell<HashMap<usize, Rc<Letters>>>,
}

impl fmt::Debug for FontMovie {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("FontMovie").field("fonts", &self.fonts).finish_non_exhaustive()
    }
}

impl FontMovie {
    pub fn new(movie: SwfBuf) -> Self {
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
        Self { movie, fonts, exported, read: RefCell::default() }
    }

    /// All of the movie.
    pub fn contents(&self) -> &SwfBuf {
        &self.movie
    }

    /// Whether it has any fonts.
    pub fn has_fonts(&self) -> bool {
        !self.fonts.is_empty()
    }

    /// Its font that has this name itself.
    pub fn find_own(&self, name: &str, style: Style) -> Option<&FoundFont> {
        self.fonts.iter().find(|font| font.style == style && font.name.eq_ignore_ascii_case(name))
    }

    /// Its font that has this name, or that others know by it.
    pub fn find(&self, name: &str, style: Style) -> Option<&FoundFont> {
        let mut exported =
            self.exported.iter().filter(|(known, _)| known == name).map(|(_, place)| &self.fonts[*place]);
        self.find_own(name, style).or_else(|| exported.find(|font| font.style == style))
    }

    /// The letters of one of its fonts. They are read when somebody first needs them.
    pub fn letters(&self, font: &FoundFont) -> Option<Rc<Letters>> {
        if let Some(letters) = self.read.borrow().get(&font.place.start) {
            return Some(Rc::clone(letters));
        }
        let version = self.movie.header.version();
        let Ok(Tag::DefineFont2(tag)) = Reader::new(&self.movie.data[font.place.clone()], version).read_tag() else {
            return None;
        };
        let letters = Rc::new(Letters::new(*tag));
        self.read.borrow_mut().insert(font.place.start, Rc::clone(&letters));
        Some(letters)
    }
}

/// The letters of a font. Ruffle gets each one when a text first has it.
#[derive(Debug)]
pub struct Letters {
    shapes: HashMap<u16, Glyph>,
    metrics: FontMetrics,
    /// What is added to the room between two letters, which is less than nothing if they move together.
    kerning: HashMap<(u16, u16), Twips>,
}

impl Letters {
    fn new(font: Font2) -> Self {
        /// The size of the square in which letters are drawn, by the version of the font.
        const SIZES: [f32; 2] = [1024.0, 20480.0];

        let layout = font.layout.as_ref();
        let metrics = FontMetrics {
            scale: if font.version < 3 { SIZES[0] } else { SIZES[1] },
            ascent: layout.map_or(0, |layout| layout.ascent.into()),
            descent: layout.map_or(0, |layout| layout.descent.into()),
            leading: layout.map_or(0, |layout| layout.leading),
        };
        let pairs = layout.into_iter().flat_map(|layout| &layout.kerning);
        let kerning = pairs.map(|pair| ((pair.left_code, pair.right_code), pair.adjustment)).collect();
        Self { shapes: font.glyphs.into_iter().map(|glyph| (glyph.code, glyph)).collect(), metrics, kerning }
    }
}

/// Fonts have no letters beyond those that two bytes can say, and Ruffle only looks at these bytes.
fn code(letter: char) -> u16 {
    letter as u16
}

/// Letters of a font for Ruffle.
#[derive(Debug)]
pub struct Drawer(pub Rc<Letters>);

impl FontRenderer for Drawer {
    fn scale(&self) -> f32 {
        self.0.metrics.scale
    }

    fn get_font_metrics(&self) -> FontMetrics {
        self.0.metrics
    }

    fn has_kerning_info(&self) -> bool {
        !self.0.kerning.is_empty()
    }

    fn render_glyph(&self, letter: char) -> Option<font::Glyph> {
        Some(font::Glyph::from_swf(letter, self.0.shapes.get(&code(letter))?.clone()))
    }

    fn calculate_kerning(&self, left: char, right: char) -> Twips {
        self.0.kerning.get(&(code(left), code(right))).copied().unwrap_or_default()
    }
}

/// The addresses of the movies from which a movie imports something, each with whether it says what it wants.
pub fn imports(movie: &SwfBuf) -> impl Iterator<Item = (String, bool)> {
    tags(movie).filter_map(|tag| tag.import())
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

#[cfg(test)]
mod tests {
    use ruffle_core::swf::Language;

    use super::*;

    #[test]
    fn fonts_of_old_movies_are_drawn_in_a_smaller_square() {
        let scale = |version| {
            let name = SwfStr::from_utf8_str("Overseer");
            let (language, flags) = (Language::Latin, FontFlag::empty());
            Letters::new(Font2 { version, id: 1, name, language, layout: None, glyphs: Vec::new(), flags })
                .metrics
                .scale
        };
        assert_eq!([2, 3].map(scale), [1024.0, 20480.0]);
    }
}
