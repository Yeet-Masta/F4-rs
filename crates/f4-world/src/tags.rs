//! Tags in texts, such as `<BaseName>`, that the game puts something else in place of.

use std::borrow::Cow;

/// What stands between `<` and `>`: `Name.Member=Label`, of which only the first has to be there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tag<'a> {
    /// What kind of tag it is, such as `Alias`.
    pub name: &'a str,
    /// What to tell of it, such as `ShortName`. A `Cap` in it is taken out, and is for a large first letter.
    pub member: Option<&'a str>,
    /// Which one is meant, such as the name of an alias.
    pub label: Option<&'a str>,
}

impl<'a> Tag<'a> {
    /// Takes apart what stands between `<` and `>`, and says whether its value gets a large first letter.
    fn read(inside: &'a str) -> (Self, bool) {
        let name = inside.split(['.', '=']).next().unwrap_or_default();
        let member = inside.split_once('.').map(|(before, after)| match before.contains('=') {
            true => after,
            false => after.split('=').next().unwrap_or_default(),
        });
        let label = inside.split_once('=').map(|(before, after)| match before.contains('.') {
            true => after,
            false => after.split('.').next().unwrap_or_default(),
        });
        let without_capital = member.and_then(|member| member.split_once("Cap"));
        let member = without_capital.map(|(before, _)| before).or(member);
        (Self { name, member, label }, without_capital.is_some())
    }
}

/// Puts values in place of tags. A tag without a value stays as it is, and values are not searched for tags.
pub fn replace<'v>(text: &str, value: impl Fn(Tag<'_>) -> Option<Cow<'v, str>>) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('<') {
        result.push_str(before);
        if let Some((inside, behind)) = after.split_once('>') {
            let (tag, is_capital) = Tag::read(inside);
            if let Some(value) = value(tag) {
                let start = result.len();
                result.push_str(&value);
                if is_capital && let Some(first) = result.get_mut(start..start + 1) {
                    first.make_ascii_uppercase();
                }
                rest = behind;
                continue;
            }
            if is_capital {
                // The original loses everything from there on.
                result.push('<');
                result.push_str(inside.split("Cap").next().unwrap_or_default());
                return result;
            }
        }
        result.push('<');
        rest = after;
    }
    result.push_str(rest);
    result
}

#[cfg(test)]
mod tests {
    use super::{Tag, replace};

    fn read(inside: &str) -> (&str, Option<&str>, Option<&str>, bool) {
        let (Tag { name, member, label }, is_capital) = Tag::read(inside);
        (name, member, label, is_capital)
    }

    #[test]
    fn tags_have_up_to_three_parts() {
        assert_eq!(read("BaseName"), ("BaseName", None, None, false));
        assert_eq!(read("Alias.ShortNameCap=Boss"), ("Alias", Some("ShortName"), Some("Boss"), true));
        assert_eq!(read("Alias=Boss"), ("Alias", None, Some("Boss"), false));
        assert_eq!(read("Alias=Boss.Name"), ("Alias", Some("Name"), Some("Boss"), false));
    }

    #[test]
    fn unknown_tags_stay() {
        let value = |tag: Tag<'_>| (tag.name == "A").then_some("<A> b".into());
        assert_eq!(replace("x <A> <B> <B.C=d> < <A.Cap>>", value), "x <A> b <B> <B.C=d> < <A> b>");
        assert_eq!(replace("no end <A", value), "no end <A");
    }
}
