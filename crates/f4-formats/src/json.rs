//! JSON as the game reads and writes it, which is not quite what the standard says.
//!
//! Materials, segments of meshes (`.ssf`), scales of bones (`.sclp`) and the shapes of faces and bodies may be JSON.
//! The original reads them with an old version of `JsonCpp`. Files of mods were only ever tried with that, so this takes what it
//! takes, and refuses what it refuses. What `serde_json` would refuse:
//!
//! - comments, `// …` and `/* … */`, though not everywhere: none between a name and its colon, and none in an
//!   empty list;
//! - anything in place of a comma in an object, if a comment stands before it;
//! - anything after the end of the first value;
//! - line breaks, tabs and other control characters within a text;
//! - numbers such as `007`, `1.`, `-.5`, `1e` and a lone `-`, which is 0, and numbers that are too large;
//! - up to 1,000 values in each other, and not only 128.
//!
//! Neither takes a comma behind the last value, a name without quotation marks, or a mark for the order of bytes at
//! the start. If a name comes twice, the last value counts.

use serde_json::{Map, Number};

use crate::{Error, Result};

pub use serde_json::Value;
pub use write::{to_line, to_pages};

mod write;

/// How many values can be in each other. The original ends the program at one more.
const DEEPEST: usize = 1000;

/// Reads the first value in `text`. What comes after it does not count.
///
/// Files are bytes, of which [`reader::text`](crate::reader::text) makes a text. Two things cannot be as in the original:
///
/// - A number that is too large for an `f64` is infinite there, and the largest `f64` here. [`to_f32`] makes infinity of
///   it too.
/// - The second half of a letter in two `\u` without its first half is `U+FFFD`, as a text cannot have it.
///
/// ```
/// let value = f4_formats::json::parse("{ \"Scale\": 01.5, // wider\n \"Name\": \"Arm\" }")?;
/// assert_eq!(value, serde_json::json!({ "Scale": 1.5, "Name": "Arm" }));
/// # Ok::<(), f4_formats::Error>(())
/// ```
///
/// # Errors
///
/// If the original does not read it either, or ends the program because of too many values in each other.
pub fn parse(text: &str) -> Result<Value> {
    Parser { text, position: 0 }.value(1)
}

/// A number as the original takes it where it wants one with a fraction: nothing is 0, and `true` is 1.
///
/// The result is `None` for a text, a list or an object, with which the original ends the program.
pub fn to_f32(value: &Value) -> Option<f32> {
    const TWO_TO_64: f32 = 18_446_744_073_709_551_616.0;

    match value {
        Value::Null => Some(0.0),
        Value::Bool(is_true) => Some(f32::from(u8::from(*is_true))),
        // Each kind directly, as a detour through `f64` would round twice.
        Value::Number(number) => match (number.as_i64(), number.as_u64()) {
            (Some(whole), _) => Some(whole as f32),
            // The original does round these twice, as it takes them for negative numbers first.
            (None, Some(whole)) => Some(whole.cast_signed() as f32 + TWO_TO_64),
            (None, None) => number.as_f64().map(|real| real as f32),
        },
        Value::String(_) | Value::Array(_) | Value::Object(_) => None,
    }
}

/// A number as the original takes it where it wants a whole one: nothing is 0, `true` is 1, and a fraction is cut off.
///
/// The result is `None` for what does not fit into `T`, and for a text, a list or an object. The original ends the program
/// with all of these. It uses this for `i32` and `u32`.
pub fn to_whole<T: TryFrom<i64>>(value: &Value) -> Option<T> {
    let whole = match value {
        Value::Null => 0,
        Value::Bool(is_true) => i64::from(*is_true),
        Value::Number(number) => number.as_i64().or_else(|| {
            let real = number.as_f64()?;
            // It looks at the range before it cuts off the fraction, so -0.5 is too small for a `u32`.
            T::try_from(real.floor() as i64).and(T::try_from(real.ceil() as i64)).is_ok().then_some(real as i64)
        })?,
        Value::String(_) | Value::Array(_) | Value::Object(_) => return None,
    };
    T::try_from(whole).ok()
}

/// Whether something is true for the original: nothing and 0 are not, all other numbers are.
///
/// The result is `None` for a text, a list or an object, with which the original ends the program.
pub fn to_bool(value: &Value) -> Option<bool> {
    match value {
        Value::Null => Some(false),
        Value::Bool(is_true) => Some(*is_true),
        Value::Number(number) => number.as_f64().map(|number| number != 0.0),
        Value::String(_) | Value::Array(_) | Value::Object(_) => None,
    }
}

/// What is left of a text that is being read.
struct Parser<'a> {
    text: &'a str,
    /// The next byte. It is always the start of a letter.
    position: usize,
}

impl Parser<'_> {
    /// Reads a value, with comments before it. `depth` counts it and those that it is in.
    fn value(&mut self, depth: usize) -> Result<Value> {
        if depth > DEEPEST {
            return Err(self.wrong("too many values in each other"));
        }
        self.skip_comments();
        match self.peek() {
            Some(b'{') => self.object(depth),
            Some(b'[') => self.list(depth),
            Some(b'"') => self.string().map(Value::String),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(b't') => self.word("true", Value::Bool(true)),
            Some(b'f') => self.word("false", Value::Bool(false)),
            Some(b'n') => self.word("null", Value::Null),
            _ => Err(self.wrong("a value is missing")),
        }
    }

    fn object(&mut self, depth: usize) -> Result<Value> {
        self.position += 1;
        let mut members = Map::new();
        // The original only looks whether it has no name yet, so a comma may be the last thing after the name "".
        let mut may_end = true;
        loop {
            self.skip_comments();
            if may_end && self.take(b'}') {
                return Ok(Value::Object(members));
            }
            if self.peek() != Some(b'"') {
                return Err(self.wrong("a name in quotation marks is missing"));
            }
            let name = self.string()?;
            may_end = name.is_empty();
            self.skip_spaces();
            if !self.take(b':') {
                return Err(self.wrong("':' is missing after a name"));
            }
            let value = self.value(depth + 1)?;
            members.insert(name, value);
            let has_comment = self.skip_comments();
            if self.take(b'}') {
                return Ok(Value::Object(members));
            }
            if has_comment {
                // Here the original does not look whether it is a comma.
                self.skip_sign()?;
            } else if !self.take(b',') {
                return Err(self.wrong("',' or '}' is missing"));
            }
        }
    }

    fn list(&mut self, depth: usize) -> Result<Value> {
        self.position += 1;
        let mut values = Vec::new();
        self.skip_spaces();
        if self.take(b']') {
            return Ok(Value::Array(values));
        }
        loop {
            values.push(self.value(depth + 1)?);
            self.skip_comments();
            if self.take(b']') {
                return Ok(Value::Array(values));
            }
            if !self.take(b',') {
                return Err(self.wrong("',' or ']' is missing"));
            }
        }
    }

    fn word(&mut self, word: &str, value: Value) -> Result<Value> {
        if !self.rest().starts_with(word) {
            return Err(self.wrong("a value is missing"));
        }
        self.position += word.len();
        Ok(value)
    }

    fn number(&mut self) -> Result<Value> {
        let start = self.position;
        self.skip_number();
        let number = &self.text[start..self.position];

        if number == "-" {
            return Ok(Value::from(0));
        }
        if let Ok(whole) = number.parse::<i64>() {
            return Ok(Value::from(whole));
        }
        if let Ok(whole) = number.parse::<u64>() {
            return Ok(Value::from(whole));
        }
        // An exponent without digits does not count.
        let real = number.trim_end_matches(['e', 'E', '+', '-']).parse::<f64>();
        let real = real.ok().and_then(|real| Number::from_f64(real.clamp(f64::MIN, f64::MAX)));
        real.map(Value::Number).ok_or_else(|| self.wrong(format!("{number} is not a number")))
    }

    /// Reads a text in quotation marks.
    fn string(&mut self) -> Result<String> {
        self.position += 1;
        let mut string = String::new();
        loop {
            let Some(length) = self.rest().find(['"', '\\']) else {
                self.position = self.text.len();
                return Err(self.wrong("a text does not end"));
            };
            string.push_str(&self.rest()[..length]);
            self.position += length;
            if self.take(b'"') {
                return Ok(string);
            }
            string.push(self.escaped()?);
        }
    }

    /// Reads a letter that is written with a `\`.
    fn escaped(&mut self) -> Result<char> {
        self.position += 1;
        let letter = match self.peek() {
            Some(letter @ (b'"' | b'/' | b'\\')) => char::from(letter),
            Some(b'b') => '\u{8}',
            Some(b'f') => '\u{c}',
            Some(b'n') => '\n',
            Some(b'r') => '\r',
            Some(b't') => '\t',
            Some(b'u') => return self.numbered(),
            _ => return Err(self.wrong("no such letter after '\\'")),
        };
        self.position += 1;
        Ok(letter)
    }

    /// Reads a letter that is written as `\u` with its number, or as two of them if the number is too large for one.
    fn numbered(&mut self) -> Result<char> {
        const FIRST_HALVES: std::ops::RangeInclusive<u32> = 0xd800..=0xdbff;
        const HALF: u32 = 0x3ff;

        let number = self.half()?;
        if !FIRST_HALVES.contains(&number) {
            return Ok(char::from_u32(number).unwrap_or(char::REPLACEMENT_CHARACTER));
        }
        if !self.take(b'\\') || self.peek() != Some(b'u') {
            return Err(self.wrong("the second half of a letter is missing"));
        }
        // Any number will do for the second half.
        let number = 0x1_0000 + ((number & HALF) << 10) + (self.half()? & HALF);
        Ok(char::from_u32(number).unwrap_or(char::REPLACEMENT_CHARACTER))
    }

    /// Reads `u` and the four digits after it.
    fn half(&mut self) -> Result<u32> {
        self.position += 1;
        let digits = self.rest().get(..4).filter(|digits| digits.bytes().all(|digit| digit.is_ascii_hexdigit()));
        let number = digits.and_then(|digits| u32::from_str_radix(digits, 16).ok());
        let number = number.ok_or_else(|| self.wrong("four digits are missing after '\\u'"))?;
        self.position += 4;
        Ok(number)
    }

    /// Skips spaces, line breaks and comments, and says whether there was a comment. One without an end is not skipped.
    fn skip_comments(&mut self) -> bool {
        let mut has_comment = false;
        loop {
            self.skip_spaces();
            let rest = self.rest();
            let length = if rest.starts_with("//") {
                Some(rest.find(['\n', '\r']).unwrap_or(rest.len()))
            } else {
                rest.strip_prefix("/*").and_then(|comment| Some("/*".len() + comment.find("*/")? + "*/".len()))
            };
            let Some(length) = length else { return has_comment };
            self.position += length;
            has_comment = true;
        }
    }

    /// Skips a text, a number, a word or any other sign, whether it makes sense or not.
    fn skip_sign(&mut self) -> Result<()> {
        match self.peek() {
            Some(b'"') => return self.skip_string(),
            Some(b'-' | b'0'..=b'9') => {
                self.skip_number();
                return Ok(());
            }
            _ => {}
        }
        let rest = self.rest();
        let word = ["true", "false", "null"].into_iter().find(|word| rest.starts_with(word));
        // With a slash goes the letter that makes it no comment.
        let length = word.map_or(if rest.starts_with('/') { 2 } else { 1 }, str::len);
        if !rest.get(..length).is_some_and(|sign| sign.is_ascii() && sign != "/*") {
            return Err(self.wrong("a name in quotation marks is missing"));
        }
        self.position += length;
        Ok(())
    }

    fn skip_string(&mut self) -> Result<()> {
        let mut bytes = self.rest().bytes().enumerate().skip(1);
        while let Some((index, byte)) = bytes.next() {
            match byte {
                b'"' => {
                    self.position += index + 1;
                    return Ok(());
                }
                b'\\' => _ = bytes.next(),
                _ => {}
            }
        }
        Err(self.wrong("a text does not end"))
    }

    /// Skips digits, perhaps a point with more of them, and perhaps an exponent. Each part may have no digits at all.
    fn skip_number(&mut self) {
        self.take(b'-');
        self.skip_digits();
        if self.take(b'.') {
            self.skip_digits();
        }
        if self.take(b'e') || self.take(b'E') {
            let _ = self.take(b'+') || self.take(b'-');
            self.skip_digits();
        }
    }

    fn skip_spaces(&mut self) {
        self.skip_while(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'));
    }

    fn skip_digits(&mut self) {
        self.skip_while(|byte| byte.is_ascii_digit());
    }

    fn skip_while(&mut self, skips: impl Fn(u8) -> bool) {
        self.position += self.rest().bytes().take_while(|&byte| skips(byte)).count();
    }

    /// Goes on by one byte if it is `wanted`, and says whether it was.
    fn take(&mut self, wanted: u8) -> bool {
        let is_there = self.peek() == Some(wanted);
        self.position += usize::from(is_there);
        is_there
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.position).copied()
    }

    fn rest(&self) -> &str {
        &self.text[self.position..]
    }

    fn wrong(&self, problem: impl Into<String>) -> Error {
        Error::Invalid { position: self.position, problem: problem.into() }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{parse, to_bool, to_f32, to_whole};

    /// What must be refused at `position`.
    fn refused_at(text: &str) -> usize {
        match parse(text) {
            Err(crate::Error::Invalid { position, .. }) => position,
            other => panic!("{text}: {other:?}"),
        }
    }

    #[test]
    fn takes_what_the_standard_does_not() {
        let text =
            "// a\n{ /* b */ \"a\" : // c\r [01, -, -.5, 1., 1e, 2e+, -0], \"b\": \"x\ny\\/\" /**/, \"a\": null } }";
        assert_eq!(parse(text).unwrap(), json!({ "a": null, "b": "x\ny/" }));
        assert_eq!(parse("[01, -, -.5, 1., 1e, 2e+, -0] x").unwrap(), json!([1, 0, -0.5, 1.0, 1.0, 2.0, 0]));
        assert_eq!(parse("{\"\": 1,}").unwrap(), json!({ "": 1 }));
        for sign in [",", ";", "]", "-1.5e", "\"\\x\\\"\"", "true", "t", "/;"] {
            let text = format!("{{ \"a\": 1 /**/ {sign} \"b\": 2 }}");
            assert_eq!(parse(&text).unwrap(), json!({ "a": 1, "b": 2 }), "{text}");
        }
    }

    #[test]
    fn refuses_what_the_original_refuses() {
        assert_eq!(refused_at("{\"a\": 1,}"), 8);
        assert_eq!(refused_at("[1,]"), 3);
        assert_eq!(refused_at("[ /* nothing */ ]"), 16);
        assert_eq!(refused_at("{\"a\" /* colon */ : 1}"), 5);
        assert_eq!(refused_at("\u{feff}{}"), 0);
        assert_eq!(refused_at("/* a"), 0);
        assert_eq!(refused_at("\"a"), 2);
        for text in [
            "",
            "{a: 1}",
            "[-.]",
            "[+1]",
            "\"\\x\"",
            "\"\\u12g4\"",
            "\"\\ud800\"",
            "\"\\u12é\"",
            "TRUE",
            "{\"a\":1/**/\"b\":2}",
            "{\"\":1/**//*}",
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn letters_can_have_two_numbers() {
        assert_eq!(parse(r#""\u00e9\ud83d\ude00""#).unwrap(), json!("é😀"));
        // The original makes bytes of a lone second half that are no text.
        assert_eq!(parse(r#""\ude00""#).unwrap(), json!("\u{fffd}"));
    }

    #[test]
    fn numbers_at_the_limits() {
        let numbers = "[9223372036854775807, -9223372036854775808, 18446744073709551615, 18446744073709551616, 1e999]";
        assert_eq!(
            parse(numbers).unwrap(),
            json!([i64::MAX, i64::MIN, u64::MAX, 18_446_744_073_709_551_616.0, f64::MAX])
        );
        assert_eq!(to_f32(&parse("-1e999").unwrap()), Some(f32::NEG_INFINITY));
    }

    #[test]
    fn has_a_limit_for_depth() {
        let nested = |depth| format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        assert!(parse(&nested(1000)).is_ok());
        assert!(parse(&nested(1001)).is_err());
    }

    #[test]
    fn other_kinds_count_as_numbers() {
        assert_eq!([json!(null), json!(true), json!(3)].map(|value| to_f32(&value)), [Some(0.0), Some(1.0), Some(3.0)]);
        // Through an `f64`, this would be rounded to an even number first and then down.
        assert_eq!(to_f32(&json!(0x0020_0000_2000_0001_i64)), Some(9_007_200_328_482_816.0));
        assert_eq!([json!(null), json!(true), json!(-3.9)].map(|value| to_whole(&value)), [Some(0), Some(1), Some(-3)]);
        assert_eq!(to_whole(&json!(4_294_967_295.0)), Some(u32::MAX));
        for too_far in [json!(-1), json!(-0.5), json!(4_294_967_296_u64), json!(4_294_967_295.5), json!(1e300)] {
            assert_eq!(to_whole::<u32>(&too_far), None, "{too_far}");
        }
        assert_eq!(
            [json!(null), json!(0.0), json!(-2)].map(|value| to_bool(&value)),
            [Some(false), Some(false), Some(true)]
        );
        let text = Value::from("1");
        assert_eq!((to_f32(&text), to_whole::<i32>(&text), to_bool(&text)), (None, None, None));
    }
}
