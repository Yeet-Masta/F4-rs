//! What is on the screen while a terminal is hacked.
//!
//! A *place* is the number of a letter, from 0 to [`LETTERS`]: down the lines of the left column, and then down those of
//! the right one. Words go on from one line to the next.

use std::ops::Range;

use f4_core::random::Random;

/// Lines of the screen.
pub const LINES: usize = 16;
/// Letters in a line of a column.
pub const LETTERS_IN_LINE: usize = 12;
/// Letters in a column.
pub const LETTERS_IN_COLUMN: usize = LINES * LETTERS_IN_LINE;
/// Letters that the player can point at.
pub const LETTERS: usize = 2 * LETTERS_IN_COLUMN;

/// What stands between the words.
pub(super) const GARBAGE: &[u8; 30] = b"!@#$%^*()_+=-`[]{}|;':,./<>?\\\"";

/// Letters of the text that one column takes, with its address and the spaces.
const TEXT_IN_COLUMN: usize = 20;
/// Letters of the text in a line, with the one that ends it.
const TEXT_IN_LINE: usize = 2 * TEXT_IN_COLUMN;
/// Letters of an address, such as `0xF4A0`, and the space behind it.
const ADDRESS: usize = 7;

/// The letters on the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Board {
    letters: [u8; LETTERS],
    address: u16,
}

impl Board {
    /// Puts words at their places, in order, and garbage between them.
    pub(super) fn new<'a>(
        address: u16,
        words: impl IntoIterator<Item = (usize, &'a [u8])>,
        random: &mut Random,
    ) -> Self {
        let mut letters = [0; LETTERS];
        let mut fill = |letters: &mut [u8]| {
            letters.fill_with(|| GARBAGE[random.below(GARBAGE.len() as u32) as usize]);
        };
        let mut end = 0;
        for (place, word) in words {
            fill(&mut letters[end..place]);
            end = place + word.len();
            letters[place..end].copy_from_slice(word);
        }
        fill(&mut letters[end..]);
        Self { letters, address }
    }

    /// All letters by their places. They have no encoding, as words come from a file of the game or of a mod.
    pub fn letters(&self) -> &[u8; LETTERS] {
        &self.letters
    }

    /// Replaces letters with dots.
    pub(super) fn remove(&mut self, places: Range<usize>) {
        self.letters[places].fill(b'.');
    }

    /// The text for the movie: an address in front of each line of each column.
    pub fn text(&self) -> Vec<u8> {
        let mut text = Vec::with_capacity(LINES * TEXT_IN_LINE);
        for line in 0..LINES {
            for (column, end) in b" \n".iter().enumerate() {
                let line_of_all = column * LINES + line;
                let address = self.address.wrapping_add((line_of_all * LETTERS_IN_LINE) as u16);
                text.extend(format!("0x{address:04X} ").bytes());
                text.extend(&self.letters[line_of_all * LETTERS_IN_LINE..][..LETTERS_IN_LINE]);
                text.push(*end);
            }
        }
        text
    }
}

/// Where the letter of a place is in the [text](Board::text).
pub fn place_in_text(place: usize) -> usize {
    let column = place / LETTERS_IN_COLUMN;
    let line = place % LETTERS_IN_COLUMN / LETTERS_IN_LINE;
    line * TEXT_IN_LINE + column * TEXT_IN_COLUMN + ADDRESS + place % LETTERS_IN_LINE
}

/// The place of a letter of the [text](Board::text), which is in `line`. Addresses and spaces have none.
pub fn place_at(in_text: usize, line: usize) -> Option<usize> {
    if line >= LINES {
        return None;
    }
    let in_line = in_text.checked_sub(line * TEXT_IN_LINE)?;
    let letter = (in_line % TEXT_IN_COLUMN).checked_sub(ADDRESS)?;
    let is_on_board = in_line < TEXT_IN_LINE && letter < LETTERS_IN_LINE;
    is_on_board.then(|| in_line / TEXT_IN_COLUMN * LETTERS_IN_COLUMN + line * LETTERS_IN_LINE + letter)
}
