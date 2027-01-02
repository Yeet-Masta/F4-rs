//! The code of filters: two bytes for what to do, and what belongs to it behind them.

use super::{compile::Literal, operation};

/// Code that is being written. It ends where it would get too long.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Code(Vec<u8>);

impl Code {
    /// How many bytes there is room for.
    const MOST: usize = 2048;

    /// The bytes so far.
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    /// Takes the bytes.
    pub fn into_bytes(self) -> Vec<u8> {
        self.0
    }

    /// Adds something to do, by its number. Without room, nothing happens.
    pub fn push_operation(&mut self, operation: u16) {
        if self.0.len() < Self::MOST {
            self.0.extend(operation.to_le_bytes());
        }
    }

    /// Adds a whole number, and says whether it fits. The lowest two bytes of any other are added.
    pub fn push_whole(&mut self, number: i32) -> bool {
        const LIMIT: i32 = 0xffff;
        self.push_operation(operation::WHOLE);
        self.push_operation(number as u16);
        (-LIMIT..=LIMIT).contains(&number)
    }

    /// Adds a number, and says whether it fits. Code has hundredths of it, in two bytes.
    pub fn push_number(&mut self, number: f32) -> bool {
        const LIMIT: f32 = 65535.0;
        let hundredths = number * 100.0;
        self.push_operation(operation::NUMBER);
        // Of a number that is too large for 32 bits, nothing is left.
        self.push_operation(if hundredths.abs() < i32::MAX as f32 { hundredths as i32 as u16 } else { 0 });
        (-LIMIT..=LIMIT).contains(&hundredths)
    }

    /// Adds a text, and says whether there is room for it. What comes before the text itself stays there without it.
    pub fn push_text(&mut self, text: &[u8]) -> bool {
        // It ends with a zero, and the next operation begins at an even place.
        let length = (text.len() + 2) & !1;
        self.push_operation(operation::TEXT);
        self.push_operation(length as u16);
        if self.0.len() + length > Self::MOST {
            return false;
        }
        self.0.extend(text);
        self.0.resize(self.0.len() + length - text.len(), 0);
        true
    }

    /// Adds what a literal stands for, and says whether it stands for anything: `-` is no number.
    pub fn push_literal(&mut self, literal: &Literal) -> bool {
        match literal {
            Literal::Text(text) => {
                self.push_text(text);
            }
            Literal::Whole(digits) => {
                let Some(number) = whole(digits) else { return false };
                self.push_whole(number);
            }
            Literal::Number(digits) => {
                let Some(number) = str::from_utf8(digits).ok().and_then(|digits| digits.parse().ok()) else {
                    return false;
                };
                self.push_number(number);
            }
        }
        true
    }
}

/// The number that digits stand for, with the lowest 32 bits of one that is too large.
fn whole(digits: &[u8]) -> Option<i32> {
    let (is_negative, digits) = digits.strip_prefix(b"-").map_or((false, digits), |digits| (true, digits));
    let add = |number: i32, digit: &u8| number.wrapping_mul(10).wrapping_add((digit - b'0').into());
    let number = (!digits.is_empty()).then(|| digits.iter().fold(0, add))?;
    Some(if is_negative { number.wrapping_neg() } else { number })
}

/// Reads the code of a filter from its start to its end.
#[derive(Clone, Debug)]
pub struct Reader<'a> {
    code: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    /// Begins at the start.
    pub fn new(code: &'a [u8]) -> Self {
        Self { code, position: 0 }
    }

    /// Whether something is left.
    pub fn has_more(&self) -> bool {
        self.position < self.code.len()
    }

    /// The next two bytes, or 0 at the end.
    pub(super) fn word(&mut self) -> u16 {
        let word = self.code.get(self.position..).and_then(|rest| rest.first_chunk()).copied();
        if self.has_more() {
            self.position += 2;
        }
        u16::from_le_bytes(word.unwrap_or_default())
    }

    /// What is left, beginning with the next part, whose length stands in front of it. The reader goes on behind it.
    ///
    /// Broken code can say that a part is longer than the code. The original then reads what is behind that in memory.
    fn next_part(&mut self) -> &'a [u8] {
        let length = usize::from(self.word());
        let rest = self.code.get(self.position..).unwrap_or_default();
        self.position += length;
        rest
    }

    /// The next text, without the zero at its end.
    pub fn text(&mut self) -> &'a [u8] {
        self.next_part().split(|&letter| letter == 0).next().unwrap_or_default()
    }

    /// The number of the next property, or nothing if the code ends before it.
    pub fn property(&mut self) -> Option<u16> {
        self.next_part().first_chunk().copied().map(u16::from_le_bytes)
    }

    /// The number of the next property, which the code has by its name. `find` knows those.
    pub fn named_property(&mut self, find: impl FnOnce(&[u8]) -> Option<u16>) -> Option<u16> {
        find(self.text())
    }
}
