//! Numbers as one types them.

use f4_forms::FormId;

/// A whole number: digits, with a minus before them if need be. What is too large stays at the limits.
pub(super) fn whole(text: &str) -> Option<i32> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let is_number = !digits.is_empty() && digits.bytes().all(|digit| digit.is_ascii_digit());
    let limit = if digits.len() < text.len() { i32::MIN } else { i32::MAX };
    is_number.then(|| text.parse().unwrap_or(limit))
}

/// Any number, such as `-1.5`, `.5` or `5.`. What begins with a second point is ignored.
pub(super) fn number(text: &str) -> Option<f32> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let is_number = !matches!(text, "" | "-" | ".")
        && digits.bytes().all(|digit| digit.is_ascii_digit() || digit == b'.')
        && !digits.contains("..");
    let end = text.match_indices('.').nth(1).map_or(text.len(), |(second, _)| second);
    // In two steps, as the original does. Only `-.` is left that is no number.
    is_number.then(|| text[..end].parse::<f64>().unwrap_or_default() as f32)
}

/// The number of a form in hexadecimal digits, with or without `0x`. Zero is no form.
pub(super) fn form(text: &str) -> Option<FormId> {
    let text = text.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let (is_negative, digits) = match text.strip_prefix(['-', '+']) {
        Some(digits) => (text.starts_with('-'), digits),
        None => (false, text),
    };
    let digits = digits.strip_prefix("0x").or_else(|| digits.strip_prefix("0X")).unwrap_or(digits);
    if digits.is_empty() || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let number = u64::from_str_radix(digits, 16).unwrap_or(u64::MAX);
    // Only the last eight digits count.
    let id = if is_negative { number.wrapping_neg() } else { number } as u32;
    (id != 0).then_some(FormId(id))
}

#[cfg(test)]
mod tests {
    use super::{FormId, form, number, whole};

    #[test]
    fn whole_numbers_have_only_digits() {
        assert_eq!(["12", "-7", "007", "-0"].map(whole), [Some(12), Some(-7), Some(7), Some(0)]);
        assert_eq!(["2147483648", "-99999999999"].map(whole), [Some(i32::MAX), Some(i32::MIN)]);
        assert_eq!(["", "-", "1.0", "+1", "1a", "--1"].map(whole), [None; 6]);
    }

    #[test]
    fn numbers_may_have_too_many_points() {
        assert_eq!(["1.5", "-.5", "5.", "1.2.3"].map(number), [Some(1.5), Some(-0.5), Some(5.0), Some(1.2)]);
        assert_eq!(["-.", "", "-", ".", "1..2", "1e5"].map(number), [Some(0.0), None, None, None, None, None]);
    }

    #[test]
    fn forms_have_their_last_eight_digits() {
        assert_eq!(["f", "0x14", "ABC"].map(form), [0xf, 0x14, 0xabc].map(|id| Some(FormId(id))));
        assert_eq!(["100000014", "-1"].map(form), [0x14, u32::MAX].map(|id| Some(FormId(id))));
        assert_eq!(["", "0", "0x", "1g", "1.5"].map(form), [None; 5]);
    }
}
