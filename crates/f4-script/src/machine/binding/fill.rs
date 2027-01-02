//! Sets properties to what forms say.

use f4_core::name::Name;
use f4_forms::script::{Change, Property as Given, Value};

use super::{BindProblem, Place, Refusal, Skip, Start};
use crate::{
    Handle, Surroundings,
    class::{ClassId, Element, StructId, Type},
    heap::{Array, ObjectId, Variable},
    machine::{
        Machine,
        calls::{Arguments, Called},
        stack::Purpose,
    },
    report::Report,
};

/// A value that is set, and the script that gets it, for the log.
#[derive(Clone, Copy)]
struct Target {
    property: Name,
    class: Name,
    handle: Option<Handle>,
    place: Place,
}

/// How a property can be set.
struct Way {
    kind: Type,
    can_write: bool,
    /// The place of its variable. Without one, a function does it.
    variable: Option<usize>,
    is_const: bool,
}

impl Machine {
    /// Sets the properties of an object that was just made, and then lets its `OnInit` run.
    pub(super) fn fill(&mut self, surroundings: &mut impl Surroundings, id: ObjectId, start: &Start) {
        let values = self.values_for(surroundings, id, start, false);
        let setters = self.set_values(id, values);
        let Some(object) = self.heap.objects.get_mut(id) else { return };
        object.unset_properties = setters;
        if setters == 0 {
            self.begin_init(id);
        }
    }

    /// Sets the variables of an object that never change, as plugins can have other values for them than when the object
    /// was made.
    pub(super) fn refresh(&mut self, surroundings: &mut impl Surroundings, id: ObjectId, start: &Start) {
        let values = self.values_for(surroundings, id, start, true);
        self.set_values(id, values);
        if let Some(object) = self.heap.objects.get_mut(id) {
            // As in the original: an object that still waits for a function to set a property can lose its `OnInit`.
            let count = u32::try_from(start.properties.len()).unwrap_or(u32::MAX);
            object.unset_properties = object.unset_properties.saturating_sub(count);
        }
    }

    /// The values that fit the properties of an object. What does not fit is in the log.
    fn values_for(
        &mut self,
        surroundings: &mut impl Surroundings,
        id: ObjectId,
        start: &Start,
        only_const: bool,
    ) -> Vec<(Name, Variable)> {
        let Some((class, handle)) = self.heap.objects.get(id).map(|object| (object.class, object.handle)) else {
            return Vec::new();
        };
        let mut values = Vec::new();
        for &Given { name: property, change, ref value } in &start.properties {
            if change == Change::Removed {
                continue;
            }
            let way = self.way(class, property);
            if only_const && !way.as_ref().is_some_and(|way| way.is_const) {
                continue;
            }
            let Some(way) = way else {
                let problem = BindProblem::NoProperty { property, class: start.class, target: handle };
                self.log.push(Report::Bind(problem));
                continue;
            };
            let target = Target { property, class: start.class, handle, place: Place::Property };
            if let Some(value) = self.value_for(surroundings, target, value, way.kind) {
                values.push((property, value));
            }
        }
        values
    }

    /// Sets properties. Returns how many of them functions have to set, which begin in the next update.
    fn set_values(&mut self, id: ObjectId, values: Vec<(Name, Variable)>) -> u32 {
        let mut setters = 0;
        for (property, value) in values {
            let Some((class, is_valid)) = self.heap.objects.get(id).map(|object| (object.class, object.is_valid))
            else {
                return setters;
            };
            let Some(way) = self.way(class, property) else { continue };
            let skip = if !way.can_write {
                Skip::ReadOnly
            } else if let Some(place) = way.variable {
                let object = self.heap.objects.get_mut(id).filter(|_| is_valid);
                if let Some(variable) = object.and_then(|object| object.variables.get_mut(place)) {
                    *variable = value;
                    continue;
                }
                Skip::BrokenObject
            } else {
                let called = Called::Set { object: Some(id), property };
                self.start(called, Arguments::Inside(vec![value]), Purpose::Property);
                setters += 1;
                continue;
            };
            let class = self.classes.class(class).name;
            self.log.push(Report::Bind(BindProblem::Skipped { property, class, skip }));
        }
        setters
    }

    fn way(&self, class: ClassId, name: Name) -> Option<Way> {
        let (owner, property) = self.classes.property(class, name)?;
        let variable = property.variable.and_then(|place| self.classes.variable_at(owner, place));
        Some(Way {
            kind: property.kind,
            can_write: property.can_write,
            variable: property.variable,
            is_const: variable.is_some_and(|variable| variable.is_const),
        })
    }

    /// The value of a form as one of a script. Gives nothing if it does not fit.
    fn value_for(
        &mut self,
        surroundings: &mut impl Surroundings,
        target: Target,
        value: &Value,
        kind: Type,
    ) -> Option<Variable> {
        let refusal = match (value, kind) {
            (Value::Text(text), Type::Text) => return Some(Variable::Text(text.as_str().into())),
            (&Value::Integer(number), Type::Integer) => return Some(Variable::Integer(number)),
            (&Value::Number(number), Type::Number) => return Some(Variable::Number(number)),
            (&Value::Bool(yes), Type::Bool) => return Some(Variable::Bool(yes)),
            (Value::Object(None), Type::Object(class)) => return Some(Variable::Object(class, None)),
            (&Value::Object(Some(object)), Type::Object(class)) => {
                match self.object_for(surroundings, object.into(), class) {
                    Ok(object) => return Some(Variable::Object(class, Some(object))),
                    Err(refusal) => refusal,
                }
            }
            (Value::Struct(members), Type::Struct(id)) => {
                if self.classes.is_struct_linked(id) {
                    return self.struct_for(surroundings, target, members, id);
                }
                Refusal::Struct(self.classes.structure(id).name)
            }
            (Value::List(items), Type::Array(element)) if has_items_for(items, element) => {
                let target = Target { place: Place::Item, ..target };
                let items = items.iter().map(|item| self.value_for(surroundings, target, item, element.into()));
                let items = items.collect::<Option<_>>()?;
                return Some(Variable::Array(element, Some(self.heap.arrays.insert(Array { element, items }))));
            }
            _ => Refusal::Type,
        };
        self.refuse(target, refusal);
        None
    }

    fn struct_for(
        &mut self,
        surroundings: &mut impl Surroundings,
        target: Target,
        members: &[Given],
        id: StructId,
    ) -> Option<Variable> {
        let record = self.heap.add_record(&self.classes, id);
        for &Given { name: member, ref value, .. } in members {
            let structure = self.classes.structure(id);
            let Some(index) = structure.members.iter().position(|field| field.name == member) else {
                let structure = structure.name;
                self.refuse(target, Refusal::NoMember { member, structure });
                continue;
            };
            let kind = structure.members[index].kind;
            let value = self.value_for(surroundings, Target { place: Place::Member, ..target }, value, kind)?;
            *self.heap.records.get_mut(record)?.get_mut(index)? = value;
        }
        Some(Variable::Struct(id, Some(record)))
    }

    /// The script of a class on a thing that a property names. If the class is one of the game, the thing can get it now.
    fn object_for(
        &mut self,
        surroundings: &mut impl Surroundings,
        handle: Handle,
        class: ClassId,
    ) -> Result<ObjectId, Refusal> {
        if let Some(found) = self.attached(handle, class, false) {
            return Ok(found);
        }
        let name = self.classes.class(class).name;
        if surroundings.is_kind(handle, name) != Some(true) {
            return Err(Refusal::Object(handle));
        }
        self.object_on(surroundings, handle, class).ok_or(Refusal::BrokenObject(name))
    }

    fn refuse(&mut self, target: Target, refusal: Refusal) {
        let Target { property, class, handle, place } = target;
        self.log.push(Report::Bind(BindProblem::Value { place, property, class, target: handle, refusal }));
    }
}

/// Whether a list is one for an array of this type. All items of a list have the same type.
fn has_items_for(items: &[Value], element: Element) -> bool {
    items.first().is_some_and(|item| {
        matches!(
            (item, element),
            (Value::Object(_), Element::Object(_))
                | (Value::Text(_), Element::Text)
                | (Value::Integer(_), Element::Integer)
                | (Value::Number(_), Element::Number)
                | (Value::Bool(_), Element::Bool)
                | (Value::Struct(_), Element::Struct(_))
        )
    })
}
