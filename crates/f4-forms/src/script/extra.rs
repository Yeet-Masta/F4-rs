//! Writing the scripts of a form into a record, and looking for one.

use f4_formats::reader::text_bytes;

use super::{Change, Object, Property, Script, Value};
use crate::FormId;

/// The version of what is written, which is that of the game's own plugins.
const VERSION: u16 = 6;
/// How the numbers of forms are written: what kind of object it is, its alias, its form.
const HANDLES: u16 = 2;

/// The field `VMAD` with these scripts. It is empty if there are none, and then a record does not need it.
///
/// `number` gives the number that a form has in the plugin. Fragments and the scripts of aliases, which come after the
/// scripts, are not in it.
pub fn write(scripts: &[Script], number: impl Fn(FormId) -> u32) -> Vec<u8> {
    if scripts.is_empty() {
        return Vec::new();
    }
    let mut data = [VERSION.to_le_bytes(), HANDLES.to_le_bytes()].concat();
    let scripts = put_count(&mut data, scripts);
    for script in scripts {
        put_text(&mut data, &script.name);
        data.push(script.change.number());
        for property in put_count(&mut data, &script.properties) {
            property.write(&mut data, &number);
        }
    }
    data
}

/// The first script that is wanted, of those that a thing has from what it is based on and then of its `own`.
///
/// A script that the thing removes is on neither.
pub fn find<'a>(
    own: &'a [Script],
    base: &'a [Script],
    mut is_wanted: impl FnMut(&Script) -> bool,
) -> Option<&'a Script> {
    let is_there = |script: &&Script| script.change != Change::Removed;
    let is_removed = |script: &&Script| own.iter().any(|own| own.name == script.name && !is_there(&own));
    let base = base.iter().filter(is_there).filter(|script| !is_removed(script));
    base.chain(own.iter().filter(is_there)).find(|script| is_wanted(script))
}

/// Writes how many items there are, and gives those that it counts.
fn put_count<'a, T>(data: &mut Vec<u8>, items: &'a [T]) -> &'a [T] {
    let count = u16::try_from(items.len()).unwrap_or(u16::MAX);
    data.extend(count.to_le_bytes());
    &items[..count.into()]
}

fn put_text(data: &mut Vec<u8>, text: &str) {
    let bytes = text_bytes(text);
    let bytes = put_count(data, &bytes);
    data.extend(bytes);
}

/// Writes items with their number before them.
fn put_all<'a, T: 'a>(
    data: &mut Vec<u8>,
    items: impl ExactSizeIterator<Item = &'a T>,
    put: impl Fn(&mut Vec<u8>, &'a T),
) {
    let count = u32::try_from(items.len()).unwrap_or(u32::MAX);
    data.extend(count.to_le_bytes());
    items.take(count as usize).for_each(|item| put(data, item));
}

impl Change {
    /// How a record says it.
    fn number(self) -> u8 {
        match self {
            Self::New => 0,
            Self::Edited => 1,
            Self::Inherited => 2,
            Self::Removed => 3,
        }
    }
}

impl Property {
    fn write(&self, data: &mut Vec<u8>, number: &impl Fn(FormId) -> u32) {
        put_text(data, &self.name);
        data.extend([self.value.kind(), self.change.number()]);
        self.value.write(data, number);
    }
}

impl Value {
    /// What is added to the number of a type for a list of it.
    const LIST: u8 = 10;

    /// The number of its type in a record.
    fn kind(&self) -> u8 {
        match self {
            Self::None => 0,
            Self::Object(_) => 1,
            Self::Text(_) => 2,
            Self::Integer(_) => 3,
            Self::Number(_) => 4,
            Self::Bool(_) => 5,
            Self::Struct(_) => 7,
            // A list without anything in it is none at all.
            Self::List(values) => match values.first() {
                None | Some(Self::None | Self::List(_)) => 0,
                Some(first) => Self::LIST + first.kind(),
            },
        }
    }

    fn write(&self, data: &mut Vec<u8>, number: &impl Fn(FormId) -> u32) {
        match self {
            Self::None => {}
            Self::Object(object) => {
                let (form, alias) = object.map_or((0, None), |object| (number(object.form), object.alias));
                // The first is for a form or an alias. The other kinds of objects are only in the running game.
                data.extend([0, alias.unwrap_or(Object::NO_ALIAS)].map(u16::to_le_bytes).concat());
                data.extend(form.to_le_bytes());
            }
            Self::Text(text) => put_text(data, text),
            Self::Integer(value) => data.extend(value.to_le_bytes()),
            Self::Number(value) => data.extend(value.to_le_bytes()),
            Self::Bool(value) => data.push((*value).into()),
            Self::Struct(members) => put_all(data, members.iter(), |data, member| member.write(data, number)),
            Self::List(values) if self.kind() != 0 => {
                put_all(data, values.iter(), |data, value| value.write(data, number));
            }
            Self::List(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;

    use super::*;

    fn script(name: &str, change: Change, properties: Vec<Property>) -> Script {
        Script { name: Name::new(name), change, properties }
    }

    #[test]
    fn scripts_are_written_as_records_have_them() {
        let property = |name, value| Property { name: Name::new(name), change: Change::Edited, value };
        let object = Object { form: FormId(0x0200_0801), alias: None };
        let scripts = [script(
            "One",
            Change::New,
            vec![
                property("a", Value::Integer(7)),
                property("b", Value::List(vec![Value::Object(Some(object)), Value::Object(None)])),
                property("c", Value::List(Vec::new())),
            ],
        )];
        let expected = [
            &b"\x06\0\x02\0\x01\0\x03\0One\0\x03\0"[..],
            b"\x01\0a\x03\x01\x07\0\0\0",
            b"\x01\0b\x0b\x01\x02\0\0\0\0\0\xff\xff\x01\x08\0\x01\0\0\xff\xff\0\0\0\0",
            b"\x01\0c\0\x01",
        ]
        .concat();
        assert_eq!(write(&scripts, |form| form.0 & 0xff_ffff | 0x100_0000), expected);
        assert!(write(&[], |form| form.0).is_empty());
    }

    #[test]
    fn removed_scripts_are_not_found() {
        let base = ["One", "Two"].map(|name| script(name, Change::New, Vec::new()));
        let own = [script("one", Change::Removed, Vec::new()), script("Three", Change::New, Vec::new())];
        let names = |own, base| {
            let mut names = Vec::new();
            find(own, base, |script| {
                names.push(script.name.to_string());
                false
            });
            names
        };
        assert_eq!(names(&own, &base), ["Two", "Three"]);
        assert_eq!(names(&own, &[]), ["Three"]);
        assert_eq!(find(&own, &base, |_| true), Some(&base[1]));
    }
}
