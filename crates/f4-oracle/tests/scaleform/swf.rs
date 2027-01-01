//! Reads the few parts of a `.swf` file that say what its own timeline shows, without any of the game's code.

use std::{collections::BTreeMap, io::Read};

use f4_oracle::player::Place;
use flate2::read::ZlibDecoder;

/// What a movie says about itself.
pub struct Swf {
    /// Frames per second.
    pub rate: f32,
    /// What is shown in each frame, from back to front.
    pub frames: Vec<Vec<Placed>>,
    /// Whether scripts can change what is shown.
    pub has_scripts: bool,
}

/// Something on the timeline.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// Only some things have one.
    pub name: Option<String>,
    pub place: Place,
}

/// The kinds of tags that are looked at.
mod tag {
    pub const END: u16 = 0;
    pub const SHOW_FRAME: u16 = 1;
    pub const PLACE_2: u16 = 26;
    pub const REMOVE_2: u16 = 28;
    pub const PLACE_3: u16 = 70;
    pub const SCRIPTS: [u16; 4] = [12, 59, 72, 82];
}

/// Reads numbers of any number of bits, the highest bit first, and whole bytes.
struct Bits<'a> {
    bytes: &'a [u8],
    bit: usize,
}

impl<'a> Bits<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, bit: 0 }
    }

    fn unsigned(&mut self, count: u32) -> u32 {
        (0..count).fold(0, |number, _| {
            let bit = self.bytes[self.bit / 8] >> (7 - self.bit % 8) & 1;
            self.bit += 1;
            number << 1 | u32::from(bit)
        })
    }

    fn signed(&mut self, count: u32) -> i32 {
        let number = self.unsigned(count).cast_signed();
        let unused = 32 - count;
        if count == 0 { 0 } else { number << unused >> unused }
    }

    fn flag(&mut self) -> bool {
        self.unsigned(1) != 0
    }

    /// Goes on with the next whole byte.
    fn align(&mut self) {
        self.bit = self.bit.next_multiple_of(8);
    }

    fn bytes(&mut self, count: usize) -> &'a [u8] {
        self.align();
        let start = self.bit / 8;
        self.bit += count * 8;
        &self.bytes[start..start + count]
    }

    fn u16(&mut self) -> u16 {
        u16::from_le_bytes(self.bytes(2).try_into().unwrap())
    }

    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.bytes(4).try_into().unwrap())
    }

    fn text(&mut self) -> String {
        self.align();
        let rest = &self.bytes[self.bit / 8..];
        let length = rest.iter().position(|&byte| byte == 0).unwrap();
        String::from_utf8_lossy(&self.bytes(length + 1)[..length]).into_owned()
    }

    /// Two numbers that come after how many bits they have.
    fn pair(&mut self) -> [i32; 2] {
        let count = self.unsigned(5);
        [self.signed(count), self.signed(count)]
    }

    /// A matrix, as the place that it leads to.
    fn place(&mut self) -> Place {
        /// The number that stands for 1.
        const ONE: f64 = 65536.0;
        /// Places are in parts of a pixel.
        const PARTS: f64 = 20.0;

        self.align();
        let [a, d] = if self.flag() { self.pair().map(f64::from) } else { [ONE; 2] };
        let [b, c] = if self.flag() { self.pair().map(f64::from) } else { [0.0; 2] };
        let [x, y] = self.pair().map(f64::from);
        // A thing that is turned over has a height below zero.
        let side = if a * d - b * c < 0.0 { -1.0 } else { 1.0 };
        Place {
            x: x / PARTS,
            y: y / PARTS,
            scale_x: a.hypot(b) / ONE,
            scale_y: c.hypot(d) * side / ONE,
            rotation: b.atan2(a).to_degrees(),
            alpha: 1.0,
        }
    }

    /// How much of the color is left, for which only the transparency counts here.
    fn alpha(&mut self) -> f64 {
        /// The number that stands for 1.
        const ONE: f64 = 256.0;

        self.align();
        let (adds, multiplies) = (self.flag(), self.flag());
        let count = self.unsigned(4);
        let mut colors = |is_there: bool| is_there.then(|| [(); 4].map(|()| self.signed(count)));
        let factors = colors(multiplies);
        colors(adds);
        factors.map_or(1.0, |[.., alpha]| f64::from(alpha) / ONE)
    }
}

/// Does what a tag says that places something, or changes what is at this depth.
fn place(shown: &mut BTreeMap<u16, Placed>, contents: &[u8], has_more_flags: bool) {
    let mut bits = Bits::new(contents);
    let [_actions, _clips, has_name, has_ratio, has_colors, has_matrix, has_character, is_change] =
        [(); 8].map(|()| bits.flag());
    let more = if has_more_flags { bits.unsigned(8) } else { 0 };
    let (has_class, has_image) = (more & 0x08 != 0, more & 0x10 != 0);
    let depth = bits.u16();
    if has_class || has_image && has_character {
        bits.text();
    }
    if has_character {
        bits.u16();
    }
    let old = if is_change { shown.get(&depth).cloned() } else { None };
    // A matrix of nothing but zero bits changes nothing.
    let mut placed = old.unwrap_or_else(|| Placed { name: None, place: Bits::new(&[0, 0]).place() });
    if has_matrix {
        placed.place = Place { alpha: placed.place.alpha, ..bits.place() };
    }
    if has_colors {
        placed.place.alpha = bits.alpha();
    }
    if has_ratio {
        bits.u16();
    }
    if has_name {
        placed.name = Some(bits.text());
    }
    shown.insert(depth, placed);
}

impl Swf {
    /// Reads a file.
    pub fn read(file: &[u8]) -> Self {
        /// Bytes before what can be compressed.
        const HEADER: usize = 8;

        let (header, rest) = file.split_at(HEADER);
        let mut contents = Vec::new();
        match &header[..3] {
            b"CWS" | b"CFX" => _ = ZlibDecoder::new(rest).read_to_end(&mut contents).unwrap(),
            b"FWS" | b"GFX" => contents.extend(rest),
            other => panic!("no movie, but {other:?}"),
        }
        let mut bits = Bits::new(&contents);
        let size = bits.unsigned(5);
        for _ in 0..4 {
            bits.signed(size);
        }
        let rate = f32::from(bits.u16()) / 256.0;
        let count = bits.u16();
        let (mut shown, mut frames, mut has_scripts) = (BTreeMap::new(), Vec::new(), false);
        loop {
            let header = bits.u16();
            let length = match header & 0x3f {
                0x3f => bits.u32(),
                short => short.into(),
            };
            let contents = bits.bytes(length as usize);
            match header >> 6 {
                tag::END => break,
                tag::SHOW_FRAME => frames.push(shown.values().cloned().collect()),
                tag::PLACE_2 => place(&mut shown, contents, false),
                tag::PLACE_3 => place(&mut shown, contents, true),
                tag::REMOVE_2 => _ = shown.remove(&Bits::new(contents).u16()),
                kind => has_scripts |= tag::SCRIPTS.contains(&kind),
            }
        }
        assert_eq!(frames.len(), usize::from(count), "frames");
        Self { rate, frames, has_scripts }
    }
}
