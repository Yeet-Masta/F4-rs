//! What words mean as values of scripts, and values as text.

use f4_core::name::Name;
use f4_forms::{FormId, Forms};
use f4_script::{Handle, Value, ValueType};
use f4_world::References;

use super::{ScriptHost, family};

/// What one can name in a line.
pub(super) struct Scope<'a> {
    /// What the line is about, for the word `selected`.
    pub selected: Option<FormId>,
    /// The quest whose aliases need no quest in front.
    pub quest: Option<FormId>,
    /// What is in the world.
    pub references: &'a References,
    /// What plugins say.
    pub forms: &'a Forms,
}

/// Why a word is no value.
type Problem = String;

/// The value that a word means for a parameter. An empty word is for one that somebody left out.
pub(super) fn value(
    scripts: &mut dyn ScriptHost,
    word: &str,
    kind: &ValueType,
    scope: &Scope<'_>,
) -> Result<Value, Problem> {
    Ok(match kind {
        ValueType::Text => Value::Text(word.into()),
        ValueType::Integer => Value::Integer(whole_number(word)),
        ValueType::Number => Value::Number(number(word)),
        ValueType::Bool => Value::Bool(!(word.is_empty() || word == "0" || word.eq_ignore_ascii_case("false"))),
        ValueType::Object(class) => thing(scripts, word, *class, scope)?,
        ValueType::None | ValueType::Any | ValueType::Struct(_) | ValueType::List(_) => {
            return Err("unknown or unsupported type".to_owned());
        }
    })
}

/// A form or an alias for a parameter of a class.
fn thing(scripts: &mut dyn ScriptHost, word: &str, class: Name, scope: &Scope<'_>) -> Result<Value, Problem> {
    if word.is_empty() || word.eq_ignore_ascii_case("none") {
        return Ok(Value::None);
    }
    let family = family(scripts, class);
    let is_any = |name| family.contains(&Name::new(name));
    let (found, kinds) = if class == Name::new("ScriptObject") {
        (scope.form(word).or_else(|| scope.alias(word).map(Some)), "form or alias")
    } else if is_any("Alias") {
        (scope.alias(word).map(Some), "alias")
    } else if is_any("Form") {
        (scope.form(word), "form")
    } else {
        return Err("unsupported object type".to_owned());
    };
    let found = found.ok_or_else(|| format!("{word} is not a known {kinds}"))?;
    let Some(handle) = found else { return Ok(Value::None) };
    let fits = scripts.is_kind(handle, class).unwrap_or_else(|| has_script(scripts, handle, class));
    if fits { Ok(Value::Object { handle, class }) } else { Err(format!("{word} is not the right type")) }
}

/// Whether a script of this class, or of one that extends it, is on something.
fn has_script(scripts: &mut dyn ScriptHost, handle: Handle, class: Name) -> bool {
    let objects = scripts.machine().objects_on(handle).to_vec();
    let classes: Vec<_> = objects.into_iter().filter_map(|object| scripts.machine().class_of(object)).collect();
    classes.into_iter().any(|own| family(scripts, own).contains(&class))
}

impl Scope<'_> {
    /// The form with this name or number. The words `player` and `selected` can mean nothing at all.
    fn form(&self, word: &str) -> Option<Option<Handle>> {
        const PLAYER: FormId = FormId(0x14);

        let is_there = |id: &FormId| self.references.key(*id).is_some() || self.forms.type_of(*id).is_some();
        let found = if word.eq_ignore_ascii_case("player") {
            Some(PLAYER)
        } else if word.eq_ignore_ascii_case("selected") {
            self.selected
        } else {
            let named = self.forms.named(Name::new(word));
            Some(named.or_else(|| hexadecimal(word).filter(is_there))?)
        };
        Some(found.map(Handle::Form))
    }

    /// The alias with this name, as `Quest.Alias` or without the quest.
    fn alias(&self, word: &str) -> Option<Handle> {
        let (quest, name) = match word.split_once('.') {
            Some((quest, name)) if !quest.is_empty() => {
                (self.forms.named(Name::new(quest)).or_else(|| hexadecimal(quest))?, name)
            }
            Some((_, name)) => (self.quest?, name),
            None => (self.quest?, word),
        };
        let aliases = &self.forms.quests.get(quest)?.data.aliases;
        let found =
            aliases.iter().find(|alias| alias.name.as_deref().is_some_and(|other| other.eq_ignore_ascii_case(name)));
        Some(Handle::Alias { quest, alias: u16::try_from(found?.number).ok()? })
    }
}

/// The number of a form that a word begins with.
fn hexadecimal(word: &str) -> Option<FormId> {
    let word = word.strip_prefix("0x").or_else(|| word.strip_prefix("0X")).unwrap_or(word);
    let end = word.find(|letter: char| !letter.is_ascii_hexdigit()).unwrap_or(word.len());
    u32::from_str_radix(&word[..end], 16).ok().map(FormId)
}

/// The whole number that a word begins with, or 0. Of one that is too long, only the lower half of 64 bits is left.
pub(super) fn whole_number(word: &str) -> i32 {
    let word = word.trim_start();
    let unsigned = word.strip_prefix(['-', '+']).unwrap_or(word);
    let end = unsigned.find(|letter: char| !letter.is_ascii_digit()).unwrap_or(unsigned.len());
    let limit = if word.starts_with('-') { i64::MIN } else { i64::MAX };
    match &unsigned[..end] {
        "" => 0,
        _ => word[..word.len() - unsigned.len() + end].parse().unwrap_or(limit) as i32,
    }
}

/// The number that a word begins with, or 0.
pub(super) fn number(word: &str) -> f32 {
    let word = word.trim_start();
    let end = word.find(|letter: char| !"0123456789.+-eEdD".contains(letter)).unwrap_or(word.len());
    // The C library of the original takes a `d` for an `e`.
    let word = word[..end].replace(['d', 'D'], "e");
    let number: Option<f64> = (1..=word.len()).rev().find_map(|end| word[..end].parse().ok());
    number.unwrap_or_default() as f32
}

/// A value as the console shows it, where nothing is longer than 255 letters.
pub(super) fn shown(scripts: &dyn ScriptHost, value: &Value, kind: Option<&ValueType>) -> String {
    const LONGEST: usize = 255;

    let text = match value {
        Value::None if matches!(kind, Some(ValueType::List(_))) => "[]".to_owned(),
        Value::None => "None".to_owned(),
        Value::Object { handle, .. } => scripts.describe(*handle),
        Value::Text(text) => format!("\"{}\"", text.chars().take(LONGEST - 2).collect::<String>()),
        Value::Integer(number) => number.to_string(),
        Value::Number(number) => text_of_number(*number),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Struct { name, members } => {
            let about = scripts.machine().about_struct(*name);
            let member = |(name, value): &(Name, Value)| {
                let kind = about.and_then(|about| about.member(*name)).map(|member| member.kind);
                format!("{name} = {}", shown(scripts, value, kind.as_ref()))
            };
            listed(&members.iter().map(member).collect::<Vec<_>>(), LONGEST)
        }
        Value::List(items) => listed(&items.iter().map(|item| shown(scripts, item, None)).collect::<Vec<_>>(), LONGEST),
    };
    text.chars().take(LONGEST).collect()
}

/// Items in brackets. Dots take the place of the first one that is too long, and of all behind it.
fn listed(items: &[String], longest: usize) -> String {
    /// What the brackets and the dots need.
    const RESERVED: usize = 5;
    const SEPARATOR: &str = ", ";

    let mut room = longest - RESERVED;
    let mut text = String::from("[");
    for (index, item) in items.iter().enumerate() {
        let separator = if index == 0 { "" } else { SEPARATOR };
        let needed = separator.len() + item.chars().count();
        let is_last = index + 1 == items.len();
        text += separator;
        if needed >= room - if is_last { 2 } else { SEPARATOR.len() + RESERVED } {
            text += "...";
            break;
        }
        text += item;
        room -= needed;
    }
    text + "]"
}

/// A number with six digits behind the point, as the C library of the original writes it: it knows 17 digits, and rounds
/// halves up.
fn text_of_number(number: f32) -> String {
    /// From here on, not all digits before the point are known.
    const LONG: f64 = 1e17;
    /// Moves a half up a little, and nothing else that has as few bits as these numbers.
    const UP: f64 = 1.0 + 2.0 * f64::EPSILON;

    let exact = f64::from(number);
    if number.is_nan() {
        return if number.is_sign_negative() { "-1.#IND00" } else { "1.#QNAN0" }.to_owned();
    }
    if number.is_infinite() {
        return if number < 0.0 { "-1.#INF00" } else { "1.#INF00" }.to_owned();
    }
    if exact.abs() < LONG {
        return format!("{:.6}", exact * UP);
    }
    let scientific = format!("{exact:.16e}");
    let (digits, power) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let digits = digits.replace('.', "");
    let length = power.parse::<usize>().unwrap_or_default() + 1 + usize::from(number < 0.0);
    format!("{digits:0<length$}.000000")
}

#[cfg(test)]
mod tests {
    use super::{hexadecimal, listed, number, text_of_number, whole_number};
    use f4_forms::FormId;

    #[test]
    fn words_end_where_they_make_no_sense() {
        for (word, whole, any) in [
            ("12", 12, 12.0),
            ("-3.5x", -3, -3.5),
            ("  +7e1", 7, 70.0),
            ("1.5.5", 1, 1.5),
            (".25", 0, 0.25),
            ("2d2", 2, 200.0),
            ("4294967297", 1, 4_294_967_300.0),
            ("99999999999999999999", -1, 1e20),
            ("-", 0, 0.0),
            ("true", 0, 0.0),
            ("", 0, 0.0),
        ] {
            assert_eq!(whole_number(word), whole, "{word}");
            assert_eq!(number(word).to_bits(), f32::to_bits(any), "{word}");
        }
        assert_eq!(hexadecimal("0x1fz"), Some(FormId(0x1f)));
        assert_eq!(hexadecimal("zz"), None);
    }

    #[test]
    fn numbers_look_like_those_of_the_old_library() {
        for (number, text) in [
            (0.0, "0.000000"),
            (-0.0, "-0.000000"),
            (2.0_f32.powi(-7), "0.007813"),
            (-1.5, "-1.500000"),
            (0.1, "0.100000"),
            (-1e20, "-100000002004087730000.000000"),
            (f32::INFINITY, "1.#INF00"),
        ] {
            assert_eq!(text_of_number(number), text);
        }
    }

    #[test]
    fn long_lists_end_in_dots() {
        let items = |count: usize| vec!["12345678".to_owned(); count];
        assert_eq!(listed(&items(2), 255), "[12345678, 12345678]");
        let long = listed(&items(40), 255);
        assert!(long.ends_with(", ...]") && long.len() <= 255, "{long}");
    }
}
