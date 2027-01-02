//! Lines, numbers in them, and names, as files in `AnimTextData` have them.

use std::borrow::Cow;

use f4_core::{name::Name, text::trim_end};
use f4_formats::{
    Result,
    reader::{Reader, text},
};

/// The next line without white space at its end. It is empty after the end of the file.
pub fn next<'a>(reader: &mut Reader<'a>) -> Result<Cow<'a, str>> {
    let mut ahead = reader.clone();
    let mut length = 0;
    let ends = loop {
        match ahead.read::<u8>() {
            Ok(b'\n') => break true,
            Ok(_) => length += 1,
            Err(_) => break false,
        }
    };
    let line = text(reader.bytes(length)?);
    reader.bytes(usize::from(ends))?;
    Ok(match line {
        Cow::Borrowed(line) => Cow::Borrowed(trim_end(line)),
        Cow::Owned(line) => Cow::Owned(trim_end(&line).to_owned()),
    })
}

/// The number that a line starts with, or 0.
pub fn whole(line: &str) -> u32 {
    let line = line.trim_start();
    let digits = line.strip_prefix('+').unwrap_or(line).bytes().take_while(u8::is_ascii_digit);
    digits.fold(0, |number: u32, digit| number.saturating_mul(10).saturating_add(u32::from(digit - b'0')))
}

/// The number with a fraction that a line starts with, or 0.
pub fn real(line: &str) -> f32 {
    let line = line.trim_start();
    let end =
        line.bytes().take_while(|letter| matches!(letter, b'0'..=b'9' | b'+' | b'-' | b'.' | b'e' | b'E')).count();
    // All of these letters take one byte, so each place between them is one between letters.
    let number = (1..=end).rev().find_map(|end| line[..end].parse::<f64>().ok());
    number.unwrap_or(0.0) as f32
}

/// A name after its length in one byte.
pub fn name(reader: &mut Reader) -> Result<Name> {
    let length = reader.read::<u8>()?;
    Ok(Name::new(&text(reader.bytes(length.into())?)))
}

#[cfg(test)]
mod tests {
    use f4_formats::reader::Reader;

    use super::{name, next, real, whole};

    #[test]
    fn lines_end_in_any_way() {
        let mut reader = Reader::new(b"V4 \r\n\nlast");
        assert_eq!(next(&mut reader).unwrap(), "V4");
        assert_eq!(next(&mut reader).unwrap(), "");
        assert_eq!(next(&mut reader).unwrap(), "last");
        assert_eq!(next(&mut reader).unwrap(), "");
        reader.finish().unwrap();
    }

    #[test]
    fn numbers_end_where_they_end() {
        assert_eq!([" 12x", "+3", "-3", "", "x"].map(whole), [12, 3, 0, 0, 0]);
        assert_eq!(whole("99999999999"), u32::MAX);
        assert_eq!([" 1.5 2", "-2e1|", "1e", "1-2", "", "."].map(real), [1.5, -20.0, 1.0, 1.0, 0.0, 0.0]);
    }

    #[test]
    fn names_have_their_length_before_them() {
        let mut reader = Reader::new(b"\x03ab\0\x00\x05ab");
        assert_eq!(&*name(&mut reader).unwrap(), "ab");
        assert_eq!(&*name(&mut reader).unwrap(), "");
        assert!(name(&mut reader).is_err());
    }
}
