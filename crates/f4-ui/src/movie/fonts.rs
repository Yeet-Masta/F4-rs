//! Which fonts menus use, by `Interface\FontConfig.txt`.

use crate::translate::tokens::Tokens;

/// What the file of fonts says. Mods replace it to bring fonts of their own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FontConfig {
    /// The movies that have the fonts, in the order in which the player is to look for one.
    pub libraries: Vec<String>,
    /// What the names of fonts in menus stand for. If a name comes again in the file, the first one counts, whatever its
    /// case.
    pub fonts: Vec<Font>,
    /// All letters that a name may have which the player types.
    pub letters_for_names: String,
}

/// What a name of a font in menus, such as `$MAIN_Font`, stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Font {
    /// The name in menus.
    pub alias: String,
    /// The name of the font in its library.
    pub name: String,
    /// How it is drawn.
    pub style: FontStyle,
}

/// How letters are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontStyle {
    /// As the menu asks for it.
    AsAsked,
    /// Neither bold nor slanted.
    Normal,
    /// Bold.
    Bold,
    /// Slanted.
    Italic,
    /// Bold and slanted.
    BoldItalic,
}

impl FontConfig {
    /// Reads the file. Lines that it does not know are skipped, and everything after a `[` at the beginning of a word.
    ///
    /// ```
    /// use f4_ui::movie::fonts::{FontConfig, FontStyle};
    ///
    /// let config = FontConfig::read(b"fontlib \"Interface\\fonts.swf\"\nmap \"$Main\" = \"Arial\" Bold\n");
    /// assert_eq!(config.libraries, ["Interface\\fonts.swf"]);
    /// assert_eq!((&*config.fonts[0].name, config.fonts[0].style), ("Arial", FontStyle::Bold));
    /// ```
    pub fn read(file: &[u8]) -> Self {
        const WORD_ENDS: &[u8] = b" \n\r";

        let mut config = Self::default();
        let mut tokens = Tokens::new(file);
        while let Some(word) = tokens.next(WORD_ENDS) {
            if word.starts_with(b"[") {
                break;
            }
            if word.eq_ignore_ascii_case(b"fontlib") {
                config.libraries.extend(tokens.next(b"\"").map(text));
            } else if word.eq_ignore_ascii_case(b"map") {
                let font = read_font(&mut tokens);
                let is_new =
                    |font: &Font| !config.fonts.iter().any(|known| known.alias.eq_ignore_ascii_case(&font.alias));
                config.fonts.extend(font.filter(is_new));
            } else if word.eq_ignore_ascii_case(b"validNameChars")
                && let Some(letters) = tokens.next(b"\n\r")
            {
                config.letters_for_names = text(letters);
            }
        }
        config
    }

    /// Whether the player can have this name: it is not empty, and has no letter that is not allowed.
    pub fn allows_name(&self, name: &str) -> bool {
        !name.is_empty() && name.chars().all(|letter| self.letters_for_names.contains(letter))
    }
}

/// Reads `"$MAIN_Font" = "Roboto Condensed" Normal`.
fn read_font(tokens: &mut Tokens<u8>) -> Option<Font> {
    let alias = tokens.next(b"\"").map(text)?;
    let _equals_sign = tokens.next(b"\"")?;
    let name = tokens.next(b"\"").map(text)?;
    let style = tokens.next(b" \n\r")?;
    let styles = [
        ("Normal", FontStyle::Normal),
        ("Bold", FontStyle::Bold),
        ("Italic", FontStyle::Italic),
        ("BoldItalic", FontStyle::BoldItalic),
    ];
    let style = styles.iter().find(|(word, _)| style.eq_ignore_ascii_case(word.as_bytes()));
    Some(Font { alias, name, style: style.map_or(FontStyle::AsAsked, |(_, style)| *style) })
}

fn text(bytes: &[u8]) -> String {
    super::decode(bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::{Font, FontConfig, FontStyle};

    fn font(alias: &str, name: &str, style: FontStyle) -> Font {
        Font { alias: alias.to_owned(), name: name.to_owned(), style }
    }

    #[test]
    fn words_are_known_whatever_their_case() {
        let config = FontConfig::read(
            b"FONTLIB \"a.swf\"\r\nhello\r\nMap \"$A\" = \"One\" bolditalic\r\nmap \"$B\" = \"Two\" Thin\r\n\
              map \"$a\" = \"Three\" Bold\r\n",
        );
        assert_eq!(config.libraries, ["a.swf"]);
        let expected = [font("$A", "One", FontStyle::BoldItalic), font("$B", "Two", FontStyle::AsAsked)];
        assert_eq!(config.fonts, expected);
    }

    #[test]
    fn a_bracket_ends_the_file() {
        let config = FontConfig::read(b"fontlib \"a.swf\"\n[old]\nfontlib \"b.swf\"\n");
        assert_eq!(config.libraries, ["a.swf"]);
    }

    #[test]
    fn names_have_only_letters_that_are_allowed() {
        let config = FontConfig::read("validNameChars \"AaÄ \"\n".as_bytes());
        assert!(config.allows_name("Aa Ä"));
        assert!(!config.allows_name("Ab"));
        assert!(!config.allows_name(""));
        // The quotation marks belong to the letters, as the whole line does.
        assert!(config.allows_name("\""));
    }
}
