//! Looks into the original's executable, for the tables that exist nowhere else.

use f4_formats::{Error, Result, reader::text};

/// The executable, whose tables point to each other by the place that Windows would give them.
pub(super) struct Program<'a> {
    file: &'a [u8],
    sections: Vec<Section>,
}

/// A part of the file, and where it comes to lie.
struct Section {
    start: u64,
    in_file: usize,
    size: usize,
}

impl<'a> Program<'a> {
    pub(super) fn new(file: &'a [u8]) -> Result<Self> {
        /// Where the file says where its header is.
        const HEADER: usize = 0x3c;
        /// Parts of the header, from its start.
        const SECTION_COUNT: usize = 0x06;
        const OPTIONAL_SIZE: usize = 0x14;
        const OPTIONAL: usize = 0x18;
        const IMAGE_BASE: usize = 0x30;
        const SECTION_SIZE: usize = 0x28;

        let broken = || Error::Invalid { position: 0, problem: "this is no 64-bit program for Windows".to_owned() };
        let read = || {
            let header = number(file, HEADER)? as usize;
            if file.get(header..)?.get(..4)? != b"PE\0\0" {
                return None;
            }
            let base = u64::from_le_bytes(array(file, header + IMAGE_BASE)?);
            let count = usize::from(u16::from_le_bytes(array(file, header + SECTION_COUNT)?));
            let first = header + OPTIONAL + usize::from(u16::from_le_bytes(array(file, header + OPTIONAL_SIZE)?));
            let sections = (0..count).map(|index| {
                let section = first + index * SECTION_SIZE;
                Some(Section {
                    start: base + u64::from(number(file, section + 0x0c)?),
                    size: number(file, section + 0x10)? as usize,
                    in_file: number(file, section + 0x14)? as usize,
                })
            });
            Some(Self { file, sections: sections.collect::<Option<_>>()? })
        };
        read().ok_or_else(broken)
    }

    /// Where a pointer of a table leads to in the file.
    fn place(&self, pointer: u64) -> Option<usize> {
        self.sections.iter().find_map(|section| {
            let inside = usize::try_from(pointer.checked_sub(section.start)?).ok()?;
            (inside < section.size).then(|| section.in_file.checked_add(inside))?
        })
    }

    /// The bytes that a pointer leads to.
    pub(super) fn bytes<const N: usize>(&self, pointer: u64) -> Option<[u8; N]> {
        array(self.file, self.place(pointer)?)
    }

    /// The text that a pointer leads to, or nothing for a null pointer.
    pub(super) fn text(&self, pointer: u64) -> Option<String> {
        if pointer == 0 {
            return Some(String::new());
        }
        Some(text(self.file.get(self.place(pointer)?..)?).into_owned())
    }

    /// The pointers in the program that lead to this text, each by its own place.
    pub(super) fn pointers_to(&self, wanted: &str) -> impl Iterator<Item = u64> {
        let wanted = [b"\0", wanted.as_bytes(), b"\0"].concat();
        let in_file = self.file.windows(wanted.len()).position(|bytes| bytes == wanted);
        let pointer = in_file.and_then(|before| self.pointer(before + 1)).map(u64::to_le_bytes);
        let (words, _) = self.file.as_chunks::<8>();
        let places = words.iter().enumerate().filter(move |(_, word)| Some(**word) == pointer);
        places.filter_map(|(index, _)| self.pointer(index * 8))
    }

    /// Where a place in the file comes to lie.
    fn pointer(&self, in_file: usize) -> Option<u64> {
        self.sections.iter().find_map(|section| {
            let inside = in_file.checked_sub(section.in_file)?;
            (inside < section.size).then_some(section.start + inside as u64)
        })
    }
}

fn array<const N: usize>(file: &[u8], position: usize) -> Option<[u8; N]> {
    file.get(position..)?.first_chunk().copied()
}

fn number(file: &[u8], position: usize) -> Option<u32> {
    array(file, position).map(u32::from_le_bytes)
}
