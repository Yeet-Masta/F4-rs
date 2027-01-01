//! Files with settings: lines such as `name=value`, in sections that begin with a line such as `[Display]`.
//!
//! They are read as Windows does it, because that is what the game relies on. They can be changed without losing
//! what somebody else wrote into them.

use std::borrow::Cow;

use encoding_rs::{UTF_16LE, WINDOWS_1252};
use f4_formats::reader::text;

const UTF_8_MARK: &[u8] = b"\xef\xbb\xbf";
const UTF_16_MARK: &[u8] = b"\xff\xfe";

/// The text of a file with settings.
///
/// ```
/// use f4_platform::settings::ini::IniFile;
///
/// let mut file = IniFile::new(b"; mine\r\n[Display]\r\niSize W = 1920\r\n");
/// assert_eq!(file.get("display", "isize w").as_deref(), Some("1920"));
/// file.set("Display", "iSize W", "1280");
/// assert_eq!(file.to_bytes(), b"; mine\r\n[Display]\r\niSize W = 1280\r\n");
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IniFile {
    encoding: Encoding,
    /// Each with the letters that end it. In UTF-8 if the file is in UTF-16.
    lines: Vec<Vec<u8>>,
}

/// How the letters of a file are stored, by the mark at its start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Encoding {
    /// Without a mark: Windows-1252, or UTF-8 if it can be that.
    #[default]
    Unmarked,
    Utf8,
    Utf16,
}

/// What a line says. Names and values are without the blanks around them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line<'a> {
    /// The lines below belong to this section.
    Section(&'a [u8]),
    Entry {
        name: &'a [u8],
        value: &'a [u8],
    },
    /// Nothing for the game: blank, a comment, or broken.
    Other,
}

impl<'a> Line<'a> {
    fn new(line: &'a [u8]) -> Self {
        let line = trim(line);
        if let Some(rest) = line.strip_prefix(b"[")
            && let Some(end) = rest.iter().rposition(|&letter| letter == b']')
        {
            return Self::Section(trim(&rest[..end]));
        }
        // Comments begin with a semicolon. Windows takes them for names, which no setting has.
        match line.iter().position(|&letter| letter == b'=') {
            Some(middle) if !line.starts_with(b";") => {
                Self::Entry { name: trim(&line[..middle]), value: trim(&line[middle + 1..]) }
            }
            _ => Self::Other,
        }
    }
}

impl IniFile {
    /// Takes a file apart. Everything is a file with settings, if need be one without any.
    pub fn new(data: &[u8]) -> Self {
        if let Some(data) = data.strip_prefix(UTF_16_MARK) {
            let (text, _) = UTF_16LE.decode_without_bom_handling(data);
            return Self { encoding: Encoding::Utf16, lines: lines(text.as_bytes()) };
        }
        match data.strip_prefix(UTF_8_MARK) {
            Some(data) => Self { encoding: Encoding::Utf8, lines: lines(data) },
            None => Self { encoding: Encoding::Unmarked, lines: lines(data) },
        }
    }

    /// The file as it is stored.
    pub fn to_bytes(&self) -> Vec<u8> {
        let data = self.lines.concat();
        match self.encoding {
            Encoding::Unmarked => data,
            Encoding::Utf8 => [UTF_8_MARK, &data].concat(),
            Encoding::Utf16 => {
                let units =
                    String::from_utf8_lossy(&data).encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
                [UTF_16_MARK, &units].concat()
            }
        }
    }

    /// The value that a section gives to a name, without the blanks and the pair of quotes around it.
    ///
    /// Upper and lower case are the same. Of several sections or lines with the same name, the first one counts.
    /// A comment behind a value is part of it.
    pub fn get(&self, section: &str, name: &str) -> Option<Cow<'_, str>> {
        let start = self.section(section)?;
        let line = self.entry(start, name)?;
        match Line::new(&self.lines[line]) {
            Line::Entry { value, .. } => Some(text(without_quotes(value))),
            Line::Section(_) | Line::Other => None,
        }
    }

    /// Changes the value of a name, or adds it to the section, or both to the end of the file.
    ///
    /// All other lines stay as they are. Only the first line of `value` is used.
    pub fn set(&mut self, section: &str, name: &str, value: &str) {
        let value = in_quotes(value.lines().next().unwrap_or_default());
        let value = self.encode(&value);
        let Some(start) = self.section(section) else {
            self.end_last_line();
            let end = self.line_end();
            self.lines.push([b"[", &*self.encode(section), b"]", end].concat());
            self.lines.push([&*self.encode(name), b"=", &value, end].concat());
            return;
        };
        if let Some(line) = self.entry(start, name) {
            replace_value(&mut self.lines[line], &value);
            return;
        }
        // Blank lines and comments at the end of a section mostly belong to the next one.
        let last =
            self.section_lines(start).filter(|&line| matches!(Line::new(&self.lines[line]), Line::Entry { .. })).last();
        let last = last.unwrap_or(start);
        if last + 1 == self.lines.len() {
            self.end_last_line();
        }
        let line = [&*self.encode(name), b"=", &value, self.line_end()].concat();
        self.lines.insert(last + 1, line);
    }

    /// The line with which a section begins.
    fn section(&self, wanted: &str) -> Option<usize> {
        self.lines.iter().position(|line| matches!(Line::new(line), Line::Section(name) if is_same(name, wanted)))
    }

    /// The lines of the section that begins at the line `start`.
    fn section_lines(&self, start: usize) -> impl Iterator<Item = usize> {
        (start + 1..self.lines.len()).take_while(|&line| !matches!(Line::new(&self.lines[line]), Line::Section(_)))
    }

    /// The line of a name, in the section that begins at the line `start`.
    fn entry(&self, start: usize, wanted: &str) -> Option<usize> {
        self.section_lines(start)
            .find(|&line| matches!(Line::new(&self.lines[line]), Line::Entry { name, .. } if is_same(name, wanted)))
    }

    /// What ends the lines of this file.
    fn line_end(&self) -> &'static [u8] {
        match self.lines.first() {
            Some(line) if line.ends_with(b"\n") && !line.ends_with(b"\r\n") => b"\n",
            _ => b"\r\n",
        }
    }

    fn end_last_line(&mut self) {
        let end = self.line_end();
        if let Some(line) = self.lines.last_mut()
            && !line.ends_with(b"\n")
            && !line.ends_with(b"\r")
        {
            line.extend(end);
        }
    }

    /// `text` as it is stored in this file. What Windows-1252 does not have becomes UTF-8.
    fn encode<'a>(&self, text: &'a str) -> Cow<'a, [u8]> {
        match self.encoding {
            Encoding::Unmarked => match WINDOWS_1252.encode(text) {
                (data, _, false) => data,
                (_, _, true) => text.as_bytes().into(),
            },
            Encoding::Utf8 | Encoding::Utf16 => text.as_bytes().into(),
        }
    }
}

/// The lines of a text, each with the letters that end it: both of Windows, or one of them.
fn lines(data: &[u8]) -> Vec<Vec<u8>> {
    data.chunk_by(|&a, &b| a != b'\n' && (a != b'\r' || b == b'\n')).map(<[u8]>::to_vec).collect()
}

/// Puts another value into a line. Blanks around the old one and the spelling of the name stay.
fn replace_value(line: &mut Vec<u8>, value: &[u8]) {
    let Some(middle) = line.iter().position(|&letter| letter == b'=') else { return };
    let rest = &line[middle + 1..];
    let start = middle + 1 + (rest.len() - rest.trim_ascii_start().len());
    let content = line.trim_ascii_end().len();
    if start >= content {
        // There was no value, and what looks like the blanks in front of it can be the end of the line.
        line.splice(middle + 1..middle + 1, value.iter().copied());
    } else {
        line.splice(start..content, value.iter().copied());
    }
}

/// Without what Windows skips around names and values: blanks, and the letter that once ended files.
fn trim(text: &[u8]) -> &[u8] {
    let is_blank = |letter: &u8| matches!(letter, b'\t'..=b'\r' | b' ' | b'\x1a');
    let start = text.iter().position(|letter| !is_blank(letter)).unwrap_or(text.len());
    let end = text.iter().rposition(|letter| !is_blank(letter)).map_or(start, |last| last + 1);
    &text[start..end]
}

/// Without a pair of single or double quotes around the text.
fn without_quotes(text: &[u8]) -> &[u8] {
    match text {
        [first @ (b'"' | b'\''), inner @ .., last] if first == last => inner,
        _ => text,
    }
}

/// `value` in quotes if reading it again would otherwise cut something off.
fn in_quotes(value: &str) -> Cow<'_, str> {
    if without_quotes(trim(value.as_bytes())).len() == value.len() {
        value.into()
    } else {
        format!("\"{value}\"").into()
    }
}

fn is_same(stored: &[u8], wanted: &str) -> bool {
    text(stored).eq_ignore_ascii_case(wanted.trim_ascii())
}

#[cfg(test)]
mod tests {
    use super::IniFile;

    #[track_caller]
    fn check(file: &str, section: &str, name: &str, expected: Option<&str>) {
        assert_eq!(IniFile::new(file.as_bytes()).get(section, name).as_deref(), expected, "{file:?}");
    }

    /// The results are those of Wine 9.0.
    #[test]
    fn reads_as_windows_does() {
        check("[S]\nk=1\nK=2\n", "s", "K", Some("1"));
        check("[S]\nk=1\n[s]\nj=2\n", "S", "j", None);
        check("k=1\n[S]\n", "S", "k", None);
        check("  [ S ] ; note\n  a b\t= 1 ; note \n", "S", "a b", Some("1 ; note"));
        check("[S]x]\nk=1", "S]x", "k", Some("1"));
        check("[S]\n[T\nk=1", "S", "k", Some("1"));
        check("[S]k=1\n", "S", "k", None);
        check("[S]\n;k=1\nk\n=2\nk=3=4", "S", "k", Some("3=4"));
        check("[S]\rk=1\r[T]\n\rj=2", "T", "j", Some("2"));
        check("[S]\nk=\n", "S", "k", Some(""));
        check("\u{feff}[S]\nk=1", "S", "k", Some("1"));
    }

    #[test]
    fn strips_one_pair_of_quotes() {
        for (value, expected) in [
            ("\" a \"", " a "),
            ("'a'", "a"),
            ("\"\"a\"\"", "\"a\""),
            ("\"a'", "\"a'"),
            ("\"a", "\"a"),
            ("\"", "\""),
            ("\"\"", ""),
            ("'a' ;", "'a' ;"),
        ] {
            check(&format!("[S]\nk={value}\n"), "S", "k", Some(expected));
        }
    }

    #[test]
    fn knows_the_encodings_of_windows() {
        let wide = |text: &str| -> Vec<u8> { text.encode_utf16().flat_map(u16::to_le_bytes).collect() };
        let mut file = IniFile::new(&wide("\u{feff}[S]\r\nk=\u{e4}\r\n"));
        assert_eq!(file.get("S", "k").as_deref(), Some("\u{e4}"));
        file.set("S", "k", "\u{3b1}");
        assert_eq!(file.to_bytes(), wide("\u{feff}[S]\r\nk=\u{3b1}\r\n"));

        let mut file = IniFile::new(b"[S]\nk=\xe4\n");
        assert_eq!(file.get("S", "k").as_deref(), Some("\u{e4}"));
        file.set("S", "j", "\u{f6}");
        assert_eq!(file.to_bytes(), b"[S]\nk=\xe4\nj=\xf6\n");
    }

    #[track_caller]
    fn check_set(before: &str, [section, name, value]: [&str; 3], after: &str) {
        let mut file = IniFile::new(before.as_bytes());
        file.set(section, name, value);
        assert_eq!(String::from_utf8(file.to_bytes()).unwrap(), after);
    }

    #[test]
    fn changes_only_one_line() {
        let file = "; mine\r\n\r\n [s] ; note\r\n  K  =  1 \r\nodd line\r\nk=3\r\n\r\n; about T\r\n[T]\r\nk=4";
        check_set(file, ["S", "k", "20"], &file.replace("  1 ", "  20 "));
        check_set(file, ["S", "j", "5"], &file.replace("k=3\r\n", "k=3\r\nj=5\r\n"));
        check_set(file, ["t", "J", "5"], &format!("{file}\r\nJ=5\r\n"));
        check_set(file, ["U", "k", "5"], &format!("{file}\r\n[U]\r\nk=5\r\n"));
        check_set("", ["S", "k", "1"], "[S]\r\nk=1\r\n");
        check_set("[S]\n\n[T]\n", ["S", "k", "1"], "[S]\nk=1\n\n[T]\n");
        check_set("[S]\nk=\nj= \n", ["S", "k", "1"], "[S]\nk=1\nj= \n");
        check_set("[S]\nk", ["S", "k", "1"], "[S]\nk=1\nk");
    }

    #[test]
    fn a_value_survives_being_written() {
        for value in ["", " a ", "\"a\"", "'", "a=b;c", "''", "\t"] {
            let mut file = IniFile::default();
            file.set("S", "k", value);
            assert_eq!(IniFile::new(&file.to_bytes()).get("S", "k").as_deref(), Some(value));
        }
        check_set("[S]\n", ["S", "k", "1\nj=2"], "[S]\nk=1\n");
    }
}
