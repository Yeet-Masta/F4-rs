//! What menus say about magic, with its numbers in the text.

use std::borrow::Cow;

use f4_core::name::Name;
use f4_forms::{FormId, Forms, Link, global::Global};

use super::{Effect, EffectFlags, MagicItem, Strength};

/// A mark in a text such as `<mag>` or `<global=Name>`, without its brackets.
struct Mark<'a> {
    name: &'a str,
    /// What comes after `=`.
    label: Option<&'a str>,
    /// Whether what takes its place begins with a capital letter, as in `<name.Cap>`.
    is_capitalized: bool,
}

impl<'a> Mark<'a> {
    fn new(text: &'a str) -> Self {
        let name = text.split(['.', '=']).next().unwrap_or_default();
        // Each of the two parts ends where the other one begins.
        let after = |sign, other| Some(text.split_once(sign)?.1.split(other).next().unwrap_or_default());
        Self {
            name,
            label: after('=', '.'),
            is_capitalized: after('.', '=').is_some_and(|member: &str| member.contains("Cap")),
        }
    }
}

/// Puts what `replace` gives for each mark into a text.
fn replace_marks<'a>(text: &'a str, replace: impl Fn(&Mark<'a>) -> Cow<'a, str>) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, mark, after)) = next_mark(rest) {
        result.push_str(before);
        let mark = Mark::new(mark);
        let replacement = replace(&mark);
        let mut letters = replacement.chars();
        match letters.next() {
            Some(first) if mark.is_capitalized => {
                result.push(first.to_ascii_uppercase());
                result.push_str(letters.as_str());
            }
            _ => result.push_str(&replacement),
        }
        rest = after;
    }
    result.push_str(rest);
    result
}

/// What is before the next mark, in it and after it.
fn next_mark(text: &str) -> Option<(&str, &str, &str)> {
    let (before, rest) = text.split_once('<')?;
    let (mark, after) = rest.split_once('>')?;
    Some((before, mark, after))
}

/// `number` without what comes after the point. Numbers below 0 become very large ones, as in the game.
fn whole(number: f32) -> u32 {
    /// The lowest number that is too high for the game.
    const TOO_HIGH: f32 = 9_223_372_036_854_775_808.0;
    if (-TOO_HIGH..TOO_HIGH).contains(&number) { number as i64 as u32 } else { 0 }
}

impl Effect<'_> {
    /// What menus say about it. `strength` has the numbers to show, or else they are those of the record.
    ///
    /// Marks in the text stand for numbers: `<mag>`, `<dur>`, `<area>`, and `<global=Name>` for that of a [`Global`].
    /// A number that does not count for the effect is left out. Other marks lose their brackets, as in `<50>`.
    pub fn description(&self, strength: Option<Strength>, forms: &Forms) -> String {
        /// The flag of an actor value whose 1 is shown as 100.
        const SHOWN_IN_PERCENT: u32 = 1 << 23;

        let Some(text) = &self.base.data.description else { return String::new() };
        let number = |is_left_out, number: String| Cow::from(if is_left_out { String::new() } else { number });
        replace_marks(text, |mark| {
            let is = |name| mark.name.eq_ignore_ascii_case(name);
            if is("mag") {
                let magnitude = strength.map_or_else(|| self.magnitude(), |strength| strength.magnitude);
                let in_percent = self.value.is_some_and(|value| value.data.flags & SHOWN_IN_PERCENT != 0);
                let shown = if in_percent { magnitude * 100.0 } else { magnitude };
                number(self.flags().contains(EffectFlags::NO_MAGNITUDE), whole(shown).to_string())
            } else if is("dur") {
                let duration = strength.map_or(self.duration() as u32, |strength| whole(strength.duration));
                number(self.flags().contains(EffectFlags::NO_DURATION), duration.to_string())
            } else if is("area") {
                number(self.flags().contains(EffectFlags::NO_AREA), self.area().to_string())
            } else if is("global") {
                let global = mark.label.and_then(|name| forms.named(Name::new(name)));
                let global = global.and_then(|id: FormId| forms.get(Link::<Global>::new(id)));
                global.map_or(Cow::Borrowed(""), |global| whole(global.data.value).to_string().into())
            } else {
                Cow::Borrowed(mark.name)
            }
        })
    }
}

impl MagicItem<'_> {
    /// What its effects do, one sentence after the other.
    pub fn description(&self, forms: &Forms) -> String {
        let texts = self.effects.iter().map(|effect| effect.description(None, forms));
        texts.filter(|text| !text.is_empty()).collect::<Vec<_>>().join(" ")
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::{replace_marks, whole};

    /// Shows the parts of each mark.
    fn parts(text: &str) -> String {
        replace_marks(text, |mark| Cow::from(format!("{}[{}]", mark.name, mark.label.unwrap_or("-"))))
    }

    #[test]
    fn marks_are_replaced() {
        assert_eq!(parts("Heals <mag> points."), "Heals mag[-] points.");
        assert_eq!(parts("<global=Price>"), "global[Price]");
        assert_eq!(parts("<a.Cap><a.cap><a.Cap=b><a=b.Cap>"), "A[-]a[-]A[b]A[b]");
        assert_eq!(parts("<>"), "[-]");
    }

    #[test]
    fn brackets_without_an_end_stay() {
        assert_eq!(parts("1 < 2, <a"), "1 < 2, <a");
        assert_eq!(parts("1 > 2 <a>"), "1 > 2 a[-]");
        assert_eq!(parts("<a <b>"), "a <b[-]");
    }

    #[test]
    fn numbers_below_0_are_shown_as_large_ones() {
        let numbers = [2.9, -1.0, 4_294_967_296.0, 1e19, f32::NAN];
        assert_eq!(numbers.map(whole), [2, u32::MAX, 0, 0, 0]);
    }
}
