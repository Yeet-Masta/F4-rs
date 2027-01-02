//! The game's settings, found by name.

use std::{collections::HashMap, sync::OnceLock};

use f4_core::{
    random::Random,
    settings::{Settings, Source, Value},
};

use crate::game::{Game, text};

/// The game's initialized and zeroed variables, where all settings are.
const VARIABLES: std::ops::Range<usize> = 0x1_436c_b000..0x1_4673_7000;

/// The virtual function table of each kind of setting. A setting begins with it.
const KINDS: [(usize, Source); 3] =
    [(0x1_42c4_a918, Source::Game), (0x1_42c4_a930, Source::Ini), (0x1_42c5_56f0, Source::Preferences)];

struct Original {
    /// Where its value is.
    address: usize,
    /// The bits of its value when the game starts.
    default: u32,
}

impl Game {
    /// Gives a group of settings and the game the same values: the defaults for `seed` 0, and others,
    /// which may be zero or negative, for other seeds.
    ///
    /// Panics if the game does not have a setting of that kind, type and name with the same default.
    pub fn settings<T: Settings>(&self, seed: u32) -> T {
        let mut random = Random::new(seed);
        let mut group = T::default();
        group.visit(&mut |source, name, value| {
            let bits = bits_of(&value);
            let letter = match &value {
                Value::Bool(_) => 'b',
                Value::Integer(_) => 'i',
                Value::Unsigned(_) => 'u',
                Value::Float(_) => 'f',
            };
            assert!(name.starts_with(letter), "the first letter of {name} should be {letter}");
            let originals = self.originals().get(&(source, name.to_owned()));
            let originals = originals.unwrap_or_else(|| panic!("the game has no setting {name} in {source:?}"));
            // Some names belong to several settings with different defaults.
            let Some(original) = originals.iter().find(|original| original.default == bits) else {
                let defaults: Vec<_> = originals.iter().map(|it| (it.default, f32::from_bits(it.default))).collect();
                panic!("{name} is {value:?} here, but (as whole number or float) {defaults:?} in the game");
            };
            if seed != 0 {
                vary(value, &mut random, |bits, size| {
                    // SAFETY: the setting's value, which has 8 bytes. Nothing else runs in the game.
                    unsafe { self.global::<u8>(original.address).copy_from((&raw const bits).cast(), size) };
                });
            } else {
                // SAFETY: as above.
                unsafe { *self.global::<u32>(original.address) = original.default };
            }
        });
        group
    }

    /// Gives the game the values of a group of settings, such as those that the plugins want.
    ///
    /// Panics if the game does not have a setting of that kind and name with the same default.
    pub fn set_settings<T: Settings>(&self, mut group: T) {
        let mut wanted = Vec::new();
        group.visit(&mut |_, _, value| wanted.push(bits_of(&value)));
        let mut wanted = wanted.into_iter();
        T::default().visit(&mut |source, name, value| {
            let default = bits_of(&value);
            let originals = self.originals().get(&(source, name.to_owned())).map_or(&[][..], Vec::as_slice);
            let original = originals.iter().find(|original| original.default == default);
            let original = original.unwrap_or_else(|| panic!("the game has no setting {name} like that"));
            let bits = wanted.next().expect("both groups have the same settings");
            let size = if matches!(value, Value::Bool(_)) { 1 } else { 4 };
            // SAFETY: the setting's value, which has 8 bytes. Nothing else runs in the game.
            unsafe { self.global::<u8>(original.address).copy_from((&raw const bits).cast(), size) };
        });
    }

    fn originals(&self) -> &'static HashMap<(Source, String), Vec<Original>> {
        static ORIGINALS: OnceLock<HashMap<(Source, String), Vec<Original>>> = OnceLock::new();
        ORIGINALS.get_or_init(|| {
            let mut originals: HashMap<_, Vec<_>> = HashMap::new();
            for address in VARIABLES.step_by(8) {
                // SAFETY: the variables can be read, and what begins with one of the tables is a
                // setting: the table, 8 bytes for the value, and the name.
                unsafe {
                    let table = *self.global::<usize>(address);
                    let Some(&(_, source)) = KINDS.iter().find(|(kind, _)| *kind == table) else { continue };
                    let name = text(*self.global(address + 16));
                    let value = address + 8;
                    let default =
                        if name.starts_with('b') { u32::from(*self.global::<u8>(value)) } else { *self.global(value) };
                    originals.entry((source, name)).or_default().push(Original { address: value, default });
                }
            }
            originals
        })
    }
}

/// The bits of a value, as the game has them.
fn bits_of(value: &Value<'_>) -> u32 {
    match value {
        Value::Bool(value) => u32::from(**value),
        Value::Integer(value) => **value as u32,
        Value::Unsigned(value) => **value,
        Value::Float(value) => value.to_bits(),
    }
}

/// Changes `value` and hands its bits, and how many bytes they are, to `write`.
fn vary(value: Value<'_>, random: &mut Random, write: impl FnOnce(u32, usize)) {
    match value {
        Value::Bool(value) => {
            *value = random.below(2) == 1;
            write(u32::from(*value), 1);
        }
        Value::Integer(value) => {
            *value = value.saturating_add(random.integer_between(-20, 20));
            write(*value as u32, 4);
        }
        Value::Unsigned(value) => {
            *value = value.saturating_add(random.below(20));
            write(*value, 4);
        }
        Value::Float(value) => {
            *value = match random.below(8) {
                0 => 0.0,
                1 => -*value,
                _ => *value * random.between(0.2, 3.0) + random.signed_unit(),
            };
            write(value.to_bits(), 4);
        }
    }
}
