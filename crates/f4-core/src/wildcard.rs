//! Patterns with `*` and `?`, as for the names of files.

/// What came of comparing a text with a pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Differs,
    Matches,
    /// The text ended while a `*` looked for what follows it, so looking further on is no use.
    TooShort,
}

/// Whether the whole of `text` is like `pattern`. Upper and lower case of A to Z are the same.
///
/// `*` stands for any number of letters, `?` for one, `[a-f]` for one of these, and `[^a-f]` for one that is not
/// one of these:
///
/// ```
/// use f4_core::wildcard::matches;
///
/// assert!(matches(r"Landscape\Ground\Grass01.bgsm", r"landscape\*0[1-4].BGSM"));
/// assert!(!matches("grass", "gras?[^a-z]"));
/// ```
///
/// What does not work in the original does not work here, as patterns of plugins may count on it: a `*` that
/// stands for nothing matches only at the end of a pattern, and a `?` goes on past the end of the text, where the
/// pattern itself follows in memory.
pub fn matches(text: &str, pattern: &str) -> bool {
    let pattern: Vec<_> = pattern.chars().map(|letter| letter.to_ascii_lowercase()).collect();
    let text = text.chars().map(|letter| letter.to_ascii_lowercase());
    let text: Vec<_> = text.chain(['\0']).chain(pattern.iter().copied()).collect();
    compare(&text, &pattern) == Outcome::Matches
}

/// A zero ends the text.
fn compare(text: &[char], pattern: &[char]) -> Outcome {
    let letter = text.first().copied().unwrap_or('\0');
    let rest = text.get(1..).unwrap_or_default();
    match pattern {
        [] if letter == '\0' => Outcome::Matches,
        [] => Outcome::Differs,
        ['?', pattern @ ..] => compare(rest, pattern),
        ['*'] => Outcome::Matches,
        ['*', pattern @ ..] => {
            let end = text.iter().position(|&letter| letter == '\0').unwrap_or(text.len());
            let outcomes = (0..end).map(|start| compare(&text[start..], pattern));
            outcomes.into_iter().find(|&outcome| outcome != Outcome::Differs).unwrap_or(Outcome::TooShort)
        }
        ['[', pattern @ ..] => {
            let is_negated = pattern.first() == Some(&'^');
            let set = &pattern[usize::from(is_negated)..];
            let Some(end) = end_of_set(set).filter(|_| letter != '\0') else { return Outcome::Differs };
            if is_in_set(letter, set, end) == is_negated { Outcome::Differs } else { compare(rest, &set[end + 1..]) }
        }
        [wanted, pattern @ ..] if *wanted == letter => compare(rest, pattern),
        _ => Outcome::Differs,
    }
}

/// Where the `]` is. A backslash before one makes it a part of the set.
fn end_of_set(set: &[char]) -> Option<usize> {
    let mut is_escaped = false;
    set.iter().position(|&letter| {
        let is_end = letter == ']' && !is_escaped;
        is_escaped = letter == '\\' && !is_escaped;
        is_end
    })
}

fn is_in_set(letter: char, set: &[char], end: usize) -> bool {
    let mut first = None;
    // A `-` at the start is one of the letters.
    let mut is_plain = set[0] == '-';
    for place in 0..end {
        if set[place] == '-' && !is_plain {
            // The original looks at the letter in front of the set if a second `-` is there.
            first = Some(set[place - 1]);
            continue;
        }
        if set[place + 1] != '-' && (first.unwrap_or(set[place])..=set[place]).contains(&letter) {
            return true;
        }
        is_plain = false;
        first = None;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn keeps_what_is_odd_in_the_original() {
        assert!(matches("ab", "a*"));
        assert!(matches("a", "a*"));
        assert!(!matches("ab", "ab**"));
        assert!(matches("a", "a?*"));
        assert!(!matches("a", "a?"));
    }

    #[test]
    fn sets_have_ranges_and_can_be_negated() {
        for (letter, is_there) in [("b", true), ("-", true), ("e", false), ("x", true), ("", false)] {
            assert_eq!(matches(letter, "[-a-cx]"), is_there, "{letter}");
        }
        assert!(!matches("a", "[^a-c]"));
        assert!(matches("d", "[^a-c]"));
        assert!(!matches("a", "[a"));
        assert!(matches("]", r"[\]]"));
    }
}
