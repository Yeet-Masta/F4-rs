//! What the game counts as white space.

pub mod extra;

/// Whether the game skips `letter` at the ends of a text. Fewer letters than `char::is_whitespace` accepts.
pub fn is_whitespace(letter: char) -> bool {
    matches!(letter, ' ' | '\t' | '\r' | '\n')
}

/// `text` without white space at its ends.
pub fn trim(text: &str) -> &str {
    text.trim_matches(is_whitespace)
}

/// `text` without white space at its end.
pub fn trim_end(text: &str) -> &str {
    text.trim_end_matches(is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::{trim, trim_end};

    #[test]
    fn keeps_white_space_that_the_game_does_not_know() {
        assert_eq!(trim(" \t\r\n\u{b}a b\u{a0} \n"), "\u{b}a b\u{a0}");
        assert_eq!(trim_end(" a \n"), " a");
        assert_eq!(trim(" \n"), "");
    }
}
