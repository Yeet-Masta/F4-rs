//! Values on their way between our menus and Ruffle.

use std::cell::RefCell;

use f4_ui::Value;
use ruffle_core::host;

use crate::objects::Objects;

/// A value for a movie. An object that this movie does not know is none.
pub fn to_movie(value: &Value, objects: &RefCell<Objects>) -> host::Value {
    match value {
        Value::Undefined => host::Value::Undefined,
        Value::Null => host::Value::Null,
        Value::Bool(truth) => host::Value::Bool(*truth),
        Value::Integer(number) => host::Value::Integer(*number),
        // Ruffle has no kind of its own for numbers that are never negative. As far as scripts see, all are the same.
        Value::Unsigned(number) => {
            i32::try_from(*number).map_or(host::Value::Number((*number).into()), host::Value::Integer)
        }
        Value::Number(number) => host::Value::Number(*number),
        Value::Text(text) => host::Value::String((**text).to_owned()),
        Value::Object(object) => {
            objects.borrow().find(object).map_or(host::Value::Undefined, |handle| host::Value::Object(handle.clone()))
        }
    }
}

/// The same for several.
pub fn all_to_movie(values: &[Value], objects: &RefCell<Objects>) -> Vec<host::Value> {
    values.iter().map(|value| to_movie(value, objects)).collect()
}

/// A value of a movie.
pub fn from_movie(value: host::Value, objects: &RefCell<Objects>) -> Value {
    match value {
        host::Value::Undefined => Value::Undefined,
        host::Value::Null => Value::Null,
        host::Value::Bool(truth) => truth.into(),
        host::Value::Integer(number) => number.into(),
        host::Value::Number(number) => number.into(),
        host::Value::String(text) => Value::Text(text.into()),
        host::Value::Object(handle) => objects.borrow_mut().number(handle).into(),
    }
}
