//! Settings: numbers that the game's designers, mods and players can change without changing code.
//!
//! There is no table of all of them. Code that needs settings declares a group of them with
//! [`settings!`] and takes the group as a value.

/// Where the value of a setting comes from, beyond its default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// Game setting (`GMST`) records of plugins.
    Game,
    /// `Fallout4.ini` and the files that add to it. The name ends in a colon and the section's name.
    Ini,
    /// `Fallout4Prefs.ini`, which the game also writes. Names are as for `Ini`.
    Preferences,
}

/// The value of a setting, to read or to change.
///
/// The first letter of a setting's name tells its type: `b`, `i`, `u` or `f`.
#[derive(Debug, PartialEq)]
pub enum Value<'a> {
    /// On or off.
    Bool(&'a mut bool),
    /// A whole number.
    Integer(&'a mut i32),
    /// A whole number that is never negative.
    Unsigned(&'a mut u32),
    /// Any number.
    Float(&'a mut f32),
}

macro_rules! value_from {
    ($($type:ty => $kind:ident),*) => {$(
        impl<'a> From<&'a mut $type> for Value<'a> {
            fn from(value: &'a mut $type) -> Self {
                Self::$kind(value)
            }
        }
    )*};
}
value_from!(bool => Bool, i32 => Integer, u32 => Unsigned, f32 => Float);

/// A group of settings. [`settings!`] implements it.
///
/// `Default` gives the values that the settings have when no file changes them.
pub trait Settings: Default {
    /// Shows `visit` the source, name and value of each setting. Loading a file changes the values
    /// this way.
    fn visit(&mut self, visit: &mut dyn FnMut(Source, &'static str, Value<'_>));
}

/// Declares a struct whose fields are settings, with the source, name and default of each.
///
/// ```
/// use f4_core::settings::{Settings, Value, settings};
///
/// settings! {
///     /// How fast it falls.
///     pub struct Falling {
///         /// Speed gained in each second.
///         acceleration: f32 = Game("fFallAcceleration", 1.5),
///     }
/// }
///
/// let mut falling = Falling::default();
/// falling.visit(&mut |_, name, value| {
///     if let ("fFallAcceleration", Value::Float(acceleration)) = (name, value) {
///         *acceleration *= 2.0;
///     }
/// });
/// assert_eq!(falling.acceleration, 3.0);
/// ```
#[macro_export]
macro_rules! settings {
    ($(
        $(#[$about:meta])*
        $visible:vis struct $group:ident {
            $($(#[doc = $doc:literal])* $field:ident: $type:ty = $source:ident($name:literal, $default:expr)),* $(,)?
        }
    )*) => {$(
        $(#[$about])*
        #[derive(Clone, Copy, Debug)]
        $visible struct $group {
            $(
                $(#[doc = $doc])*
                #[doc = concat!("\n\nSetting `", $name, "`.")]
                pub $field: $type,
            )*
        }

        impl Default for $group {
            fn default() -> Self {
                Self { $($field: $default,)* }
            }
        }

        impl $crate::settings::Settings for $group {
            fn visit(
                &mut self,
                visit: &mut dyn FnMut($crate::settings::Source, &'static str, $crate::settings::Value<'_>),
            ) {
                $(visit($crate::settings::Source::$source, $name, (&mut self.$field).into());)*
            }
        }
    )*};
}
pub use settings;
