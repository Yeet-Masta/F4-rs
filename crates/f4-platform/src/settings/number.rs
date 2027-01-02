//! Numbers in files with settings, as the game reads and writes them.

/// The whole number at the start of a text: 0 if there is none. What is too large loses its highest bits.
///
/// After `0x`, `0o` and `0b`, in lower case, the number has the base 16, 8 or 2.
pub fn integer(text: &str) -> i32 {
    let text = text.trim_start_matches(|letter| letter <= ' ');
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    let bases = [("0x", 16), ("0o", 8), ("0b", 2)];
    let (digits, base) =
        bases.iter().find_map(|&(start, base)| Some((digits.strip_prefix(start)?, base))).unwrap_or((digits, 10));
    let size = digits
        .chars()
        .map_while(|letter| letter.to_digit(base))
        .fold(0_u32, |number, digit| number.wrapping_mul(base).wrapping_add(digit));
    let number = size.cast_signed();
    if text.starts_with('-') { number.wrapping_neg() } else { number }
}

/// The number at the start of a text, if there is one.
pub fn float(text: &str) -> Option<f32> {
    decimal(text)?.parse().ok()
}

/// The number at the start of a text that the player has typed, or 0. Unlike one in a file, it is rounded twice: first
/// to 64 bits.
pub fn typed_float(text: &str) -> f32 {
    decimal(text).and_then(|number| number.parse::<f64>().ok()).unwrap_or_default() as f32
}

/// The whole number at the start of a text that the player has typed, or 0. What is too large becomes the largest one.
pub fn typed_integer(text: &str) -> i32 {
    let text = text.trim_ascii_start();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(digits) => (-1, digits),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    digits
        .chars()
        .map_while(|letter| letter.to_digit(10))
        .fold(0_i32, |number, digit| number.saturating_mul(10).saturating_add(sign * digit.cast_signed()))
}

/// The number of base 16 at the start of a text that the player has typed, or 0. What is too large becomes the largest
/// one.
pub fn typed_color(text: &str) -> u32 {
    let text = text.trim_ascii_start();
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    let digits = digits.strip_prefix("0x").or_else(|| digits.strip_prefix("0X")).unwrap_or(digits);
    let digits = digits.chars().map_while(|letter| letter.to_digit(16));
    let number = digits.fold(0_u32, |number, digit| number.checked_mul(16).map_or(u32::MAX, |number| number | digit));
    if text.starts_with('-') { number.wrapping_neg() } else { number }
}

/// The part at the start of a text that is a number, if there is one.
fn decimal(text: &str) -> Option<&str> {
    let text = text.trim_ascii_start();
    let digits = |from: usize| from + text[from..].bytes().take_while(u8::is_ascii_digit).count();
    let sign = usize::from(text.starts_with(['+', '-']));
    let whole = digits(sign);
    let end = if text[whole..].starts_with('.') { digits(whole + 1) } else { whole };
    if !text[sign..end].bytes().any(|letter| letter.is_ascii_digit()) {
        return None;
    }
    // What looks like a power of ten, but has no number, does not belong to it.
    let power = text[end..].strip_prefix(['e', 'E']).and_then(|power| {
        let digits = digits(text.len() - power.strip_prefix(['+', '-']).unwrap_or(power).len());
        text[..digits].ends_with(|letter: char| letter.is_ascii_digit()).then_some(digits)
    });
    Some(&text[..power.unwrap_or(end)])
}

/// What is left of a number when a file does not have it: the game then reads it from a text with 6 decimals.
pub fn with_six_decimals(number: f32) -> f32 {
    float(&format!("{number:.6}")).unwrap_or(number)
}

/// The lowest 8 bits of each of `N` whole numbers with commas between them, or nothing if there are fewer.
pub fn bytes<const N: usize>(text: &str) -> Option<[u8; N]> {
    let mut rest = text;
    let mut numbers = [0; N];
    for (index, number) in numbers.iter_mut().enumerate() {
        if index > 0 {
            rest = rest.strip_prefix(',')?;
        }
        rest = rest.trim_ascii_start();
        let digits = rest.strip_prefix(['+', '-']).unwrap_or(rest);
        let end = digits.find(|letter: char| !letter.is_ascii_digit()).unwrap_or(digits.len());
        if end == 0 {
            return None;
        }
        let size = digits[..end].bytes().fold(0_u8, |size, digit| size.wrapping_mul(10).wrapping_add(digit - b'0'));
        *number = if rest.starts_with('-') { size.wrapping_neg() } else { size };
        rest = &digits[end..];
    }
    Some(numbers)
}

#[cfg(test)]
mod tests {
    use super::{bytes, float, integer, with_six_decimals};

    /// The results are those of Wine 9.0.
    #[test]
    fn reads_whole_numbers() {
        for (text, number) in [
            ("-12", -12),
            ("+12 ; note", 12),
            (" 5", 5),
            ("", 0),
            ("true", 0),
            ("1,000", 1),
            ("--5", 0),
            ("- 5", 0),
            ("010", 10),
            ("-0x1f", -31),
            ("0X1f", 0),
            ("0b12", 1),
            ("0o17", 15),
            ("4294967295", -1),
            ("99999999999", 1_215_752_191),
            ("-2147483649", i32::MAX),
        ] {
            assert_eq!(integer(text), number, "{text:?}");
        }
    }

    /// The results are those of the library that the game uses, `MSVCR110.dll`. In `1e` and `1e+x`, others find no number:
    /// that of Wine, and newer ones of Linux.
    #[test]
    fn reads_floats() {
        for (text, number) in [
            (" 1.5 ; note", Some(1.5)),
            ("1,5", Some(1.0)),
            ("-.5", Some(-0.5)),
            ("+5.", Some(5.0)),
            ("1e2", Some(100.0)),
            ("1e-50", Some(0.0)),
            ("1e99", Some(f32::INFINITY)),
            ("0x10", Some(0.0)),
            ("1e", Some(1.0)),
            ("1e+x", Some(1.0)),
            (".", None),
            ("-", None),
            ("", None),
            ("inf", None),
            ("nan", None),
            (".e5", None),
            ("\u{e4}", None),
        ] {
            assert_eq!(float(text), number, "{text:?}");
        }
    }

    #[test]
    fn a_number_that_no_file_has_loses_decimals() {
        assert_eq!(with_six_decimals(0.000_000_4), 0.0);
        assert_eq!(with_six_decimals(0.123_456_78), 0.123_457);
        assert_eq!(with_six_decimals(1e30), 1e30);
    }

    /// The results are those of Wine 9.0.
    #[test]
    fn reads_colors() {
        assert_eq!(bytes("1, 2,3,4"), Some([1, 2, 3]));
        assert_eq!(bytes("300,-1,+2"), Some([44, 255, 2]));
        assert_eq!(bytes("4294967296,1,1"), Some([0, 1, 1]));
        for broken in ["1,2", "1 ,2,3", "0x10,1,1", "1,,3", "1;2;3", ""] {
            assert_eq!(bytes::<3>(broken), None, "{broken:?}");
        }
    }
}
