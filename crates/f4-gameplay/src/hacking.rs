//! The game of words that opens a terminal.
//!
//! [`Hacking`] is one game: the [board](Board), the words in it, and where the player points. It draws nothing and plays
//! no sounds. [`pages`] says what a terminal shows once it is open.

pub mod board;
pub mod dictionary;
pub mod pages;

use f4_core::random::Random;

pub use self::{board::Board, dictionary::Dictionary};
use self::{
    board::{LETTERS, LETTERS_IN_COLUMN, LETTERS_IN_LINE},
    dictionary::Word,
};

/// How many wrong words the player may choose, before perks.
pub const USUAL_TRIES: f32 = 4.0;

/// A game of words that goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hacking {
    board: Board,
    /// In the order of their places.
    words: Vec<PlacedWord>,
    /// Which word opens the terminal.
    password: usize,
    length: usize,
    /// The letter that the player points at.
    place: usize,
    tries: u32,
    /// Where the brackets begin that the player chose already.
    used_brackets: Vec<usize>,
    /// Whether brackets gave all tries back. They do so once in each game.
    were_tries_reset: bool,
}

/// A word on the board.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PlacedWord {
    letters: Word,
    place: usize,
    /// Whether brackets replaced it with dots.
    is_removed: bool,
}

/// What the player points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointed {
    /// A word, by its number on the board.
    Word(usize),
    /// Brackets that fit together, and that help.
    Brackets {
        /// The place of the one that closes.
        end: usize,
    },
    /// Anything else.
    Letter,
}

/// Where to go on the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names say it")]
pub enum Direction {
    Up,
    Right,
    Down,
    Left,
}

/// What the terminal answers to a choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// This is the password.
    Accepted,
    /// It is not.
    Denied {
        /// How many letters are the same as in the password, at the same place.
        likeness: u32,
    },
    /// It is not, and that was the last try.
    LockedOut,
    /// Brackets removed a word that is not the password.
    DudRemoved,
    /// Brackets gave all tries back.
    TriesReset,
    /// This can not be chosen.
    Error,
}

/// What makes one game different from another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// How many words there are, if the board has room for them: see [`f4_core::formulas::locks::HackingWords`].
    pub words: u32,
    /// How many letters each word has: see [`f4_core::formulas::locks::password_length`].
    pub length: u32,
    /// How many words the player may choose: see [`tries`].
    pub tries: u32,
    /// The address in front of the first line, which only looks like one.
    pub address: u16,
}

/// How many words the player may choose, when perks made `allowed` of the [usual number](USUAL_TRIES).
pub fn tries(allowed: f32) -> u32 {
    const MOST: u32 = 5;
    // A number below 0 becomes a very high one, as in the original.
    (allowed as i64 as u32).clamp(1, MOST)
}

impl Hacking {
    /// Begins a game with words of `dictionary`, which get another order by this. Without words of the right length,
    /// there is only garbage on the board.
    pub fn new(rules: Rules, dictionary: &mut Dictionary, random: &mut Random) -> Self {
        let length = rules.length as usize;
        let chosen = dictionary.choose(rules.words, length, random);
        let words = place_words(chosen, length, random);
        let password = random.below(words.len() as u32) as usize;
        let board = Board::new(rules.address, words.iter().map(|word| (word.place, &*word.letters)), random);
        Self {
            board,
            words,
            password,
            length,
            place: 0,
            tries: rules.tries,
            used_brackets: Vec::new(),
            were_tries_reset: false,
        }
    }

    /// What is on the screen.
    pub fn board(&self) -> &Board {
        &self.board
    }

    /// How many more words the player may choose.
    pub fn tries(&self) -> u32 {
        self.tries
    }

    /// The letter that the player points at.
    pub fn place(&self) -> usize {
        self.place
    }

    /// Points at a letter. What is not on the board changes nothing.
    pub fn point_at(&mut self, place: usize) {
        if place < LETTERS {
            self.place = place;
        }
    }

    /// Points at what is next to this in a direction, if there is something. Words are left as a whole.
    pub fn step(&mut self, direction: Direction) {
        /// From the end of a line in the left column to the beginning of the same line in the right one.
        const TO_RIGHT_COLUMN: usize = LETTERS_IN_COLUMN - LETTERS_IN_LINE + 1;

        let place = self.place;
        let in_line = place % LETTERS_IN_LINE;
        let is_left_column = place < LETTERS_IN_COLUMN;
        let word = self.word_at(place).map(|index| self.words[index].place);
        self.place = match direction {
            Direction::Up if place % LETTERS_IN_COLUMN >= LETTERS_IN_LINE => place - LETTERS_IN_LINE,
            Direction::Down if place % LETTERS_IN_COLUMN < LETTERS_IN_COLUMN - LETTERS_IN_LINE => {
                place + LETTERS_IN_LINE
            }
            Direction::Right => {
                let next = word.map_or(place + 1, |word| word + self.length);
                let last_in_line = place - in_line + LETTERS_IN_LINE - 1;
                if next <= last_in_line {
                    next
                } else if is_left_column {
                    last_in_line + TO_RIGHT_COLUMN
                } else {
                    place
                }
            }
            Direction::Left => {
                let first_in_line = place - in_line;
                match word.unwrap_or(place).checked_sub(1) {
                    Some(next) if next >= first_in_line => next,
                    _ if !is_left_column => first_in_line - TO_RIGHT_COLUMN,
                    _ => place,
                }
            }
            Direction::Up | Direction::Down => place,
        };
    }

    /// What the player points at.
    pub fn pointed(&self) -> Pointed {
        if let Some(word) = self.word_at(self.place) {
            Pointed::Word(word)
        } else if let Some(end) = self.closing_bracket() {
            Pointed::Brackets { end }
        } else {
            Pointed::Letter
        }
    }

    /// The places that are lit up, as what the player points at is chosen as a whole.
    pub fn lit(&self) -> std::ops::Range<usize> {
        match self.pointed() {
            Pointed::Word(word) => self.words[word].place..self.words[word].place + self.length,
            Pointed::Brackets { end } => self.place..end + 1,
            Pointed::Letter => self.place..self.place + 1,
        }
    }

    /// Chooses what the player points at. After [`Answer::Accepted`] and [`Answer::LockedOut`], the game is over.
    pub fn choose(&mut self, random: &mut Random) -> Answer {
        /// One in so many brackets gives all tries back.
        const RESETS_ONE_IN: u32 = 4;

        match self.pointed() {
            Pointed::Word(word) => {
                self.tries = self.tries.saturating_sub(1);
                if word == self.password {
                    Answer::Accepted
                } else if self.tries == 0 {
                    Answer::LockedOut
                } else {
                    let password = &self.words[self.password].letters;
                    Answer::Denied { likeness: dictionary::likeness(&self.words[word].letters, password) as u32 }
                }
            }
            Pointed::Brackets { .. } => {
                let resets = !self.were_tries_reset && random.below(RESETS_ONE_IN) == 0;
                if resets {
                    self.were_tries_reset = true;
                } else {
                    self.remove_dud(random);
                }
                self.used_brackets.push(self.place);
                if resets { Answer::TriesReset } else { Answer::DudRemoved }
            }
            Pointed::Letter => Answer::Error,
        }
    }

    /// Gives the player this many tries, after [`Answer::TriesReset`]. Perks are asked again for this.
    pub fn reset_tries(&mut self, tries: u32) {
        self.tries = tries;
    }

    /// The word at a place.
    fn word_at(&self, place: usize) -> Option<usize> {
        self.words.iter().position(|word| !word.is_removed && (word.place..word.place + self.length).contains(&place))
    }

    /// Whether brackets can remove this word.
    fn is_dud(&self, word: usize) -> bool {
        word != self.password && !self.words[word].is_removed
    }

    /// The place of the bracket that fits to the one that the player points at. There is none if it was used, or if no
    /// dud is left.
    fn closing_bracket(&self) -> Option<usize> {
        const PAIRS: [(u8, u8); 4] = [(b'(', b')'), (b'[', b']'), (b'{', b'}'), (b'<', b'>')];

        if self.used_brackets.contains(&self.place) || !(0..self.words.len()).any(|word| self.is_dud(word)) {
            return None;
        }
        let letters = self.board.letters();
        let (_, closing) = PAIRS.into_iter().find(|(opening, _)| *opening == letters[self.place])?;
        let end_of_line = (self.place / LETTERS_IN_LINE + 1) * LETTERS_IN_LINE;
        (self.place + 1..end_of_line)
            .take_while(|&place| board::GARBAGE.contains(&letters[place]))
            .find(|&place| letters[place] == closing)
    }

    /// Replaces a word that is not the password with dots. There has to be one.
    fn remove_dud(&mut self, random: &mut Random) {
        let dud = loop {
            let word = random.below(self.words.len() as u32) as usize;
            if self.is_dud(word) {
                break word;
            }
        };
        let word = &mut self.words[dud];
        word.is_removed = true;
        self.board.remove(word.place..word.place + self.length);
    }
}

/// Finds places for words that do not touch. What comes after a word that found none is left out.
fn place_words(chosen: Vec<Word>, length: usize, random: &mut Random) -> Vec<PlacedWord> {
    const MOST_ATTEMPTS: usize = 101;
    /// Fewest letters between two words, without the one right behind a word.
    const GAP: usize = 2;

    let mut words: Vec<PlacedWord> = Vec::with_capacity(chosen.len());
    for letters in chosen {
        let places = (LETTERS + 1 - length) as u32;
        let free = (0..MOST_ATTEMPTS).map(|_| random.below(places) as usize).find(|&place| {
            words.iter().all(|other| place + length + GAP < other.place || place > other.place + length + GAP)
        });
        let Some(place) = free else { break };
        words.push(PlacedWord { letters, place, is_removed: false });
    }
    words.sort_by_key(|word| word.place);
    words
}

#[cfg(test)]
mod tests;
