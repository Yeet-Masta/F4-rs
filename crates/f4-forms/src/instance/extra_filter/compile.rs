//! From the text of a filter to its code.

use super::{Filter, code::Code, operation, run::Comparison};

/// Something that a property is compared with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Literal {
    /// A number with a point, as it is written.
    Number(Vec<u8>),
    /// A whole number, as it is written. `true` and `false` are 1 and 0.
    Whole(Vec<u8>),
    /// Any other text. In quotes, it can look like a number.
    Text(Vec<u8>),
}

impl Literal {
    /// Reads the literal at the start of a text, and says whether another one can follow. Commas are between them.
    ///
    /// There is none in `12a` or behind a quote that nothing ends. Text without quotes goes on to the end, also beyond
    /// commas.
    pub fn read(text: &[u8]) -> Option<(Self, bool)> {
        if let Some(quoted) = text.strip_prefix(b"\"") {
            let end = quoted.iter().position(|&letter| letter == b'"')?;
            return Some((Self::Text(quoted[..end].to_vec()), true));
        }
        let word = |word: &[u8]| text.get(..word.len()).is_some_and(|start| start.eq_ignore_ascii_case(word));
        let (mut digits, rest) = match text {
            _ if word(b"true") => (vec![b'1'], &text[4..]),
            _ if word(b"false") => (vec![b'0'], &text[5..]),
            [first @ (b'-' | b'0'..=b'9'), rest @ ..] => (vec![*first], rest),
            [] | [b',', ..] => return None,
            _ => return Some((Self::Text(text.to_vec()), false)),
        };
        let mut has_point = false;
        for &letter in rest {
            match letter {
                b'0'..=b'9' => {}
                b'.' if !has_point => has_point = true,
                b',' => return Some((Self::number(digits, has_point), true)),
                _ => return None,
            }
            digits.push(letter);
        }
        Some((Self::number(digits, has_point), false))
    }

    fn number(digits: Vec<u8>, has_point: bool) -> Self {
        if has_point { Self::Number(digits) } else { Self::Whole(digits) }
    }
}

/// The words of a filter, with spaces between them. Parentheses are words of their own.
struct Words<'a>(&'a [u8]);

impl<'a> Iterator for Words<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<&'a [u8]> {
        let is_space = |letter: &u8| matches!(letter, b' ' | b'\t');
        let is_parenthesis = |letter: &u8| matches!(letter, b'(' | b')');
        let start = self.0.iter().position(|letter| !is_space(letter))?;
        let text = &self.0[start..];
        let length = if is_parenthesis(&text[0]) {
            1
        } else {
            text.iter().position(|letter| is_space(letter) || is_parenthesis(letter)).unwrap_or(text.len())
        };
        let (word, rest) = text.split_at(length);
        // The space behind a word belongs to it.
        self.0 =
            rest.strip_prefix(b" ").or(rest.strip_prefix(b"\t")).filter(|_| !is_parenthesis(&word[0])).unwrap_or(rest);
        Some(word)
    }
}

/// What waits until the next comparison is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Waiting {
    Operation(u16),
    Open,
    Close,
}

impl Waiting {
    fn of(word: &[u8]) -> Option<Self> {
        Some(match word {
            b"&" => Self::Operation(operation::AND),
            b"|" => Self::Operation(operation::OR),
            b"!" => Self::Operation(operation::NOT),
            b"(" => Self::Open,
            b")" => Self::Close,
            _ => return None,
        })
    }
}

impl Filter {
    /// Makes a filter of a text, or nothing if that has no comparison.
    ///
    /// What cannot be understood is left out.
    pub fn compile(text: &str) -> Option<Self> {
        // The original ends at a zero.
        let text = text.as_bytes().split(|&letter| letter == 0).next().unwrap_or_default();
        let (mut code, mut waiting) = (Code::default(), Vec::new());
        let mut words = Words(text);
        while let Some(word) = words.next() {
            if let Some(next) = Waiting::of(word) {
                waiting.push(next);
            } else if let Some((Literal::Text(_), _)) = Literal::read(word)
                && let Some(comparison) = words.next()
            {
                let is_understood = match words.next() {
                    None => true,
                    Some(value) => {
                        let Some(comparison) = Comparison::of(comparison) else { continue };
                        push_comparison(&mut code, word, comparison, value, words.0)
                    }
                };
                if is_understood {
                    flush(&mut waiting, &mut code);
                }
            }
        }
        flush(&mut waiting, &mut code);
        (!code.bytes().is_empty()).then(|| Self { code: code.into_bytes() })
    }
}

/// Adds a comparison, and says whether all of it was understood. `rest` is what comes behind it.
fn push_comparison(code: &mut Code, property: &[u8], comparison: Comparison, value: &[u8], rest: &[u8]) -> bool {
    code.push_text(property);
    let value = Literal::read(value);
    let is_understood = value.is_some_and(|(value, has_more)| {
        code.push_literal(&value);
        if comparison != Comparison::Within {
            return true;
        }
        // The other end of the range.
        let end = Literal::read(rest).map(|(end, _)| end).filter(|_| has_more);
        let end = end.filter(|end| std::mem::discriminant(end) == std::mem::discriminant(&value));
        end.as_ref().map(|end| code.push_literal(end)).is_some()
    });
    code.push_operation(comparison.operation());
    is_understood
}

/// Adds what waits, from the last one on: all negations and what is before them.
fn flush(waiting: &mut Vec<Waiting>, code: &mut Code) {
    while let Some(next) = waiting.pop() {
        if let Waiting::Operation(operation) = next {
            code.push_operation(operation);
        }
        if !matches!(next, Waiting::Operation(operation::NOT) | Waiting::Close) {
            return;
        }
    }
}
