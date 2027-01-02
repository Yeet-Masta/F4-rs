//! Textures, from archives and from files (`.dds`).

pub mod extra;

use std::ops::Range;

use crate::{Result, archive, reader::Reader};

/// A texture in a form that the graphics card takes.
#[derive(Clone, Debug)]
pub struct Texture {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// How many times it is there, each half as large as the one before.
    pub levels: u32,
    /// 6 for the sides of a cube, else 1.
    pub sides: u32,
    /// What a pixel or block of pixels consists of.
    pub format: Format,
    /// All levels of the first side from the largest, then those of the next.
    pub data: Vec<u8>,
}

/// What a pixel or block of pixels consists of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    /// Red only, 8 bits.
    R8,
    /// Blue, green, red and alpha, 8 bits each.
    Bgra8,
    /// Blocks of 4 by 4 pixels in 8 bytes: colors.
    Bc1,
    /// Blocks in 16 bytes: colors and sharp alpha.
    Bc2,
    /// Blocks in 16 bytes: colors and smooth alpha.
    Bc3,
    /// Blocks in 16 bytes: two values, for normals.
    Bc5,
    /// Blocks in 16 bytes: colors and alpha in high quality.
    Bc7,
}

impl Format {
    /// The format with this number in Direct3D's `DXGI_FORMAT`.
    pub fn from_dxgi(number: u32) -> Option<Self> {
        Some(match number {
            61 => Self::R8,
            71 => Self::Bc1,
            74 => Self::Bc2,
            77 => Self::Bc3,
            83 => Self::Bc5,
            87 => Self::Bgra8,
            98 => Self::Bc7,
            _ => return None,
        })
    }

    /// How many bytes a picture of this size has.
    pub fn size(self, width: u32, height: u32) -> usize {
        let (width, height) = (width as usize, height as usize);
        let blocks = width.div_ceil(4) * height.div_ceil(4);
        match self {
            Self::R8 => width * height,
            Self::Bgra8 => width * height * 4,
            Self::Bc1 => blocks * 8,
            Self::Bc2 | Self::Bc3 | Self::Bc5 | Self::Bc7 => blocks * 16,
        }
    }
}

impl Texture {
    /// Puts together what an archive says about a texture and what it has as the contents.
    ///
    /// # Errors
    ///
    /// If its format is not known, or the contents do not have the size that follows from the rest.
    pub fn from_archive(about: &archive::Texture, data: Vec<u8>) -> Result<Self> {
        let reader = Reader::new(&data);
        let format = Format::from_dxgi(about.format.into());
        let format = format.ok_or_else(|| reader.invalid(format!("texture format {} is not known", about.format)))?;
        let texture = Self {
            width: about.width.into(),
            height: about.height.into(),
            levels: about.mip_levels.into(),
            sides: if about.cube { 6 } else { 1 },
            format,
            data,
        };
        texture.check()
    }

    /// Reads a `.dds` file.
    ///
    /// # Errors
    ///
    /// If the data is no such file.
    pub fn read(data: &[u8]) -> Result<Self> {
        const HAS_FOUR_LETTERS: u32 = 4;
        const CUBE: u32 = 0x200;

        let mut reader = Reader::new(data);
        if reader.bytes(4)? != b"DDS " {
            return Err(reader.invalid("this is not a DDS file"));
        }
        let [_size, _flags, height, width, _pitch, _depth, levels]: [u32; 7] = reader.read()?;
        reader.bytes(11 * 4)?;
        let [_size, flags]: [u32; 2] = reader.read()?;
        let letters: [u8; 4] = reader.read()?;
        let [bits, red, green, blue, _alpha]: [u32; 5] = reader.read()?;
        let [_, sides, ..]: [u32; 5] = reader.read()?;

        /// Blue, green and red without alpha, which graphics cards do not take.
        const BGR: u32 = 24;
        let blue_first = [red, green, blue] == [0xff_0000, 0xff00, 0xff];
        let format = match &letters {
            _ if flags & HAS_FOUR_LETTERS == 0 => (blue_first && matches!(bits, BGR | 32)).then_some(Format::Bgra8),
            b"DXT1" => Some(Format::Bc1),
            b"DXT3" => Some(Format::Bc2),
            b"DXT5" => Some(Format::Bc3),
            b"BC5U" | b"ATI2" => Some(Format::Bc5),
            b"DX10" => Format::from_dxgi(reader.read::<[u32; 5]>()?[0]),
            _ => None,
        };
        let format = format.ok_or_else(|| reader.invalid(format!("texture format {letters:?} is not known")))?;
        let data = reader.bytes(reader.left())?;
        let data = if flags & HAS_FOUR_LETTERS == 0 && bits == BGR {
            data.chunks(3).flat_map(|pixel| pixel.iter().copied().chain([0xff])).collect()
        } else {
            data.to_vec()
        };
        let sides = if sides & CUBE == 0 { 1 } else { 6 };
        // Files with one level often say 0.
        Self { width, height, levels: levels.max(1), sides, format, data }.check()
    }

    /// The bytes of one level of one side. Both must be there.
    pub fn level(&self, side: u32, level: u32) -> &[u8] {
        &self.data[self.place(side, level)]
    }

    fn place(&self, side: u32, level: u32) -> Range<usize> {
        let size = |level: u32| {
            let half = |size: u32| size.checked_shr(level).unwrap_or(0).max(1);
            self.format.size(half(self.width), half(self.height))
        };
        let one_side: usize = (0..self.levels).map(size).sum();
        let start = one_side * side as usize + (0..level).map(size).sum::<usize>();
        start..start + size(level)
    }

    /// Checks that all levels are there and nothing else.
    fn check(self) -> Result<Self> {
        let reader = Reader::new(&self.data);
        /// More would be smaller than a pixel for any size.
        const MOST_LEVELS: u32 = 32;
        if self.levels == 0 || self.levels > MOST_LEVELS || self.width.max(self.height) > 1 << 16 {
            return Err(reader.invalid(format!("{} levels of {} by {}", self.levels, self.width, self.height)));
        }
        let wanted = self.place(self.sides - 1, self.levels - 1).end;
        if wanted != self.data.len() {
            let has = self.data.len();
            return Err(reader.invalid(format!("a texture has {has} bytes and not {wanted}")));
        }
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::{Format, Texture};
    use crate::archive;

    fn about(format: u8, cube: bool) -> archive::Texture {
        archive::Texture { width: 8, height: 4, mip_levels: 4, format, cube }
    }

    #[test]
    fn levels_follow_each_other() {
        // 2 blocks, and then one for each smaller level.
        let data: Vec<u8> = (0..5 * 8 * 6).map(|byte| byte as u8).collect();
        assert!(Texture::from_archive(&about(71, false), data.clone()).is_err());
        let texture = Texture::from_archive(&about(71, true), data).unwrap();
        assert_eq!((texture.format, texture.sides), (Format::Bc1, 6));
        assert_eq!(texture.level(0, 0), (0..16).collect::<Vec<u8>>());
        assert_eq!(texture.level(1, 1), (56..64).collect::<Vec<u8>>());
        assert_eq!(texture.level(5, 3), (232..240).collect::<Vec<u8>>());
    }

    #[test]
    fn wrong_sizes_are_errors() {
        assert!(Texture::from_archive(&about(71, false), vec![0; 41]).is_err());
        assert!(Texture::from_archive(&about(1, false), vec![0; 40]).is_err());
        let none = archive::Texture { mip_levels: 0, ..about(71, false) };
        assert!(Texture::from_archive(&none, Vec::new()).is_err());
    }

    #[test]
    fn pixels_without_alpha_get_one() {
        let mut file = b"DDS ".to_vec();
        let header = [124, 0, 1, 2, 0, 0, 0].into_iter().chain([0; 11]);
        let header = header.chain([32, 0x40, 0, 24, 0xff_0000, 0xff00, 0xff, 0, 0, 0, 0, 0, 0]);
        header.for_each(|number: u32| file.extend(number.to_le_bytes()));
        file.extend([1, 2, 3, 4, 5, 6]);
        let texture = Texture::read(&file).unwrap();
        assert_eq!((texture.width, texture.height, texture.levels), (2, 1, 1));
        assert_eq!(texture.data, [1, 2, 3, 0xff, 4, 5, 6, 0xff]);
    }
}
