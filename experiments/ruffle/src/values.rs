//! Values on their way between a movie and the game. `Questions.as` has the other half.
//!
//! Each is a list that begins with the name of its kind, because Ruffle's interface for programs knows neither things on
//! the screen nor functions, and cannot tell what it does not know from `null`.

use f4_oracle::player::{Data, Place, Shown};
use ruffle_core::external::Value;

/// What a movie gets.
pub fn encoded(data: &Data) -> Value {
    let list = |kind: &str, content: Option<Value>| {
        Value::List([Value::String(kind.to_owned())].into_iter().chain(content).collect())
    };
    match data {
        Data::Nothing => list("nothing", None),
        Data::Null => list("null", None),
        Data::Bool(truth) => list("bool", Some(Value::Bool(*truth))),
        Data::Number(number) => list("number", Some(Value::Number(*number))),
        Data::NotANumber => list("number", Some(Value::Number(f64::NAN))),
        Data::Text(text) => list("text", Some(Value::String(text.clone()))),
        Data::List(items) => list("list", Some(Value::List(items.iter().map(encoded).collect()))),
        Data::Object(members) => {
            let member =
                |(name, member): &(String, Data)| Value::List(vec![Value::String(name.clone()), encoded(member)]);
            list("object", Some(Value::List(members.iter().map(member).collect())))
        }
        other => panic!("{other:?} cannot be given to a movie"),
    }
}

/// What a movie gives.
pub fn decoded(value: &Value) -> Data {
    let [Value::String(kind), content @ ..] = items(value) else { panic!("{value:?} has no kind") };
    match (&**kind, content) {
        ("nothing", []) => Data::Nothing,
        ("null", []) => Data::Null,
        ("bool", [Value::Bool(truth)]) => Data::Bool(*truth),
        ("number", [Value::Number(number)]) => (*number).into(),
        ("text", [Value::String(text)]) => Data::Text(text.clone()),
        ("function", []) => Data::Function,
        ("deep", []) => Data::TooDeep,
        ("shown", [Value::String(name)]) => Data::Shown(name.clone()),
        ("list", [list]) => Data::List(items(list).iter().map(decoded).collect()),
        ("object", [list]) => {
            let member = |member: &Value| match items(member) {
                [Value::String(name), value] => (name.clone(), decoded(value)),
                other => panic!("{other:?} is not a member"),
            };
            let mut members: Vec<_> = items(list).iter().map(member).collect();
            members.sort_by(|(left, _), (right, _)| left.cmp(right));
            Data::Object(members)
        }
        other => panic!("{other:?} is not a value"),
    }
}

/// A list with one value, or an empty one if there is none.
pub fn optional(value: &Value) -> Option<Data> {
    items(value).first().map(decoded)
}

/// What a movie shows.
pub fn shown(value: &Value) -> Shown {
    let [name, Value::String(class), Value::Bool(is_visible), place, text, Value::Number(frame), children] =
        items(value)
    else {
        panic!("{value:?} is not shown")
    };
    let text_of = |value: &Value| match value {
        Value::String(text) => Some(text.clone()),
        _ => None,
    };
    let numbers: Vec<_> = items(place).iter().map(number).collect();
    let [x, y, scale_x, scale_y, rotation, alpha] = numbers[..] else { panic!("{place:?} is not a place") };
    Shown {
        name: text_of(name).unwrap_or_default(),
        class: class.trim_start_matches("[object ").trim_end_matches(']').to_owned(),
        is_visible: *is_visible,
        place: Place { x, y, scale_x, scale_y, rotation, alpha },
        text: text_of(text),
        frame: (*frame >= 0.0).then_some(*frame as u32),
        children: items(children).iter().map(shown).collect(),
    }
}

fn number(value: &Value) -> f64 {
    let Value::Number(number) = value else { panic!("{value:?} is not a number") };
    *number
}

fn items(value: &Value) -> &[Value] {
    let Value::List(items) = value else { panic!("{value:?} is not a list") };
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_come_back_as_they_were() {
        let object = Data::Object(vec![("a".to_owned(), Data::NotANumber), ("b".to_owned(), Data::List(vec![]))]);
        let list = vec![Data::Nothing, Data::Null, Data::Bool(true), Data::Number(-2.5), "text".into(), object];
        let data = Data::List(list);
        assert_eq!(decoded(&encoded(&data)), data);
    }

    #[test]
    fn nothing_and_no_value_are_told_apart() {
        let value = |kind: &str| Value::List(vec![Value::String(kind.to_owned())]);
        assert_eq!(optional(&Value::List(vec![value("nothing")])), Some(Data::Nothing));
        assert_eq!(optional(&Value::List(vec![])), None);
    }
}
