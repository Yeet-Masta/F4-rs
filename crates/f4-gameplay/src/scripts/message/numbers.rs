//! Numbers in the text of a message. Where they go is written as in the C language: `%.0f` is a whole number.

use std::{iter::Peekable, str::Chars};

/// How many numbers a script gives.
pub const MOST_NUMBERS: usize = 9;

/// Puts numbers into a text. Gives nothing if the text asks for anything else than numbers, or for too many.
///
/// ```
/// use f4_gameplay::scripts::message::with_numbers;
///
/// let mut numbers = [0.0; 9];
/// (numbers[0], numbers[1]) = (12.0, 7.25);
/// assert_eq!(with_numbers("%.0f caps, %5.1f%%", numbers).as_deref(), Some("12 caps,   7.2%"));
/// assert_eq!(with_numbers("%d caps", numbers), None);
/// ```
pub fn with_numbers(text: &str, numbers: [f32; MOST_NUMBERS]) -> Option<String> {
    /// The original lets one more through than scripts give, and then shows what happens to be in memory. Here it is 0.
    const MOST_PLACES: usize = MOST_NUMBERS + 1;

    let mut numbers = numbers.into_iter().chain([0.0]);
    let (mut result, mut places) = (String::new(), 0);
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        if letter != '%' {
            result.push(letter);
            continue;
        }
        let Some(place) = Place::read(&mut letters)? else {
            result.push('%');
            continue;
        };
        places += 1;
        result.push_str(&place.fill(numbers.next().unwrap_or_default()));
    }
    (places <= MOST_PLACES).then_some(result)
}

/// How a number is written.
#[derive(Clone, Copy, Debug, Default)]
struct Place {
    /// It stands at the left of the place, and not at the right.
    is_left: bool,
    has_plus: bool,
    /// A space stands where a minus would.
    has_space: bool,
    has_point: bool,
    has_zeros: bool,
    /// The least number of letters.
    width: usize,
    /// How many digits are behind the point.
    digits: Option<usize>,
}

impl Place {
    /// Reads what is behind a `%`. Gives no place if it stands for the letter itself, and nothing if it is wrong.
    fn read(letters: &mut Peekable<Chars<'_>>) -> Option<Option<Self>> {
        let mut place = Self::default();
        while let Some(flag) = letters.next_if(|letter| " #+-0".contains(*letter)) {
            match flag {
                ' ' => place.has_space = true,
                '#' => place.has_point = true,
                '+' => place.has_plus = true,
                '-' => place.is_left = true,
                _ => place.has_zeros = true,
            }
        }
        if letters.next_if_eq(&'%').is_some() {
            return Some(None);
        }
        place.width = number(letters).unwrap_or(0);
        if letters.next_if_eq(&'.').is_some() {
            place.digits = Some(number(letters)?);
        }
        letters.next_if_eq(&'f').map(|_| Some(place))
    }

    fn fill(self, number: f32) -> String {
        const USUAL_DIGITS: usize = 6;
        let (digits, size) = (self.digits.unwrap_or(USUAL_DIGITS), f64::from(number).abs());
        let sign = match (number.is_sign_negative(), self.has_plus, self.has_space) {
            (true, ..) => "-",
            (false, true, _) => "+",
            (false, false, true) => " ",
            (false, false, false) => "",
        };
        let mut text = if size.is_nan() { "nan".to_owned() } else { format!("{size:.digits$}") };
        if self.has_point && digits == 0 && size.is_finite() {
            text.push('.');
        }
        let room = self.width.saturating_sub(sign.len() + text.len());
        if self.is_left {
            format!("{sign}{text}{:room$}", "")
        } else if self.has_zeros && size.is_finite() {
            format!("{sign}{:0>room$}{text}", "")
        } else {
            format!("{:room$}{sign}{text}", "")
        }
    }
}

/// Reads a whole number, if there is one.
fn number(letters: &mut Peekable<Chars<'_>>) -> Option<usize> {
    /// Nobody wants to see more, and the original would need gigabytes for some.
    const MOST: usize = 1000;
    let mut number = None;
    while let Some(digit) = letters.peek().and_then(|letter| letter.to_digit(10)) {
        letters.next();
        number = Some((number.unwrap_or(0) * 10 + digit as usize).min(MOST));
    }
    number
}

#[cfg(test)]
mod tests {
    use super::{MOST_NUMBERS, with_numbers};

    #[test]
    fn numbers_are_written_as_in_c() {
        let write = |text: &str, number| {
            let mut numbers = [0.0; MOST_NUMBERS];
            numbers[0] = number;
            with_numbers(text, numbers)
        };
        let expected = [
            ("%f", 1.5, "1.500000"),
            ("%.0f", 2.5, "2"),
            ("%.0f", 3.5, "4"),
            ("%#.0f", 3.0, "3."),
            ("%08.2f", -1.5, "-0001.50"),
            ("%-8.2f|", -1.5, "-1.50   |"),
            ("%+.1f", 1.0, "+1.0"),
            ("% .1f", 1.0, " 1.0"),
            ("%-05.0f|", 7.0, "7    |"),
            ("100%%", 7.0, "100%"),
            ("100% %", 7.0, "100%"),
        ];
        for (text, number, expected) in expected {
            assert_eq!(write(text, number).as_deref(), Some(expected), "{text}");
        }
        for wrong in ["%d", "%s", "%", "%5", "%.f", "%5%", "%*f", "%.*f", "%F", "%lf"] {
            assert_eq!(write(wrong, 1.0), None, "{wrong}");
        }
    }

    #[test]
    fn there_is_one_place_too_many() {
        let numbers = std::array::from_fn(|place| place as f32 + 1.0);
        assert_eq!(with_numbers(&"%.0f ".repeat(10), numbers).as_deref(), Some("1 2 3 4 5 6 7 8 9 0 "));
        assert_eq!(with_numbers(&"%.0f ".repeat(11), numbers), None);
    }
}
