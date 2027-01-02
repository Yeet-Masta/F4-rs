//! Copies values out of the machine and into it.

use f4_core::name::Name;

use super::Machine;
use crate::{
    Carried, Handle, Surroundings, Value, ValueType,
    class::{Type, class_of_struct},
    heap::{Array, Variable},
};

/// How many structs and arrays can be in each other. Compiled scripts never have more than two, but a file that was made
/// in another way can even have a struct in itself.
pub(super) const DEEPEST: u32 = 16;

impl Machine {
    /// A copy of a variable for the world outside. Objects that are on nothing mean nothing there.
    pub(super) fn value_of(&self, variable: &Variable) -> Value {
        self.copy_of(variable, DEEPEST)
    }

    fn copy_of(&self, variable: &Variable, depth: u32) -> Value {
        let Some(depth) = depth.checked_sub(1) else { return Value::None };
        let copy = match variable {
            Variable::None => None,
            &Variable::Object(_, object) => object.and_then(|object| {
                let object = self.heap.objects.get(object)?;
                Some(Value::Object { handle: object.handle?, class: self.classes.class(object.class).name })
            }),
            Variable::Text(text) => Some(Value::Text(text.clone())),
            &Variable::Integer(number) => Some(Value::Integer(number)),
            &Variable::Number(number) => Some(Value::Number(number)),
            &Variable::Bool(yes) => Some(Value::Bool(yes)),
            Variable::Any(value) => value.as_ref().map(|value| self.copy_of(value, depth)),
            &Variable::Struct(id, record) => record.and_then(|record| {
                let structure = self.classes.structure(id);
                let values = self.heap.records.get(record)?.iter().map(|value| self.copy_of(value, depth));
                let members = structure.members.iter().map(|member| member.name).zip(values).collect();
                Some(Value::Struct { name: structure.name, members })
            }),
            &Variable::Array(_, array) => array.and_then(|array| {
                let items = &self.heap.arrays.get(array)?.items;
                Some(Value::List(items.iter().map(|item| self.copy_of(item, depth)).collect()))
            }),
        };
        copy.unwrap_or_default()
    }

    /// A value from outside as a variable of a type, if it fits.
    pub(super) fn variable_from(
        &mut self,
        engine: &mut impl Surroundings,
        value: Value,
        kind: Type,
    ) -> Option<Variable> {
        Some(match (value, kind) {
            (Value::None, kind) if kind.can_be_none() || kind == Type::Any => Variable::empty(kind),
            (Value::Text(text), Type::Text) => Variable::Text(text),
            (Value::Integer(number), Type::Integer) => Variable::Integer(number),
            (Value::Number(number), Type::Number) => Variable::Number(number),
            (Value::Bool(yes), Type::Bool) => Variable::Bool(yes),
            (Value::Object { handle, class: own }, Type::Object(class)) => {
                let handle = match handle {
                    Handle::Form(form) => engine.item_of(form).map_or(handle, Carried::handle),
                    Handle::Alias { .. } | Handle::Item { .. } | Handle::Effect { .. } | Handle::InputLayer(_) => {
                        handle
                    }
                };
                // Which one of the scripts on a thing is meant matters for functions that give a `ScriptObject`.
                let own = if own == self.classes.class(class).name { None } else { self.find_class(engine, own) };
                let own = own.filter(|&own| self.classes.extends(own, class)).unwrap_or(class);
                Variable::Object(class, self.object_on(engine, handle, own))
            }
            (Value::Struct { name, members }, Type::Struct(id)) if self.classes.structure(id).name == name => {
                let record = self.heap.add_record(&self.classes, id);
                for (name, value) in members {
                    let members = &self.classes.structure(id).members;
                    let index = members.iter().position(|member| member.name == name)?;
                    let value = self.variable_from(engine, value, members[index].kind)?;
                    *self.heap.records.get_mut(record)?.get_mut(index)? = value;
                }
                Variable::Struct(id, Some(record))
            }
            (Value::List(values), Type::Array(element)) => {
                let items = values.into_iter().map(|value| self.variable_from(engine, value, element.into()));
                let items = items.collect::<Option<_>>()?;
                Variable::Array(element, Some(self.heap.arrays.insert(Array { element, items })))
            }
            (value, Type::Any) => {
                let kind = self.type_of(engine, &value)?;
                self.variable_from(engine, value, kind)?.into_any()
            }
            _ => return None,
        })
    }

    /// The type that a value from outside has by itself. Lists do not say what they are of.
    fn type_of(&mut self, engine: &mut impl Surroundings, value: &Value) -> Option<Type> {
        Some(match *value {
            Value::None => Type::None,
            Value::Object { class, .. } => Type::Object(self.find_class(engine, class)?),
            Value::Text(_) => Type::Text,
            Value::Integer(_) => Type::Integer,
            Value::Number(_) => Type::Number,
            Value::Bool(_) => Type::Bool,
            Value::Struct { name, .. } => {
                let class = class_of_struct(&name)?;
                self.find_class(engine, Name::new(class))?;
                Type::Struct(self.classes.find_struct(name)?)
            }
            Value::List(_) => return None,
        })
    }

    /// What functions of the game call a type.
    pub(super) fn value_type(&self, kind: Type) -> ValueType {
        match kind {
            Type::None => ValueType::None,
            Type::Object(class) => ValueType::Object(self.classes.class(class).name),
            Type::Text => ValueType::Text,
            Type::Integer => ValueType::Integer,
            Type::Number => ValueType::Number,
            Type::Bool => ValueType::Bool,
            Type::Any => ValueType::Any,
            Type::Struct(id) => ValueType::Struct(self.classes.structure(id).name),
            Type::Array(element) => ValueType::List(Box::new(self.value_type(Type::from(element)))),
        }
    }
}
