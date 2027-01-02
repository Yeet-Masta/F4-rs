//! Pictures that the game lends to movies, such as the map in the Pip-Boy. Scripts load them by their names, with
//! `img://` in front.

use std::{collections::HashMap, rc::Rc};

use png::{BitDepth, ColorType, Encoder, EncodingError};

/// A picture of the game.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    size: [u32; 2],
    pixels: Vec<u8>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Picture").field("size", &self.size).finish_non_exhaustive()
    }
}

impl Picture {
    /// A picture of this width and height. Its pixels go from left to right and then down, each with red, green, blue
    /// and how solid it is. Nothing if their number is another, or there are none.
    pub fn new(size: [u32; 2], pixels: Vec<u8>) -> Option<Self> {
        const BYTES: usize = 4;
        let [width, height] = size.map(|length| usize::try_from(length).ok());
        let length = width?.checked_mul(height?)?.checked_mul(BYTES)?;
        (length > 0 && length == pixels.len()).then_some(Self { size, pixels })
    }

    /// Width and height.
    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    /// A file with the picture, as Ruffle takes only files. It is made quickly, and not small.
    fn file(&self) -> Result<Vec<u8>, EncodingError> {
        let mut file = Vec::new();
        let mut encoder = Encoder::new(&mut file, self.size[0], self.size[1]);
        encoder.set_color(ColorType::Rgba);
        encoder.set_depth(BitDepth::Eight);
        encoder.set_compression(png::Compression::NoCompression);
        encoder.write_header()?.write_image_data(&self.pixels)?;
        Ok(file)
    }
}

/// The pictures that movies can load now.
///
/// Several parts of the game can lend the same picture. It is there until the last one has taken it back. A movie that
/// has loaded it keeps it.
#[derive(Debug, Default)]
pub struct Pictures {
    /// By their names in small letters, as their case does not count.
    lent: HashMap<String, Lent>,
}

#[derive(Debug)]
struct Lent {
    picture: Rc<Picture>,
    /// How many have lent it.
    times: u32,
}

impl Pictures {
    /// Lets movies load a picture by this name. If there is one with the name already, that one stays, and this only
    /// counts as one more who lends it. A picture without a name is not lent.
    pub fn lend(&mut self, name: &str, picture: &Rc<Picture>) {
        if !name.is_empty() {
            let new = || Lent { picture: Rc::clone(picture), times: 0 };
            self.lent.entry(name.to_ascii_lowercase()).or_insert_with(new).times += 1;
        }
    }

    /// Takes back what was lent once by this name.
    pub fn take_back(&mut self, name: &str) {
        let name = name.to_ascii_lowercase();
        if let Some(lent) = self.lent.get_mut(&name) {
            lent.times -= 1;
            if lent.times == 0 {
                self.lent.remove(&name);
            }
        }
    }

    /// The picture that movies get for a name.
    pub fn get(&self, name: &str) -> Option<&Rc<Picture>> {
        self.lent.get(&name.to_ascii_lowercase()).map(|lent| &lent.picture)
    }

    /// A file with the picture of this name.
    pub(crate) fn file(&self, name: &str) -> Option<Vec<u8>> {
        self.get(name)?.file().ok()
    }
}
