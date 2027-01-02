//! Writes scripts of forms as plugins have them, so that the game's own reader can take them.

use f4_core::name::Name;
use f4_forms::{
    FormId,
    script::{Change, Object, Property, Script, Value},
};

/// The place in the load order of the plugin that all forms here belong to. Only in the first one, no object stays none
/// when the original reads it, if a plugin has no masters.
pub const PLUGIN: u32 = 0;

/// A form of the plugin.
pub const fn form(number: u32) -> FormId {
    FormId(PLUGIN << 24 | number)
}

pub fn object(form: FormId) -> Value {
    Value::Object(Some(Object { form, alias: None }))
}

pub fn script(name: &str, change: Change, properties: Vec<Property>) -> Script {
    Script { name: Name::new(name), change, properties }
}

pub fn property(name: &str, change: Change, value: Value) -> Property {
    Property { name: Name::new(name), change, value }
}

/// The bytes of a `VMAD` field.
pub fn bytes(scripts: &[Script]) -> Vec<u8> {
    // The version, and how the numbers of forms are written.
    let mut data = vec![6, 0, 2, 0];
    data.extend((scripts.len() as u16).to_le_bytes());
    for script in scripts {
        write_text(&mut data, &script.name);
        data.push(change(script.change));
        data.extend((script.properties.len() as u16).to_le_bytes());
        script.properties.iter().for_each(|property| write_property(&mut data, property));
    }
    data
}

fn change(change: Change) -> u8 {
    match change {
        Change::New => 0,
        Change::Edited => 1,
        Change::Inherited => 2,
        Change::Removed => 3,
    }
}

fn write_text(data: &mut Vec<u8>, text: &str) {
    data.extend((text.len() as u16).to_le_bytes());
    data.extend(text.as_bytes());
}

fn write_property(data: &mut Vec<u8>, property: &Property) {
    write_text(data, &property.name);
    data.extend([kind(&property.value), change(property.change)]);
    write_value(data, &property.value);
}

fn kind(value: &Value) -> u8 {
    match value {
        Value::None => 0,
        Value::Object(_) => 1,
        Value::Text(_) => 2,
        Value::Integer(_) => 3,
        Value::Number(_) => 4,
        Value::Bool(_) => 5,
        Value::Struct(_) => 7,
        Value::List(items) => 10 + kind(&items[0]),
    }
}

fn write_value(data: &mut Vec<u8>, value: &Value) {
    match value {
        Value::None => {}
        Value::Object(object) => {
            let (form, alias) = object.map_or((0, None), |object| (object.form.0 & 0x00ff_ffff, object.alias));
            data.extend([0, 0]);
            data.extend(alias.unwrap_or(u16::MAX).to_le_bytes());
            data.extend(form.to_le_bytes());
        }
        Value::Text(text) => write_text(data, text),
        Value::Integer(number) => data.extend(number.to_le_bytes()),
        Value::Number(number) => data.extend(number.to_le_bytes()),
        &Value::Bool(yes) => data.push(yes.into()),
        Value::Struct(members) => {
            data.extend((members.len() as u32).to_le_bytes());
            members.iter().for_each(|member| write_property(data, member));
        }
        Value::List(items) => {
            data.extend((items.len() as u32).to_le_bytes());
            items.iter().for_each(|item| write_value(data, item));
        }
    }
}
