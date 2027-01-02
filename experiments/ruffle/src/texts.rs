//! What texts that begin with `$` stand for, as `BSScaleformTranslator` finds it.

use std::collections::HashMap;

use f4_oracle::scaleform::Files;

const ENGLISH: &str = r"Interface\Translate_en.txt";

/// The translations of the game by their keys.
#[derive(Default)]
pub struct Texts(HashMap<String, String>);

impl Texts {
    /// Reads the English texts, a line for each, with a tab behind the key.
    pub fn read(files: &Files) -> Self {
        Self::parse(&files.read(ENGLISH).unwrap_or_default())
    }

    fn parse(contents: &[u8]) -> Self {
        let units: Vec<_> = contents.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
        let text = String::from_utf16_lossy(&units);
        // Some lines have more than one tab, and some end with one.
        let pair = |line: &str| {
            let mut parts = line.split('\t').filter(|part| !part.is_empty()).map(str::to_owned);
            Some((parts.next()?, parts.next()?))
        };
        Self(text.trim_start_matches('\u{feff}').lines().filter_map(pair).collect())
    }

    /// The text for a key, or the key if there is none. A key that begins with `$$` ends at the first space, and what is
    /// behind it stays. The end of a paragraph does not count.
    pub fn translated(&self, key: &str) -> String {
        let (name, rest) = match key.strip_prefix('$').filter(|name| name.starts_with('$')) {
            Some(name) => name.split_at(name.find(char::is_whitespace).unwrap_or(name.len())),
            None => (key.trim_end_matches('\r'), ""),
        };
        self.0.get(name).map_or_else(|| key.to_owned(), |text| format!("{text}{rest}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_end_at_tabs_and_spaces() {
        let file = "\u{feff}$OK\tFine\r\n$DIRT\t\tDirt\r\n$READ\tRead\t\r\n";
        let texts = Texts::parse(&file.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>());
        for (key, text) in [
            ("$OK", "Fine"),
            ("$DIRT", "Dirt"),
            ("$READ", "Read"),
            ("$OK\r", "Fine"),
            ("$$OK 5", "Fine 5"),
            ("$NO\r", "$NO\r"),
            ("$$NO 5", "$$NO 5"),
        ] {
            assert_eq!(texts.translated(key), text, "{key:?}");
        }
    }
}
