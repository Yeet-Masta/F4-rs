//! Texts of menus in the language of the player.
//!
//! Movies and the game show texts such as `$CANCEL`. The player of the movies asks for each text that begins with `$`
//! what to show in its place. The answers are in `Interface\Translate_en.txt`, or the file of another language. Mods
//! bring files of their own, named after their plugins, or replace the game's.

pub(crate) mod tokens;

use std::{borrow::Cow, collections::HashMap, error, fmt, sync::Arc};

use self::tokens::Tokens;

/// The mark at the beginning of files with two bytes for each letter.
const BYTE_ORDER_MARK: u16 = 0xfeff;
const TAB: u16 = b'\t' as u16;
const LINE_FEED: u16 = b'\n' as u16;
const CARRIAGE_RETURN: u16 = b'\r' as u16;

/// What to show for texts that begin with `$`.
#[derive(Clone, Debug, Default)]
pub struct Translations {
    texts: HashMap<Box<str>, Arc<str>>,
}

/// A mod's file is not in UTF-16 with its mark at the beginning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotUtf16;

impl fmt::Display for NotUtf16 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the file is not in UTF-16 with a byte order mark")
    }
}

impl error::Error for NotUtf16 {}

/// The path of the game's file for a language, which is what `sLanguage:General` says, such as `en`.
pub fn path(language: &str) -> String {
    format!(r"Interface\Translate_{language}.txt")
}

/// The path of the file that belongs to a plugin, such as `MyMod.esp`, if that is the name of a plugin.
pub fn path_for_plugin(plugin: &str, language: &str) -> Option<String> {
    let (name, extension) = plugin.rsplit_once('.')?;
    let is_plugin = ["esm", "esp", "esl"].iter().any(|known| extension.eq_ignore_ascii_case(known));
    is_plugin.then(|| format!(r"Interface\Translations\{name}_{language}.txt"))
}

impl Translations {
    /// Adds the game's own file, or that of a mod with the same name.
    ///
    /// Texts and translations take turns, whatever separates them: tabs or ends of lines, however many. So a text without
    /// a translation takes the next text for it, and everything after it in the file is the wrong way around. If a text
    /// comes again, the last one counts.
    pub fn add(&mut self, file: &[u8]) {
        const SEPARATORS: [u16; 4] = [BYTE_ORDER_MARK, CARRIAGE_RETURN, TAB, LINE_FEED];

        let letters: Vec<_> = utf_16(file).collect();
        let mut tokens = Tokens::new(&letters);
        while let Some(text) = tokens.next(&SEPARATORS).map(String::from_utf16_lossy)
            && let Some(translation) = tokens.next(&SEPARATORS).map(String::from_utf16_lossy)
        {
            self.texts.insert(text.into(), translation.into());
        }
    }

    /// Adds the file of a plugin, as the script extender F4SE does. These come after the game's file, in the order of
    /// `Plugins.txt`.
    ///
    /// Each line has a text, a tab and its translation. What is there already stays, so that the game's own texts cannot
    /// be changed this way, and the first of two plugins counts. An empty line without a carriage return ends the file.
    ///
    /// # Errors
    ///
    /// If the file does not begin with the mark of UTF-16. An empty file is fine.
    pub fn add_for_plugin(&mut self, file: &[u8]) -> Result<(), NotUtf16> {
        /// A longer line goes on as if it were another one.
        const LONGEST_LINE: usize = 511;
        /// A `$` with a letter, a tab, and one letter for the translation.
        const SHORTEST_LINE: usize = 4;
        /// A `$` with a letter.
        const SHORTEST_TEXT: usize = 2;

        let mut letters = utf_16(file);
        match letters.next() {
            None => return Ok(()),
            Some(BYTE_ORDER_MARK) => {}
            Some(_) => return Err(NotUtf16),
        }
        loop {
            let line: Vec<_> = letters.by_ref().take(LONGEST_LINE).take_while(|letter| *letter != LINE_FEED).collect();
            if line.is_empty() {
                return Ok(());
            }
            if line.len() < SHORTEST_LINE || line[0] != u16::from(b'$') {
                continue;
            }
            let line = line.strip_suffix(&[CARRIAGE_RETURN]).unwrap_or(&line);
            let Some(tab) = line.iter().rposition(|letter| *letter == TAB).filter(|tab| *tab >= SHORTEST_TEXT) else {
                continue;
            };
            let text = String::from_utf16_lossy(&line[..tab]).into();
            self.texts.entry(text).or_insert_with(|| String::from_utf16_lossy(&line[tab + 1..]).into());
        }
    }

    /// What to show for a text. That is the text itself if nobody translated it.
    ///
    /// A text that begins with `$$` is translated up to its first white space, and what follows stays: `$$Level 5` can
    /// become `Stufe 5`.
    pub fn translate<'a>(&'a self, text: &'a str) -> Cow<'a, str> {
        let Some(name) = text.strip_prefix('$') else { return Cow::Borrowed(text) };
        let (key, rest) = if name.starts_with('$') {
            name.split_at(name.find(is_space).unwrap_or(name.len()))
        } else {
            (text.strip_suffix('\r').unwrap_or(text), "")
        };
        match self.texts.get(key) {
            Some(translation) if key != "$" && rest.is_empty() => Cow::Borrowed(translation),
            Some(translation) if key != "$" => Cow::Owned(format!("{translation}{rest}")),
            _ => Cow::Borrowed(text),
        }
    }

    /// How many texts have a translation.
    pub fn len(&self) -> usize {
        self.texts.len()
    }

    /// Whether nothing is translated.
    pub fn is_empty(&self) -> bool {
        self.texts.is_empty()
    }
}

/// The letters of a file. A single byte at its end is left out.
fn utf_16(file: &[u8]) -> impl Iterator<Item = u16> {
    file.as_chunks().0.iter().map(|letter| u16::from_le_bytes(*letter))
}

/// White space as in C.
fn is_space(letter: char) -> bool {
    matches!(letter, '\t'..='\r' | ' ')
}

#[cfg(test)]
mod tests {
    use super::{NotUtf16, Translations, path, path_for_plugin};

    /// A file in UTF-16, without a mark of its own.
    fn file(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn a_text_without_a_translation_takes_the_next_one() {
        let mut texts = Translations::default();
        texts.add(&file("\u{feff}$OK\tGut\r\n$NO\t\r\n$YES\tJa\r\n$BACK\tZurück"));
        assert_eq!(texts.translate("$OK"), "Gut");
        assert_eq!(texts.translate("$NO"), "$YES");
        assert_eq!(texts.translate("$YES"), "$YES");
        assert_eq!(texts.translate("Ja"), "Ja");
        assert_eq!(texts.translate("$BACK"), "$BACK");
        assert_eq!(texts.len(), 3);
    }

    #[test]
    fn plugins_add_texts_and_change_none() {
        let mut texts = Translations::default();
        texts.add(&file("$OK\tGut"));
        texts.add_for_plugin(&file("\u{feff}$OK\tBad\r\n$MOD\tFirst\r\n")).unwrap();
        texts.add_for_plugin(&file("\u{feff}$MOD\tSecond\n$OTHER\tThere\n\n$AFTER\tLost\n")).unwrap();
        let shown = ["$OK", "$MOD", "$OTHER", "$AFTER"].map(|text| texts.translate(text).into_owned());
        assert_eq!(shown, ["Gut", "First", "There", "$AFTER"]);
    }

    #[test]
    fn lines_of_plugins_are_as_the_script_extender_reads_them() {
        let mut texts = Translations::default();
        let long = "x".repeat(520);
        let lines = format!("\u{feff}no dollar\tA\r\n$\tB\r\n\r\n$a b\tc\td\r\n$LONG\t{long}\r\n$E\t\r\n$LAST\tEnd");
        texts.add_for_plugin(&file(&lines)).unwrap();
        assert_eq!(texts.translate("$a b\tc"), "d");
        assert_eq!(texts.translate("$"), "$");
        assert_eq!(texts.translate("$LONG").len(), 511 - "$LONG\t".len());
        // Four letters with the carriage return are enough, and then nothing is left to show.
        assert_eq!(texts.translate("$E"), "");
        assert_eq!(texts.translate("$LAST"), "End");
        assert_eq!(texts.len(), 4);
    }

    #[test]
    fn a_file_of_a_plugin_needs_the_mark() {
        let mut texts = Translations::default();
        assert_eq!(texts.add_for_plugin(&file("$A\tB\n")), Err(NotUtf16));
        assert_eq!(texts.add_for_plugin(b"$A\tB\n"), Err(NotUtf16));
        assert_eq!(texts.add_for_plugin(b""), Ok(()));
        assert!(texts.is_empty());
    }

    #[test]
    fn two_dollars_keep_what_follows() {
        let mut texts = Translations::default();
        texts.add(&file("$Level\tStufe\n$Level 5\tNo\n$\tNever"));
        assert_eq!(texts.translate("$$Level 5"), "Stufe 5");
        assert_eq!(texts.translate("$$Level"), "Stufe");
        assert_eq!(texts.translate("$$None 5"), "$$None 5");
        assert_eq!(texts.translate("$Level\r"), "Stufe");
        assert_eq!(texts.translate("$$"), "$$");
        assert_eq!(texts.translate("$"), "$");
        assert_eq!(texts.translate(""), "");
    }

    #[test]
    fn plugins_have_files_named_after_them() {
        assert_eq!(path("en"), r"Interface\Translate_en.txt");
        let expected = Some(r"Interface\Translations\My.Mod_de.txt".to_owned());
        assert_eq!(path_for_plugin("My.Mod.ESP", "de"), expected);
        assert_eq!(path_for_plugin("My.Mod.ba2", "de"), None);
        assert_eq!(path_for_plugin("MyMod", "de"), None);
    }
}
