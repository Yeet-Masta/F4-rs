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
        const HIGHEST: u64 = 1 << 47;

        let broken = || Error::Invalid { position: 0, problem: "this is no 64-bit program for Windows".to_owned() };
        let read = || {
            let header = number(file, HEADER)? as usize;
            if file.get(header..)?.get(..4)? != b"PE\0\0" {
                return None;
            }
            let base = u64::from_le_bytes(array(file, header + IMAGE_BASE)?);
            // Windows has no place higher up, and sums with this one cannot be too large.
            if base > HIGHEST {
                return None;
            }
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

#[cfg(test)]
mod tests {
    use super::Program;

    const BASE: u64 = 0x1_0000_0000;
    /// Where the only section lies, in the file and for pointers.
    const IN_FILE: usize = 0x200;
    const PLACE: u64 = BASE + 0x1000;

    /// A program with this section.
    fn program(contents: &[u8]) -> Vec<u8> {
        let mut file = vec![0; IN_FILE];
        let mut put = |at: usize, bytes: &[u8]| file[at..at + bytes.len()].copy_from_slice(bytes);
        put(0x3c, &[0x40]);
        put(0x40, b"PE\0\0");
        put(0x46, &[1]);
        put(0x54, &[0x40]);
        put(0x70, &BASE.to_le_bytes());
        // The section: where it comes to lie, its size, and where it is in the file.
        put(0xa4, &0x1000_u32.to_le_bytes());
        put(0xa8, &(contents.len() as u32).to_le_bytes());
        put(0xac, &(IN_FILE as u32).to_le_bytes());
        [&file, contents].concat()
    }

    #[test]
    fn pointers_lead_to_texts() {
        let contents = [b"\0Show\0\0\0", &(PLACE + 1).to_le_bytes()[..], b"more"].concat();
        let file = program(&contents);
        let program = Program::new(&file).unwrap();
        assert_eq!(program.pointers_to("Show").collect::<Vec<_>>(), [PLACE + 8]);
        assert_eq!(program.pointers_to("Sho").count(), 0);
        assert_eq!(program.text(PLACE + 1).as_deref(), Some("Show"));
        assert_eq!(program.text(0).as_deref(), Some(""));
        assert_eq!(program.bytes(PLACE + 16), Some(*b"more"));
        assert_eq!(program.bytes::<4>(PLACE + 17), None);
        assert_eq!(program.bytes::<1>(PLACE - 1), None);
    }

    #[test]
    fn broken_programs_are_errors() {
        let file = program(b"contents");
        assert!((0..0xb0).all(|length| Program::new(&file[..length]).is_err()));
        // Any byte of the header can be wrong, without a panic.
        for (place, value) in (0..0xc0).flat_map(|place| [0, 1, 0x7f, 0xff].map(|value| (place, value))) {
            let mut broken = file.clone();
            broken[place] = value;
            if let Ok(program) = Program::new(&broken) {
                assert!(program.pointers_to("contents").count() < 2);
                let _ = (program.bytes::<8>(u64::MAX), program.text(PLACE));
            }
        }
    }
}
