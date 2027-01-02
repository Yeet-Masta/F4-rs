//! What several files together say about a setting.

use std::borrow::Cow;

use f4_core::settings::{Settings, Source, Value};

use super::{Color, current, ini::IniFile, number, split};

/// The longest text that the game takes from a file. The rest is cut off.
const LONGEST_TEXT: usize = 1023;

/// Files of which the last one with a setting wins.
pub(super) struct Layers<'a>(pub(super) Vec<&'a IniFile>);

impl Layers<'_> {
    /// Changes the settings of a group that come from `source`.
    pub(super) fn apply(&self, source: Source, group: &mut impl Settings) {
        group.visit(&mut |of, name, value| {
            if of != source {
                return;
            }
            match value {
                Value::Bool(value) => *value = self.integer(name).map_or(*value, |number| number != 0),
                Value::Integer(value) => *value = self.signed(name, *value),
                Value::Unsigned(value) => *value = self.integer(name).map_or(*value, i32::cast_unsigned),
                Value::Float(value) => *value = self.float(name, *value),
            }
        });
    }

    /// The value of a setting, or `default` where no file gives any. The texts of the section `LANGUAGE` are those of
    /// `language`, unless a file names another one.
    pub(super) fn value(&self, name: &str, default: &current::Value, language: &str) -> current::Value {
        use current::Value::{Bool, Color, Float, Integer, Small, Text, Unsigned};
        match default {
            Bool(value) => Bool(self.integer(name).map_or(*value, |number| number != 0)),
            Small(value) => Small(self.signed(name, *value)),
            Integer(value) => Integer(self.signed(name, *value)),
            Unsigned(value) => Unsigned(self.integer(name).map_or(*value, i32::cast_unsigned)),
            Float(value) => Float(self.float(name, *value)),
            Text(value) => Text(self.text(name, value, language)),
            Color(value) => Color(self.color(name).unwrap_or(*value)),
        }
    }

    /// The text of a setting, or `default` if no file has it.
    pub(super) fn text(&self, name: &str, default: &str, language: &str) -> String {
        let (name, section) = split(name);
        let mut language = Cow::Borrowed(language);
        let mut text = default.to_owned();
        for file in &self.0 {
            language = file.get("General", "sLanguage").unwrap_or(language);
            // The texts of one section are in the section of the player's language.
            let section = if section == "LANGUAGE" { &language } else { section };
            // Blanks that end a text are lost when the next file does not have it.
            text = file.get(section, name).map_or_else(|| text.trim_end_matches(' ').to_owned(), Cow::into_owned);
        }
        text.chars().take(LONGEST_TEXT).collect()
    }

    /// The color of a setting, if a file has it.
    pub(super) fn color(&self, name: &str) -> Option<Color> {
        let parse = |text: &str| {
            if name.starts_with('a') {
                number::bytes(text)
            } else {
                number::bytes(text).map(|[red, green, blue]| [red, green, blue, 0xff])
            }
        };
        self.texts(name).filter_map(|text| parse(&text?)).last()
    }

    /// A name with nothing behind it does not count, but any other text does: it is 0.
    pub(super) fn integer(&self, name: &str) -> Option<i32> {
        let texts = self.texts(name).flatten();
        texts.filter(|text| !text.is_empty()).last().map(|text| number::integer(&text))
    }

    /// A whole number, of which some settings have only 8 bits.
    fn signed(&self, name: &str, default: i32) -> i32 {
        let number = self.integer(name).unwrap_or(default);
        if name.starts_with('c') { i32::from(number as i8) } else { number }
    }

    /// What is no number does not count. With each file that does not have the setting, it loses decimals.
    fn float(&self, name: &str, default: f32) -> f32 {
        self.texts(name).fold(default, |number, text| match text {
            Some(text) => number::float(&text).unwrap_or(number),
            None => number::with_six_decimals(number),
        })
    }

    /// What each file says about a setting.
    fn texts(&self, name: &str) -> impl Iterator<Item = Option<Cow<'_, str>>> {
        let (name, section) = split(name);
        self.0.iter().map(move |file| file.get(section, name))
    }
}
