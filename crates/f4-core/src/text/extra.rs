//! Parts of texts, and numbers in them, that nothing in the game needs, but plugins may.
//!
//! Places and lengths are in bytes. What would cut a letter in two gives nothing, unlike in the original.

use std::str::FromStr;

use glam::{Vec3, Vec4};

/// The text from one place to another. Empty if there are no such places.
pub fn between(text: &str, start: usize, end: usize) -> &str {
    text.get(start..end).unwrap_or_default()
}

/// So many bytes of a text from a place on, or all that are left.
pub fn middle(text: &str, start: usize, length: usize) -> &str {
    between(text, start, start.saturating_add(length).min(text.len()))
}

/// The first bytes of a text, or all.
pub fn left(text: &str, length: usize) -> &str {
    middle(text, 0, length)
}

/// The last bytes of a text, or all.
pub fn right(text: &str, length: usize) -> &str {
    between(text, text.len().saturating_sub(length), text.len())
}

/// Whether another text is in a text, whatever the case of letters. Nothing is in an empty one.
pub fn contains_in_any_case(text: &str, part: &str) -> bool {
    let (text, part) = (text.as_bytes(), part.as_bytes());
    (0..text.len())
        .any(|start| text.get(start..start + part.len()).is_some_and(|piece| piece.eq_ignore_ascii_case(part)))
}

/// What the original calls yes and no.
pub fn of_bool(value: bool) -> &'static str {
    if value { "TRUE" } else { "FALSE" }
}

/// The number that a text starts with. What follows it does not count. A text without any number is 0 if it has a 0 or a
/// minus somewhere, as the original does not look closer.
pub fn leading_number(text: &str) -> Option<f32> {
    let start = text.trim_ascii_start();
    // The longest start that is a number. Words such as `inf` are not looked for.
    let end = start.bytes().take_while(|byte| matches!(byte, b'0'..=b'9' | b'+' | b'-' | b'.' | b'e' | b'E')).count();
    let number = (1..=end).rev().find_map(|end| f64::from_str(&start[..end]).ok()).map(|number| number as f32);
    number.or_else(|| text.contains(['-', '0']).then_some(0.0))
}

/// The words of a text that has numbers, such as `(1, 2, 3)`.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split([' ', '\t', '(', ',', ')']).filter(|word| !word.is_empty())
}

/// The first three numbers of a text, such as `(1, 2, 3)`.
pub fn point(text: &str) -> Option<Vec3> {
    let mut numbers = words(text).map(leading_number);
    Some(Vec3::new(numbers.next()??, numbers.next()??, numbers.next()??))
}

/// The color in a text such as `#RGB(1, 0.5, 0)`. Each part has to be from 0 to 1.
pub fn color(text: &str) -> Option<Vec3> {
    color_parts("#RGB", text).map(Vec3::from_array)
}

/// The same with how solid it is, such as `#RGBA(1, 0.5, 0, 1)`.
pub fn clear_color(text: &str) -> Option<Vec4> {
    color_parts("#RGBA", text).map(Vec4::from_array)
}

fn color_parts<const COUNT: usize>(tag: &str, text: &str) -> Option<[f32; COUNT]> {
    let mut words = words(text);
    words.next().filter(|word| *word == tag)?;
    let mut parts = [0.0; COUNT];
    for part in &mut parts {
        *part = words.next().and_then(leading_number).filter(|part| (0.0..=1.0).contains(part))?;
    }
    Some(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_have_parts() {
        assert_eq!([left("Dogmeat", 3), right("Dogmeat", 4), middle("Dogmeat", 3, 2)], ["Dog", "meat", "me"]);
        assert_eq!([left("Dog", 9), right("Dog", 9), middle("Dog", 1, usize::MAX)], ["Dog", "Dog", "og"]);
        assert_eq!([between("Dog", 2, 1), between("Dog", 1, 4), left("é", 1)], [""; 3]);
        assert!(contains_in_any_case("Dogmeat", "MEAT") && contains_in_any_case("Dog", ""));
        assert!(!contains_in_any_case("", "") && !contains_in_any_case("Dog", "Dogmeat"));
    }

    #[test]
    fn texts_have_numbers() {
        assert_eq!([leading_number(" 7x"), leading_number("x"), leading_number("x-")], [Some(7.0), None, Some(0.0)]);
        assert_eq!(point(" (1.5,-2\t3e1)x"), Some(Vec3::new(1.5, -2.0, 30.0)));
        assert_eq!([point("1 2"), point("1 two 3")], [None; 2]);
        assert_eq!(color("#RGB(1, 0.5, 0)"), Some(Vec3::new(1.0, 0.5, 0.0)));
        assert_eq!([color("#RGBA(1, 0.5, 0)"), color("#RGB(1, 2, 0)")], [None; 2]);
        assert_eq!(clear_color("#RGBA 1 1 1 0.25"), Some(Vec4::new(1.0, 1.0, 1.0, 0.25)));
    }
}
