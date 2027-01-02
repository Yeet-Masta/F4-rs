//! What the game asks of a Flash movie that runs.

pub mod fonts;
pub mod screen;

use std::{borrow::Cow, sync::Arc};

/// A value of ActionScript.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Value {
    /// There is no such thing.
    #[default]
    Undefined,
    /// There is nothing.
    Null,
    /// Yes or no.
    Bool(bool),
    /// A whole number.
    Integer(i32),
    /// A whole number that is not negative, such as the number of a form.
    Unsigned(u32),
    /// Any number.
    Number(f64),
    /// Text.
    Text(Arc<str>),
    /// An object, an array, a function, or something that is shown.
    Object(Object),
}

impl Value {
    /// The object that it is, if it is one.
    pub fn object(&self) -> Option<&Object> {
        match self {
            Self::Object(object) => Some(object),
            _ => None,
        }
    }

    /// Whether it is true. Whole numbers are if they are not 0, and everything else is not.
    pub fn is_true(&self) -> bool {
        match *self {
            Self::Bool(truth) => truth,
            Self::Integer(number) => number != 0,
            Self::Unsigned(number) => number != 0,
            _ => false,
        }
    }

    /// The number that it is, or 0.
    pub fn number(&self) -> f32 {
        match *self {
            Self::Integer(number) => number as f32,
            Self::Unsigned(number) => number as f32,
            Self::Number(number) => number as f32,
            _ => 0.0,
        }
    }

    /// The whole number that it is, or 0. Parts of a whole are cut off.
    ///
    /// What an `i32` cannot hold becomes the lowest number that there is, as in the original.
    pub fn integer(&self) -> i32 {
        const TOO_HIGH: f64 = 2_147_483_648.0;
        match *self {
            Self::Bool(truth) => truth.into(),
            Self::Integer(number) => number,
            Self::Unsigned(number) => number.cast_signed(),
            Self::Number(number) if number > -TOO_HIGH - 1.0 && number < TOO_HIGH => number as i32,
            Self::Number(_) => i32::MIN,
            _ => 0,
        }
    }

    /// The whole number that it is, or 0, as for what is never negative. Parts of a whole are cut off.
    ///
    /// Of what a `u32` cannot hold, the lowest 32 bits are left, as in the original: -1 is the highest number.
    pub fn unsigned(&self) -> u32 {
        const TOO_HIGH: f64 = 9_223_372_036_854_775_808.0;
        match *self {
            Self::Bool(truth) => truth.into(),
            Self::Integer(number) => number.cast_unsigned(),
            Self::Unsigned(number) => number,
            Self::Number(number) if (-TOO_HIGH..TOO_HIGH).contains(&number) => number as i64 as u32,
            _ => 0,
        }
    }

    /// The text that it is, or an empty one.
    pub fn text(&self) -> Arc<str> {
        match self {
            Self::Text(text) => Arc::clone(text),
            _ => Arc::default(),
        }
    }
}

macro_rules! value_from {
    ($($type:ty => $kind:ident),*) => {$(
        impl From<$type> for Value {
            fn from(value: $type) -> Self {
                Self::$kind(value.into())
            }
        }
    )*};
}
value_from!(bool => Bool, i32 => Integer, u32 => Unsigned, f32 => Number, f64 => Number, &str => Text, Arc<str> => Text, Object => Object);

/// Text that the game has as bytes, such as the name of a thing in a plugin, as movies show it.
///
/// It is UTF-8, or else each byte is a letter of Latin-1. It ends at the first zero. A text that has the sign for what
/// cannot be read (`U+FFFD`) counts as not being UTF-8, as in the original.
pub fn decode(bytes: &[u8]) -> Cow<'_, str> {
    let end = bytes.iter().position(|byte| *byte == 0).unwrap_or(bytes.len());
    let bytes = &bytes[..end];
    match str::from_utf8(bytes) {
        Ok(text) if !text.contains(char::REPLACEMENT_CHARACTER) => Cow::Borrowed(text),
        _ => Cow::Owned(bytes.iter().copied().map(char::from).collect()),
    }
}

/// Something inside of a movie, which lives for as long as the game has this or the movie needs it.
///
/// Its number is the player's, and the same each time that the player gives the same object. An object of one movie means
/// nothing to another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Object(Arc<u64>);

impl Object {
    /// The object that the player knows by this number.
    pub fn new(number: u64) -> Self {
        Self(Arc::new(number))
    }

    /// The player's number for it.
    pub fn number(&self) -> u64 {
        *self.0
    }

    /// Whether only this one is left, so that a player who keeps one can let the object go.
    pub fn is_last(&self) -> bool {
        Arc::strong_count(&self.0) == 1
    }
}

/// A Flash movie that runs.
///
/// Names and paths are those of ActionScript, and case counts. Whatever is not there is [`Value::Undefined`], and
/// setting it does nothing, because a movie of a mod may have less than the game's.
///
/// Players need not be able to change threads. So menus run on one, while others may do work that is not theirs.
pub trait Movie {
    /// The value at a path from the root, such as `root.Menu_mc.List_mc`.
    fn variable(&mut self, path: &str) -> Value;

    /// A value of an object.
    fn member(&mut self, object: &Object, name: &str) -> Value;

    /// Changes a value of an object, or gives it a new one.
    fn set_member(&mut self, object: &Object, name: &str, value: Value);

    /// A new object, of a class of the movie or with no class.
    fn create_object(&mut self, class: Option<&str>) -> Value;

    /// A new object of a class that needs `arguments` to make one.
    ///
    /// This has an answer only so that made-up movies in tests need not. Real players have to do it.
    fn construct(&mut self, class: &str, arguments: &[Value]) -> Value {
        if arguments.is_empty() { self.create_object(Some(class)) } else { Value::Undefined }
    }

    /// A new array.
    fn create_array(&mut self, values: &[Value]) -> Value;

    /// A new function. When the movie calls it, [`Calls::call`] gets `name`.
    fn create_function(&mut self, name: &str) -> Value;

    /// The values of an array. What is no array has none.
    fn elements(&mut self, array: &Object) -> Vec<Value>;

    /// Calls a function of an object, and gives its result.
    fn invoke(&mut self, object: &Object, function: &str, arguments: &[Value], game: &mut dyn Calls) -> Value;

    /// Gives a key or the mouse to the movie.
    fn input(&mut self, input: Input, game: &mut dyn Calls);

    /// Lets time go on.
    fn advance(&mut self, seconds: f32, game: &mut dyn Calls);

    /// Changes the size of the picture, in pixels.
    fn resize(&mut self, size: [u32; 2]);
}

/// What a movie calls.
///
/// The movie waits for the answer, so this comes in the middle of [`Movie::invoke`], [`Movie::input`] and
/// [`Movie::advance`], and can use the movie itself.
pub trait Calls {
    /// Calls a function that [`Movie::create_function`] made.
    fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value;
}

/// A game that has nothing to answer, for functions of Flash itself, which call nothing of the game.
#[derive(Clone, Copy, Debug)]
pub struct Nobody;

impl Calls for Nobody {
    fn call(&mut self, _: &mut dyn Movie, _: &str, _: &[Value]) -> Value {
        Value::Undefined
    }
}

/// What the player of the game does, as a movie sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    /// The mouse is at another place, in pixels.
    MouseMoved([f32; 2]),
    /// A button of the mouse. 0 is the left one, 1 the right one and 2 the one in the middle.
    MouseButton {
        /// Which one.
        button: u8,
        /// Whether it is down now.
        is_down: bool,
    },
    /// The wheel of the mouse, in notches. Up is positive.
    Wheel(f32),
    /// A key, by the number that Flash has for it.
    Key {
        /// Which one.
        code: u32,
        /// Whether it is down now.
        is_down: bool,
    },
    /// A letter that was typed.
    Letter(char),
}

#[cfg(test)]
mod tests {
    use super::{Value, decode};

    #[test]
    fn numbers_become_whole_as_on_the_original_processor() {
        let integers = [1.9, -1.9, 2_147_483_647.5, -2_147_483_648.9, 2_147_483_648.0, f64::NAN];
        let expected = [1, -1, i32::MAX, i32::MIN, i32::MIN, i32::MIN];
        assert_eq!(integers.map(|number| Value::from(number).integer()), expected);

        let unsigned = [1.9, -1.0, 4_294_967_295.0, 4_294_967_297.0, 1e300, f64::NAN];
        assert_eq!(unsigned.map(|number| Value::from(number).unsigned()), [1, u32::MAX, u32::MAX, 1, 0, 0]);
    }

    #[test]
    fn what_has_another_kind_is_nothing() {
        for value in [Value::Undefined, Value::Null, Value::from("7")] {
            assert_eq!((value.integer(), value.unsigned(), value.number(), value.is_true()), (0, 0, 0.0, false));
        }
        assert_eq!(&*Value::from(7).text(), "");
        assert_eq!(&*Value::from("7").text(), "7");
    }

    #[test]
    fn text_is_utf_8_or_latin_1() {
        assert_eq!(decode("Café".as_bytes()), "Café");
        assert_eq!(decode(b"Caf\xe9"), "Café");
        assert_eq!(decode(b"Caf\xe9 \xc3\xa9"), "Café Ã©");
        assert_eq!(decode("?\u{fffd}".as_bytes()), "?ï¿½");
        assert_eq!(decode(b"ab\0cd"), "ab");
    }
}
