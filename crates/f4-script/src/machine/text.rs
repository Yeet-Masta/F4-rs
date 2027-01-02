//! Turns values into text and back, as the C library of the original does it.

use f4_core::name::Name;

use super::{Machine, convert::DEEPEST};
use crate::{Surroundings, Value, class::Field, heap::Variable};

/// Longer text is cut off, but for text that already is some.
const LONGEST: usize = 1023;

impl Machine {
    /// What a cast to text gives.
    pub(super) fn text_of(&self, engine: &impl Surroundings, value: &Variable) -> String {
        match value {
            Variable::Text(text) => shortened(text, LONGEST),
            value => self.quoted_text_of(engine, value, DEEPEST),
        }
    }

    /// What the log says about a variable.
    pub(super) fn logged_text_of(&self, engine: &impl Surroundings, value: &Variable) -> String {
        self.quoted_text_of(engine, value, DEEPEST)
    }

    /// As [`text_of`](Self::text_of), but with quotes around text, as it is in an array or a struct. A struct that has
    /// itself ends in dots after some `depth`. The original never ends there, and crashes.
    fn quoted_text_of(&self, engine: &impl Surroundings, value: &Variable, depth: u32) -> String {
        let Some(depth) = depth.checked_sub(1) else { return "...".into() };
        match value {
            Variable::None | Variable::Object(_, None) | Variable::Struct(_, None) | Variable::Any(None) => {
                "None".into()
            }
            &Variable::Object(_, Some(object)) => {
                let Some(object) = self.heap.objects.get(object) else { return "None".into() };
                let text = format!("[{} <{}>]", self.classes.class(object.class).name, engine.describe(object.handle));
                shortened(&text, LONGEST)
            }
            Variable::Text(text) => format!("\"{}\"", shortened(text, LONGEST - 2)),
            Variable::Integer(number) => number.to_string(),
            &Variable::Number(number) => text_of_number(number),
            Variable::Bool(true) => "True".into(),
            Variable::Bool(false) => "False".into(),
            Variable::Any(Some(value)) => self.quoted_text_of(engine, value, depth),
            &Variable::Struct(id, Some(record)) => {
                let values = self.heap.records.get(record).map_or(&[][..], Vec::as_slice);
                let members = self.classes.structure(id).members.iter().zip(values);
                let text = |(member, value): (&Field, &Variable)| {
                    (Some(member.name), self.quoted_text_of(engine, value, depth))
                };
                listed(members.map(text))
            }
            &Variable::Array(_, array) => {
                let array = array.and_then(|array| self.heap.arrays.get(array));
                let items = array.map_or(&[][..], |array| &array.items);
                listed(items.iter().map(|item| (None, self.quoted_text_of(engine, item, depth))))
            }
        }
    }
}

/// What the log says about a value from outside.
pub(super) fn logged_text_of_value(engine: &impl Surroundings, value: &Value) -> String {
    match value {
        Value::None => "None".into(),
        Value::Object { handle, class } => format!("[{class} <{}>]", engine.describe(Some(*handle))),
        Value::Text(text) => format!("\"{}\"", shortened(text, LONGEST - 2)),
        Value::Integer(number) => number.to_string(),
        &Value::Number(number) => text_of_number(number),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Struct { members, .. } => {
            listed(members.iter().map(|(name, value)| (Some(*name), logged_text_of_value(engine, value))))
        }
        Value::List(values) => listed(values.iter().map(|value| (None, logged_text_of_value(engine, value)))),
    }
}

/// The start of a text.
fn shortened(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

/// Values in brackets, with their names if they have some. What is too much becomes three dots.
fn listed(items: impl ExactSizeIterator<Item = (Option<Name>, String)>) -> String {
    /// What the brackets and the dots need, so that there is always room for them.
    const RESERVED: usize = 5;
    const SEPARATOR: &str = ", ";

    let mut room = LONGEST - RESERVED;
    let mut text = String::from("[");
    let last = items.len().saturating_sub(1);
    for (index, (name, value)) in items.enumerate() {
        let separator = if index == 0 { "" } else { SEPARATOR };
        let item = name.map_or_else(|| value.clone(), |name| format!("{name} = {value}"));
        let needed = separator.len() + item.chars().count();
        let most = if index == last { room - 2 } else { room - SEPARATOR.len() - RESERVED };
        text += separator;
        if needed >= most {
            text += "...";
            break;
        }
        text += &item;
        room -= needed;
    }
    text + "]"
}

/// A number with six digits after the point.
///
/// The C library of the original knows 17 digits of a number, and has zeros behind them. It rounds halves up, and has
/// names of its own for what is no number.
fn text_of_number(number: f32) -> String {
    const DIGITS_AFTER_POINT: i32 = 6;

    let sign = if number.is_sign_negative() { "-" } else { "" };
    if number.is_infinite() {
        return format!("{sign}1.#INF00");
    }
    if number.is_nan() {
        // The sign is that of the one that processors make of a division of 0 by 0.
        return if sign.is_empty() { "1.#QNAN0".into() } else { "-1.#IND00".into() };
    }
    let scientific = format!("{:.16e}", f64::from(number.abs()));
    let (digits, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let digits: Vec<u8> = digits.bytes().filter(u8::is_ascii_digit).map(|digit| digit - b'0').collect();
    let exponent: i32 = exponent.parse().unwrap_or(0);

    // All digits up to the last one that counts, as one whole number. It has at most 39 + 6 of them, but only those of
    // the 17 are not 0.
    let mut wanted = vec![0; usize::try_from(-exponent).unwrap_or(0)];
    wanted.extend(digits);
    let count = (exponent.max(0) + 1 + DIGITS_AFTER_POINT) as usize;
    wanted.resize(wanted.len().max(count + 1), 0);
    let mut carry = wanted[count] >= 5;
    wanted.truncate(count);
    for digit in wanted.iter_mut().rev() {
        if !carry {
            break;
        }
        carry = *digit == 9;
        *digit = if carry { 0 } else { *digit + 1 };
    }
    if carry {
        wanted.insert(0, 1);
    }
    let text: String = wanted.iter().map(|&digit| char::from(b'0' + digit)).collect();
    let (whole, rest) = text.split_at(text.len() - DIGITS_AFTER_POINT as usize);
    format!("{sign}{whole}.{rest}")
}

/// Text without the spaces in front, and whether a minus was there, which is taken away as well.
fn signed(text: &str) -> (bool, &str) {
    let text = text.trim_start_matches([' ', '\t', '\n', '\x0b', '\x0c', '\r']);
    match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    }
}

/// How many digits a text begins with.
fn digits(text: &str) -> usize {
    text.bytes().take_while(u8::is_ascii_digit).count()
}

/// The whole number that a text begins with, or 0.
///
/// It is read with 64 bits, where the highest and the lowest are the limit. Then the upper half is lost.
pub(super) fn whole_number(text: &str) -> i32 {
    let (is_negative, text) = signed(text);
    let digits = text[..digits(text)].bytes().map(|digit| i64::from(digit - b'0'));
    // Numbers below 0 go one further than those above.
    let number = if is_negative {
        digits.fold(0_i64, |number, digit| number.saturating_mul(10).saturating_sub(digit))
    } else {
        digits.fold(0_i64, |number, digit| number.saturating_mul(10).saturating_add(digit))
    };
    number as i32
}

/// The number that a text begins with, or 0. Powers of ten can come after `e` or `d`.
pub(super) fn number(text: &str) -> f32 {
    let (is_negative, text) = signed(text);
    let whole = digits(text);
    let mut end = whole;
    if let Some(rest) = text[whole..].strip_prefix('.') {
        end += 1 + digits(rest);
    }
    if !text[..end].bytes().any(|letter| letter.is_ascii_digit()) {
        return 0.0;
    }
    let power = text[end..].strip_prefix(['e', 'E', 'd', 'D']).and_then(|power| {
        let unsigned = power.strip_prefix(['-', '+']).unwrap_or(power);
        let length = power.len() - unsigned.len() + digits(unsigned);
        (digits(unsigned) > 0).then(|| &power[..length])
    });
    // This is a number in Rust too, so there is always one.
    let number: f64 = format!("{}e{}", &text[..end], power.unwrap_or("0")).parse().unwrap_or_default();
    (if is_negative { -number } else { number }) as f32
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;

    use super::{listed, number, text_of_number, whole_number};

    /// Known output of Microsoft's library up to Visual Studio 2013, which the game has. The stand-in that tests against
    /// the executable use is that of Linux, and differs in all but the first few.
    #[test]
    fn numbers_are_written_like_the_old_library() {
        let cases = [
            (0.0, "0.000000"),
            (1.0, "1.000000"),
            (-12.75, "-12.750000"),
            (0.1, "0.100000"),
            (9.999_999_9, "10.000000"),
            (0.000_000_4, "0.000000"),
            (0.000_000_6, "0.000001"),
            (-0.0, "-0.000000"),
            // Exactly in the middle.
            (0.007_812_5, "0.007813"),
            // 100000002004087734272.
            (1e20, "100000002004087730000.000000"),
            (f32::MAX, "340282346638528860000000000000000000000.000000"),
            (f32::INFINITY, "1.#INF00"),
            (f32::NEG_INFINITY, "-1.#INF00"),
            (f32::from_bits(0xffc0_0000), "-1.#IND00"),
        ];
        for (number, text) in cases {
            assert_eq!(text_of_number(number), text);
        }
    }

    #[test]
    fn whole_numbers_end_where_digits_do() {
        let cases = [
            ("42", 42),
            (" \t-7 rest", -7),
            ("+5", 5),
            ("- 5", 0),
            ("3.9", 3),
            ("1e3", 1),
            ("0x10", 0),
            ("", 0),
            ("None", 0),
            ("2147483648", i32::MIN),
            ("4294967297", 1),
            ("99999999999999999999", -1),
            ("-99999999999999999999", 0),
        ];
        for (text, expected) in cases {
            assert_eq!(whole_number(text), expected, "{text:?}");
        }
    }

    #[test]
    fn numbers_end_where_they_make_no_sense() {
        let cases = [
            ("1.5", 1.5),
            ("  -2.25x", -2.25),
            (".5", 0.5),
            ("5.", 5.0),
            (".", 0.0),
            ("-", 0.0),
            ("1e3", 1000.0),
            ("1d3", 1000.0),
            ("1e", 1.0),
            ("1e+", 1.0),
            ("2E-2z", 0.02),
            ("inf", 0.0),
            ("nan", 0.0),
            ("0x10", 0.0),
            ("1e99", f32::INFINITY),
        ];
        for (text, expected) in cases {
            assert_eq!(number(text), expected, "{text:?}");
        }
    }

    #[test]
    fn long_lists_end_in_dots() {
        assert_eq!(listed(std::iter::empty()), "[]");
        let named = [(Some(Name::new("a")), "1".to_owned()), (Some(Name::new("b")), "True".to_owned())];
        assert_eq!(listed(named.into_iter()), "[a = 1, b = True]");
        let text = listed(vec![(None, "12345678".to_owned()); 128].into_iter());
        // 101 items of 10 letters, as the next one would leave too little room for the dots.
        assert_eq!(text.len(), 1 + 8 + 100 * 10 + 2 + 3 + 1);
        assert!(text.ends_with("12345678, ...]"), "{text}");
    }
}
