//! Values that plugins give to settings.

use std::collections::HashMap;

use f4_core::{
    name::Name,
    settings::{Settings, Source, Value},
};
use f4_formats::plugin::Tag;

use crate::record::Field;

pub(crate) const TAG: Tag = Tag(*b"GMST");

/// The settings that plugins change.
#[derive(Clone, Debug, Default)]
pub struct GameSettings {
    values: HashMap<Name, GameSetting>,
}

/// The value of a setting in a plugin.
#[derive(Clone, Debug, PartialEq)]
enum GameSetting {
    /// The bits of a number. The first letter of the setting's name tells its type.
    Number(u32),
    Text(String),
}

impl GameSettings {
    pub(crate) fn read(&mut self, name: Name, field: &mut Field<'_>) {
        if field.tag.0 != *b"DATA" {
            return;
        }
        let value = if name.starts_with(['s', 'S']) {
            Some(GameSetting::Text(field.translated()))
        } else {
            field.number().map(GameSetting::Number)
        };
        if let Some(value) = value {
            self.values.insert(name, value);
        }
    }

    /// A group of settings with the values of the plugins, or the defaults where no plugin gives any.
    pub fn group<T: Settings>(&self) -> T {
        let mut group = T::default();
        group.visit(&mut |source, name, value| {
            if source != Source::Game {
                return;
            }
            let Some(&GameSetting::Number(bits)) = self.values.get(&Name::new(name)) else { return };
            match value {
                // Only the lowest byte, as in the original.
                Value::Bool(value) => *value = bits & 0xff != 0,
                Value::Integer(value) => *value = bits.cast_signed(),
                Value::Unsigned(value) => *value = bits,
                Value::Float(value) => *value = f32::from_bits(bits),
            }
        });
        group
    }

    /// The text of a setting, if a plugin gives it one.
    pub fn text(&self, name: Name) -> Option<&str> {
        match self.values.get(&name)? {
            GameSetting::Text(text) => Some(text),
            GameSetting::Number(_) => None,
        }
    }

    /// The bits of the number of a setting, if a plugin gives it one. The first letter of its name tells what they are.
    pub fn bits(&self, name: Name) -> Option<u32> {
        match self.values.get(&name)? {
            GameSetting::Number(bits) => Some(*bits),
            GameSetting::Text(_) => None,
        }
    }

    /// How many settings plugins change.
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Whether plugins change no setting.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}
