//! What the game asks of a Flash movie that runs.

use std::sync::Arc;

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

/// Something inside of a movie, which lives for as long as the game has this or the movie needs it.
///
/// Its number is the player's. An object of one movie means nothing to another.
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
