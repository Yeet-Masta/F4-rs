//! Writing JSON in the two ways that the original has.

use std::fmt::Write as _;

use serde_json::{Map, Number, Value};

/// A list that would be as long as this has a line for each value.
const WIDEST_LIST: usize = 74;
const INDENT: &str = "   ";

/// Writes `value` into one line without spaces, with a line break at the end.
///
/// The original cuts off a text at a zero character, but not a name.
pub fn to_line(value: &Value) -> String {
    let mut text = String::new();
    write_short(&mut text, value);
    text.push('\n');
    text
}

/// Writes `value` with a line for each member, for people to read, with a line break at the end.
///
/// The original cuts off a name at a zero character, but not a text.
pub fn to_pages(value: &Value) -> String {
    let mut text = String::new();
    write_indented(&mut text, value, 0);
    text.push('\n');
    text
}

fn write_short(text: &mut String, value: &Value) {
    match value {
        Value::String(string) => write_quoted(text, until_zero(string)),
        Value::Array(values) => {
            text.push('[');
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    text.push(',');
                }
                write_short(text, value);
            }
            text.push(']');
        }
        Value::Object(members) => {
            text.push('{');
            for (index, (name, value)) in by_name(members).into_iter().enumerate() {
                if index > 0 {
                    text.push(',');
                }
                write_quoted(text, name);
                text.push(':');
                write_short(text, value);
            }
            text.push('}');
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => write_simple(text, value),
    }
}

fn write_indented(text: &mut String, value: &Value, depth: usize) {
    match value {
        Value::Array(values) if values.is_empty() => text.push_str("[]"),
        Value::Array(values) => match in_one_line(values) {
            Some(line) => text.push_str(&line),
            None => write_list(text, values, depth),
        },
        Value::Object(members) if members.is_empty() => text.push_str("{}"),
        Value::Object(members) => write_members(text, members, depth),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => write_simple(text, value),
    }
}

/// All members, sorted by their names as in the original. `serde_json` has them in the order in which they came if any
/// crate of the program asks it to.
fn by_name(members: &Map<String, Value>) -> Vec<(&String, &Value)> {
    let mut members: Vec<_> = members.iter().collect();
    members.sort_unstable_by_key(|&(name, _)| name);
    members
}

fn write_members(text: &mut String, members: &Map<String, Value>, depth: usize) {
    text.push('{');
    for (index, (name, value)) in by_name(members).into_iter().enumerate() {
        if index > 0 {
            text.push(',');
        }
        start_line(text, depth + 1);
        write_quoted(text, until_zero(name));
        text.push_str(" : ");
        write_indented(text, value, depth + 1);
    }
    start_line(text, depth);
    text.push('}');
}

fn write_list(text: &mut String, values: &[Value], depth: usize) {
    text.push('[');
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            text.push(',');
        }
        start_line(text, depth + 1);
        write_indented(text, value, depth + 1);
    }
    start_line(text, depth);
    text.push(']');
}

/// The list in one line, if it is short enough and has nothing with values of its own.
fn in_one_line(values: &[Value]) -> Option<String> {
    /// The least that a value needs: one letter, a comma and a space.
    const LEAST: usize = 3;

    let has_values = |value: &Value| match value {
        Value::Array(values) => !values.is_empty(),
        Value::Object(members) => !members.is_empty(),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => false,
    };
    if values.len() * LEAST >= WIDEST_LIST || values.iter().any(has_values) {
        return None;
    }
    let mut line = String::from("[ ");
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            line.push_str(", ");
        }
        write_indented(&mut line, value, 0);
    }
    line.push_str(" ]");
    (line.len() < WIDEST_LIST).then_some(line)
}

fn start_line(text: &mut String, depth: usize) {
    text.push('\n');
    for _ in 0..depth {
        text.push_str(INDENT);
    }
}

/// Writes a value that has no others in it.
fn write_simple(text: &mut String, value: &Value) {
    match value {
        Value::Null => text.push_str("null"),
        Value::Bool(is_true) => text.push_str(if *is_true { "true" } else { "false" }),
        Value::Number(number) => write_number(text, number),
        Value::String(string) => write_quoted(text, string),
        Value::Array(_) | Value::Object(_) => {}
    }
}

fn write_number(text: &mut String, number: &Number) {
    match number.as_f64() {
        Some(real) if number.is_f64() => text.push_str(&general(real)),
        _ => {
            // Writing into a text cannot fail.
            let _ = write!(text, "{number}");
        }
    }
}

/// A number with 17 digits, as `%.17g` writes it in the original's C library: without zeros at the end, and very small or
/// large ones with an exponent of at least three digits.
fn general(number: f64) -> String {
    const DIGITS: i32 = 17;
    const SMALLEST_EXPONENT: i32 = -4;

    let scientific = format!("{number:.*e}", DIGITS as usize - 1);
    let Some((digits, exponent)) = scientific.split_once('e') else { return scientific };
    let exponent: i32 = exponent.parse().unwrap_or_default();
    if (SMALLEST_EXPONENT..DIGITS).contains(&exponent) {
        let decimals = usize::try_from(DIGITS - 1 - exponent).unwrap_or_default();
        return without_zeros(&format!("{number:.decimals$}")).to_owned();
    }
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{}e{sign}{:03}", without_zeros(digits), exponent.unsigned_abs())
}

/// Takes zeros away from the end of a fraction, and the point if nothing is left behind it.
fn without_zeros(number: &str) -> &str {
    if number.contains('.') { number.trim_end_matches('0').trim_end_matches('.') } else { number }
}

fn write_quoted(text: &mut String, string: &str) {
    text.push('"');
    for letter in string.chars() {
        match letter {
            '"' => text.push_str("\\\""),
            '\\' => text.push_str("\\\\"),
            '\u{8}' => text.push_str("\\b"),
            '\u{c}' => text.push_str("\\f"),
            '\n' => text.push_str("\\n"),
            '\r' => text.push_str("\\r"),
            '\t' => text.push_str("\\t"),
            '\0'..='\u{1f}' => {
                // Writing into a text cannot fail.
                let _ = write!(text, "\\u{:04X}", u32::from(letter));
            }
            _ => text.push(letter),
        }
    }
    text.push('"');
}

fn until_zero(string: &str) -> &str {
    string.split('\0').next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{general, to_line, to_pages};

    #[test]
    fn in_one_line() {
        let value = json!({ "b": [1, 2.5, null], "a": { "x\0y": "x\0y" }, "c": "\"\\/\n\u{1f}é" });
        assert_eq!(
            to_line(&value),
            "{\"a\":{\"x\\u0000y\":\"x\"},\"b\":[1,2.5,null],\"c\":\"\\\"\\\\/\\n\\u001Fé\"}\n"
        );
    }

    #[test]
    fn with_a_line_for_each_member() {
        let value = json!({ "b": [1, [], {}], "a": { "x\0y": "x\0y" }, "c": [[1]], "d": [], "e": {} });
        let text = r#"{
   "a" : {
      "x" : "x\u0000y"
   },
   "b" : [ 1, [], {} ],
   "c" : [
      [ 1 ]
   ],
   "d" : [],
   "e" : {}
}
"#;
        assert_eq!(to_pages(&value), text);
    }

    #[test]
    fn long_lists_have_lines() {
        // Brackets and spaces are 4, a comma and a space 2, and quotation marks 2.
        let list = |letters: usize| to_pages(&json!(["a".repeat(letters), 1]));
        assert_eq!(list(64).lines().count(), 1);
        assert_eq!(list(65).lines().count(), 4);
        let many = |count: usize| to_pages(&json!(vec![1; count])).lines().count();
        assert_eq!((many(23), many(24)), (1, 26));
    }

    #[test]
    fn numbers_have_17_digits() {
        let numbers = [1.0, 0.1, -0.0, 1e16, 1e17, 1.5e-5, 0.0001, 1e22, -123.456].map(general);
        let expected = [
            "1",
            "0.10000000000000001",
            "-0",
            "10000000000000000",
            "1e+017",
            "1.5e-005",
            "0.0001",
            "1e+022",
            "-123.456",
        ];
        assert_eq!(numbers, expected);
    }
}
