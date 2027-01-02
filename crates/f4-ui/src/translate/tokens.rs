//! How the game takes its text files for menus apart.

/// The letters of a file, from which tokens are taken one after the other. What ends a token differs from one to the
/// next.
pub(crate) struct Tokens<L> {
    letters: Vec<L>,
    position: usize,
}

impl<L: Copy + Default + PartialEq> Tokens<L> {
    /// How many letters the game reads at once.
    const PIECE: usize = 255;

    /// The game reads a file in pieces, and skips the rest of a piece in which there is a zero.
    pub fn new(file: &[L]) -> Self {
        let zero = L::default();
        let pieces = file.chunks(Self::PIECE);
        let letters = pieces.flat_map(|piece| piece.iter().copied().take_while(|letter| *letter != zero)).collect();
        Self { letters, position: 0 }
    }

    /// The letters up to the next separator, without separators before them. The one that ends the token is used up.
    pub fn next(&mut self, separators: &[L]) -> Option<&[L]> {
        let is_separator = |letter: &L| separators.contains(letter);
        let rest = self.letters.get(self.position..)?;
        let start = self.position + rest.iter().position(|letter| !is_separator(letter))?;
        let rest = &self.letters[start..];
        let length = rest.iter().position(is_separator).unwrap_or(rest.len());
        self.position = start + length + 1;
        Some(&rest[..length])
    }
}

#[cfg(test)]
mod tests {
    use super::Tokens;

    fn all(file: &[u8]) -> Vec<String> {
        let mut tokens = Tokens::new(file);
        std::iter::from_fn(|| Some(String::from_utf8_lossy(tokens.next(b"\t\n")?).into_owned())).collect()
    }

    #[test]
    fn separators_in_a_row_count_as_one() {
        assert_eq!(all(b"\n\na\t\tb\nc"), ["a", "b", "c"]);
        assert_eq!(all(b"a\n"), ["a"]);
        assert!(all(b"\n\t").is_empty());
        assert!(all(b"").is_empty());
    }

    #[test]
    fn only_the_separator_right_behind_a_token_is_used_up() {
        let mut tokens = Tokens::new(b"map \"a\" = \"b\" Bold\n".as_slice());
        assert_eq!(tokens.next(b" "), Some(b"map".as_slice()));
        assert_eq!(tokens.next(b"\""), Some(b"a".as_slice()));
        assert_eq!(tokens.next(b"\""), Some(b" = ".as_slice()));
        assert_eq!(tokens.next(b"\""), Some(b"b".as_slice()));
        assert_eq!(tokens.next(b" \n"), Some(b"Bold".as_slice()));
        assert_eq!(tokens.next(b" \n"), None);
    }

    #[test]
    fn a_zero_hides_the_rest_of_its_piece() {
        let mut file = b"ab\0cd".to_vec();
        file.resize(255, b'x');
        file.extend(b"ef\tgh");
        assert_eq!(all(&file), ["abef", "gh"]);
    }
}
