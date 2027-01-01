//! Counts in saves, which are as short as they can be.

use f4_formats::{Error, Result};
use f4_save::{Reader, Writer};

/// How many bytes a count has is in its two lowest bits.
const SIZE_BITS: u32 = 2;
const ONE_BYTE: u32 = 0;
const TWO_BYTES: u32 = 1;
const FOUR_BYTES: u32 = 2;

/// Writes how many things follow. No more than 2^30 - 1 fit, which is more than any list has.
pub(crate) fn write_count(writer: &mut Writer<'_>, count: usize) {
    let code = (count as u32) << SIZE_BITS;
    match count {
        0..0x40 => writer.bytes([(code | ONE_BYTE) as u8]),
        0x40..0x4000 => writer.bytes(((code | TWO_BYTES) as u16).to_le_bytes()),
        _ => writer.bytes((code | FOUR_BYTES).to_le_bytes()),
    }
}

/// Reads what [`write_count`] wrote. The number comes from a file: it says nothing about how much is really there.
pub(crate) fn read_count(reader: &mut Reader<'_>) -> Result<u32> {
    let first: u8 = reader.read()?;
    let code = match u32::from(first) & ((1 << SIZE_BITS) - 1) {
        ONE_BYTE => u32::from(first),
        TWO_BYTES => u32::from_le_bytes([first, reader.read()?, 0, 0]),
        FOUR_BYTES => {
            let [second, third, fourth] = reader.read()?;
            u32::from_le_bytes([first, second, third, fourth])
        }
        // The original takes it for 0 and reads the same byte again as something else.
        _ => return Err(Error::Invalid { position: 0, problem: "a count whose size is not known".into() }),
    };
    Ok(code >> SIZE_BITS)
}

#[cfg(test)]
mod tests {
    use f4_save::{FormNumbers, Reader, Writer};

    use super::{read_count, write_count};

    #[test]
    fn counts_are_as_short_as_possible() {
        let bytes: [(usize, &[u8]); 6] = [
            (0, &[0]),
            (0x3f, &[0xfc]),
            (0x40, &[0x01, 0x01]),
            (0x3fff, &[0xfd, 0xff]),
            (0x4000, &[0x02, 0x00, 0x01, 0x00]),
            (0x3fff_ffff, &[0xfe, 0xff, 0xff, 0xff]),
        ];
        for (count, expected) in bytes {
            let mut numbers = FormNumbers::default();
            let mut writer = Writer::new(&mut numbers);
            write_count(&mut writer, count);
            assert_eq!(writer.finish(), expected);
            let mut reader = Reader::new(expected, &numbers, 0);
            assert_eq!(read_count(&mut reader).unwrap() as usize, count);
            reader.finish().unwrap();
        }
        assert!(read_count(&mut Reader::new(&[3], &FormNumbers::default(), 0)).is_err());
    }
}
