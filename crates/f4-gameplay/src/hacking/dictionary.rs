//! The words that terminals use.

use std::collections::BTreeMap;

use f4_core::random::Random;

use super::board::LETTERS;

/// A word. It has no encoding, and each byte takes the place of one letter.
pub type Word = Box<[u8]>;

/// All words that can be passwords, by their length.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dictionary {
    by_length: BTreeMap<usize, Vec<Word>>,
}

impl Dictionary {
    /// The file with the words of the game, in the folder `Data` or an archive. Mods replace it.
    pub const FILE: &str = "Interface/FalloutDict.txt";

    /// Reads a file with words between spaces and ends of lines. It ends at the first zero.
    pub fn read(file: &[u8]) -> Self {
        let text = file.split(|byte| *byte == 0).next().unwrap_or_default();
        text.split(|byte| b" \r\n".contains(byte)).filter(|word| !word.is_empty()).map(Word::from).collect()
    }

    /// The words with this many letters.
    pub fn words(&self, length: usize) -> &[Word] {
        self.by_length.get(&length).map_or(&[], Vec::as_slice)
    }

    /// Chooses `count` words that are a little alike, so that wrong ones tell the player something. It can give fewer, and
    /// none that are longer than the board.
    ///
    /// The order of the words is another one after it.
    pub(super) fn choose(&mut self, count: u32, length: usize, random: &mut Random) -> Vec<Word> {
        /// How often all words are looked at before the demands get lower. The original does this for a tenth of a
        /// second.
        const ROUNDS: usize = 100;
        /// How many times words without a common letter are made more likely, before more of the words may be equally like
        /// the last one.
        const STEPS: u32 = 10;

        let count = count as usize;
        let Some(words) = self.by_length.get_mut(&length).filter(|_| count > 0 && (1..=LETTERS).contains(&length))
        else {
            return Vec::new();
        };
        let mut chosen = Vec::new();
        let fewest_equally_like = count.saturating_sub(2) / length + 1;
        for most_equally_like in fewest_equally_like..=(count / 2).max(fewest_equally_like) {
            for leniency in 0..STEPS {
                let demands = Demands { count, leniency, most_equally_like };
                for _ in 0..ROUNDS {
                    shuffle(words, random);
                    chosen = demands.choose(words, random);
                    if chosen.len() == count {
                        return chosen;
                    }
                }
            }
        }
        chosen
    }
}

impl FromIterator<Word> for Dictionary {
    fn from_iter<I: IntoIterator<Item = Word>>(words: I) -> Self {
        let mut dictionary = Self::default();
        for word in words {
            dictionary.by_length.entry(word.len()).or_default().push(word);
        }
        dictionary
    }
}

/// What words have to be like to be chosen together.
#[derive(Clone, Copy, Debug)]
struct Demands {
    count: usize,
    /// How many in ten words without a common letter are taken.
    leniency: u32,
    /// With how many words the last one may have the same number of common letters.
    most_equally_like: usize,
}

impl Demands {
    /// Takes words in their order until there are enough.
    fn choose(&self, words: &[Word], random: &mut Random) -> Vec<Word> {
        let mut chosen: Vec<Word> = Vec::with_capacity(self.count);
        for word in words {
            if chosen.len() == self.count {
                break;
            }
            if self.fits(word, &chosen, random) {
                chosen.push(word.clone());
            }
        }
        chosen
    }

    /// Whether a word goes with those that were chosen before.
    ///
    /// Only what it has in common with the newest of them counts, although all are looked at. The original does so too,
    /// most likely by mistake, and boards would be different without it.
    fn fits(&self, word: &[u8], chosen: &[Word], random: &mut Random) -> bool {
        const MOST_COMPARED: usize = 8;

        let is_last = chosen.len() + 1 == self.count;
        let mut equally_like = [0; MOST_COMPARED];
        let mut fits = true;
        for other in chosen {
            let likeness = likeness(word, other);
            fits = if likeness == word.len() {
                false
            } else if !is_last {
                likeness != 0 || random.below(10) < self.leniency
            } else if let Some(equally_like) = equally_like.get_mut(likeness) {
                *equally_like += 1;
                *equally_like <= self.most_equally_like
            } else {
                true
            };
        }
        fits
    }
}

/// Lets each word change places with another one.
fn shuffle(words: &mut [Word], random: &mut Random) {
    for index in 0..words.len() {
        words.swap(index, random.below(words.len() as u32) as usize);
    }
}

/// How many letters two words have in common, at the same places.
pub(super) fn likeness(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).filter(|(a, b)| a == b).count()
}
