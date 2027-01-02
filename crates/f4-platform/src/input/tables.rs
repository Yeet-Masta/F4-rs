//! The tables of keys and controls, which the original has inside of its program and not in a file.

use std::borrow::Cow;

use f4_formats::{Error, Result, reader::text};

/// Keyboards with other keys than an American one, as far as the original knows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// German, as in Germany.
    German,
    /// French, as in France.
    French,
    /// Italian.
    Italian,
    /// Spanish, as in Mexico.
    Spanish,
}

/// Texts from the owner's `Fallout4.exe` that say what keys and buttons are called, and what they do.
#[derive(Clone, Debug)]
pub struct Tables<'a> {
    /// Which buttons belong to which action, for [`Controls`](super::controls::Controls).
    pub controls: Cow<'a, str>,
    /// The names of keys, for [`Names`](super::buttons::Names), as are the next two.
    pub keyboard: Cow<'a, str>,
    /// The names of what one can do with a mouse.
    pub mouse: Cow<'a, str>,
    /// The names of a gamepad's buttons.
    pub gamepad: Cow<'a, str>,
    german: Cow<'a, str>,
    french: Cow<'a, str>,
    italian: Cow<'a, str>,
    spanish: Cow<'a, str>,
}

impl Default for Tables<'_> {
    /// A few keys for walking, looking and doors, for whoever has no `Fallout4.exe`.
    fn default() -> Self {
        /// The action, its key, its button of the mouse and of the gamepad, which of them can be changed, and its group.
        const CONTROLS: &str = "\
Forward\t0x57\t0xff\t0xff\t1\t1\t0\t0x1
Back\t0x53\t0xff\t0xff\t1\t1\t0\t0x1
StrafeLeft\t0x41\t0xff\t0xff\t1\t1\t0\t0x1
StrafeRight\t0x44\t0xff\t0xff\t1\t1\t0\t0x1
Move\t0xff\t0xff\t0xb\t0\t0\t0\t0x1
Look\t0xff\t0xa00\t0xc\t0\t0\t0\t0x2
PrimaryAttack\t0xff\t0x0\t0xa\t1\t1\t1\t0x40
SecondaryAttack\t0xff\t0x1\t0x9\t1\t1\t1\t0x40
TogglePOV\t0x56\t0x2\t0x20\t1\t1\t1\t0x20
ZoomIn\t0xff\t0x800\t0xff\t0\t0\t0\t0x220
ZoomOut\t0xff\t0x900\t0xff\t0\t0\t0\t0x220
Jump\t0x20\t0xff\t0x8000\t1\t1\t1\t0x401
Sprint\t0xa0\t0xff\t0x40\t1\t1\t1\t0x1
Sneak\t0xa2\t0xff\t0x80\t1\t1\t1\t0x81
Activate\t0x45\t0xff\t0x1000\t1\t1\t1\t0x4
Pause\t0x1b\t0xff\t0x10\t1\t1\t1\t0x8
";
        let none = Cow::Borrowed("");
        Self {
            controls: CONTROLS.into(),
            keyboard: none.clone(),
            mouse: none.clone(),
            gamepad: none.clone(),
            german: none.clone(),
            french: none.clone(),
            italian: none.clone(),
            spanish: none,
        }
    }
}

impl<'a> Tables<'a> {
    /// Finds them in the bytes of `Fallout4.exe`. Each is known by how it begins.
    ///
    /// # Errors
    ///
    /// If one of them is not there.
    pub fn find(program: &'a [u8]) -> Result<Self> {
        let start = position(program, b"Forward\t")?;
        // The others are a few thousand bytes behind it.
        let rest = &program[start..];
        let table = |beginning: &[u8]| Ok::<_, Error>(text(&rest[position(rest, beginning)?..]));
        Ok(Self {
            controls: text(rest),
            keyboard: table(b"Backspace\t0x08")?,
            mouse: table(b"Mouse1\t")?,
            gamepad: table(b"DPad_Up\t")?,
            german: table(b"\xfc\t0xBA")?,
            french: table(b"\xe0\t0x30")?,
            italian: table(b"\xe8\t0xBA")?,
            spanish: table(b"\xb4\t0xBA")?,
        })
    }

    /// The names of keys that are called something else on another keyboard, for
    /// [`Names::rename`](super::buttons::Names::rename).
    pub fn other_keys(&self, layout: Layout) -> &str {
        match layout {
            Layout::German => &self.german,
            Layout::French => &self.french,
            Layout::Italian => &self.italian,
            Layout::Spanish => &self.spanish,
        }
    }
}

fn position(data: &[u8], beginning: &[u8]) -> Result<usize> {
    data.windows(beginning.len()).position(|bytes| bytes == beginning).ok_or_else(|| Error::Invalid {
        position: 0,
        problem: format!("the program has no table that begins with {:?}", text(beginning)),
    })
}

/// Whether nothing but white space or a comment begins `line`.
pub(super) fn is_blank(line: &str) -> bool {
    is_empty(line) || line.starts_with("//")
}

/// Whether `line` is empty, or begins with white space.
pub(super) fn is_empty(line: &str) -> bool {
    line.chars().next().is_none_or(|first| matches!(first, ' ' | '\t' | '\r'))
}

/// The columns of `line`, with any number of tabs between them.
pub(super) fn fields(line: &str) -> impl Iterator<Item = &str> {
    line.split(['\t', '\r']).filter(|field| !field.is_empty())
}

/// The number at the start of `text`, such as `0x1b` or `1B`.
pub(super) fn hexadecimal(text: &str) -> Option<i32> {
    let text = text.trim_start();
    let digits = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")).unwrap_or(text);
    let end = digits.find(|digit: char| !digit.is_ascii_hexdigit()).unwrap_or(digits.len());
    u32::from_str_radix(&digits[..end], 16).ok().map(u32::cast_signed)
}

#[cfg(test)]
mod tests {
    use super::{Layout, Tables, fields, hexadecimal, is_blank, is_empty};

    #[test]
    fn tables_are_found_by_their_beginning() {
        let tables: [&[u8]; 8] = [
            b"Forward\t0x57",
            b"DPad_Up\t0x1",
            b"Backspace\t0x08\t8",
            b"\xb4\t0xBA",
            b"\xe8\t0xBA",
            b"\xe0\t0x30",
            b"\xfc\t0xBA\n\xf6\t0xC0",
            b"Mouse1\t0x0",
        ];
        let program = [b"MZ\0", &*tables.join(&0), b"\0more"].concat();
        let found = Tables::find(&program).unwrap();
        assert_eq!(found.controls, "Forward\t0x57");
        assert_eq!(found.keyboard, "Backspace\t0x08\t8");
        assert_eq!(found.other_keys(Layout::German), "ü\t0xBA\nö\t0xC0");
        assert_eq!(found.other_keys(Layout::Spanish), "´\t0xBA");
        assert!(Tables::find(&program[..40]).is_err());
    }

    #[test]
    fn lines_are_taken_apart() {
        assert!(is_empty("") && is_empty("\tx") && !is_empty("// x") && is_blank("// x") && !is_blank("/\t0x6F"));
        assert_eq!(fields("a\t\t\tb c\t\r").collect::<Vec<_>>(), ["a", "b c"]);
    }

    #[test]
    fn numbers_end_where_digits_end() {
        assert_eq!(hexadecimal("0x1b"), Some(27));
        assert_eq!(hexadecimal(" 1B,2"), Some(27));
        assert_eq!(hexadecimal("0xffffffff"), Some(-1));
        assert_eq!(hexadecimal("x"), None);
        assert_eq!(hexadecimal("0x"), None);
    }
}
