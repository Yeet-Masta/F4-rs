//! Changes values from one type into another.

use f4_core::name::Name;

use super::{Execution, Machine, text};
use crate::{
    Handle, Surroundings,
    class::{ClassId, Element, Type, class_of_struct, element_name, plain_type},
    heap::{Array, ArrayId, ObjectId, Variable},
    report::Problem,
};

/// A number closer to 0 than this counts as 0.
pub(super) const ALMOST_ZERO: f32 = 0.0001;

impl Machine {
    /// Whether a value means yes.
    pub(super) fn is_true(&self, value: &Variable) -> bool {
        match value {
            Variable::None => false,
            Variable::Object(_, object) => object.is_some(),
            Variable::Text(text) => !text.is_empty(),
            &Variable::Integer(number) => number != 0,
            Variable::Number(number) => number.abs() >= ALMOST_ZERO,
            &Variable::Bool(yes) => yes,
            Variable::Any(value) => value.as_ref().is_some_and(|value| self.is_true(value)),
            Variable::Struct(_, record) => record.is_some(),
            &Variable::Array(_, array) => {
                array.and_then(|array| self.heap.arrays.get(array)).is_some_and(|array| !array.items.is_empty())
            }
        }
    }

    /// The object that a cast to a class gives: the same one, or another script on the same thing.
    pub(super) fn cast_object(
        &mut self,
        engine: &mut impl Surroundings,
        id: ObjectId,
        class: ClassId,
    ) -> Option<ObjectId> {
        let object = self.heap.objects.get(id)?;
        if self.classes.extends(object.class, class) {
            return Some(id);
        }
        self.object_on(engine, object.handle?, class)
    }

    /// The script of a class on a thing of the game. If the class is one of the game and the thing of that kind, it gets
    /// one when it is asked for the first time.
    pub(super) fn object_on(
        &mut self,
        engine: &mut impl Surroundings,
        handle: Handle,
        class: ClassId,
    ) -> Option<ObjectId> {
        let name = self.classes.class(class).name;
        let is_kind = engine.is_kind(handle, name);
        if let Some(found) = self.attached(handle, class, is_kind.is_none()) {
            return Some(found);
        }
        if is_kind != Some(true) {
            return None;
        }
        // Its class is linked by now.
        let class = self.find_class(engine, name)?;
        let object = self.make(class);
        self.begin_init(object);
        self.bind(object, handle);
        Some(object)
    }

    /// The first script on a thing that is a `class` or extends it. Scripts whose variables never change come last, and
    /// count only if `with_const` says so or if `class` is their own.
    pub(super) fn attached(&self, handle: Handle, class: ClassId, with_const: bool) -> Option<ObjectId> {
        let mut constant = None;
        for &id in self.objects_on(handle) {
            let Some(object) = self.heap.objects.get(id) else { continue };
            if !self.classes.extends(object.class, class) {
                continue;
            }
            if !self.classes.class(object.class).is_const {
                return Some(id);
            }
            constant = Some((id, object.class));
        }
        constant.filter(|&(_, own)| with_const || own == class).map(|(id, _)| id)
    }
}

impl<E: Surroundings> Execution<'_, E> {
    pub(super) fn is_true(&self, value: &Variable) -> bool {
        self.machine.is_true(value)
    }

    /// A value as another type. What cannot be changed becomes nothing, and the log says so.
    pub(super) fn cast(&mut self, value: &Variable, kind: Type) -> Variable {
        let (result, is_cast) = self.try_cast(value, kind);
        if !is_cast {
            let classes = &self.machine.classes;
            let (from, to) = (classes.type_name(value.kind()), classes.type_name(kind));
            self.complain(Problem::Cast { from, to });
        }
        result
    }

    /// A value as another type, and whether that is possible. If not, there can still be a type for the nothing.
    fn try_cast(&mut self, value: &Variable, kind: Type) -> (Variable, bool) {
        if value.kind() == kind {
            return (value.clone(), true);
        }
        if let Variable::Any(inner) = value {
            // Whatever goes wrong here, nobody is told.
            let inner = inner.as_deref().unwrap_or(&Variable::None);
            return (self.try_cast(inner, kind).0, true);
        }
        let nothing = Variable::empty(kind);
        match kind {
            Type::None => (Variable::None, true),
            Type::Object(class) => match *value {
                Variable::None => (nothing, true),
                Variable::Object(_, object) => {
                    let object = object.and_then(|object| self.machine.cast_object(self.engine, object, class));
                    (Variable::Object(class, object), true)
                }
                _ => (nothing, false),
            },
            Type::Struct(_) => (nothing, *value == Variable::None),
            Type::Text => (Variable::Text(self.machine.text_of(self.engine, value).into()), true),
            Type::Integer => match value {
                Variable::Text(text) => (Variable::Integer(text::whole_number(text)), true),
                &Variable::Number(number) => (Variable::Integer(truncated(number)), true),
                &Variable::Bool(yes) => (Variable::Integer(yes.into()), true),
                _ => (Variable::None, false),
            },
            Type::Number => match value {
                Variable::Text(text) => (Variable::Number(text::number(text)), true),
                // As close as a number of 32 bits can be.
                &Variable::Integer(number) => (Variable::Number(number as f32), true),
                &Variable::Bool(yes) => (Variable::Number(yes.into()), true),
                _ => (Variable::None, false),
            },
            Type::Bool => (Variable::Bool(self.is_true(value)), true),
            Type::Any => match value {
                Variable::Array(..) => (Variable::None, false),
                value => (value.clone().into_any(), true),
            },
            Type::Array(element) => match *value {
                Variable::None => (nothing, true),
                Variable::Array(_, array) => (self.cast_array(array, element), true),
                _ => (Variable::None, false),
            },
        }
    }

    /// An array with the items of another one as another type. An empty array becomes none at all.
    fn cast_array(&mut self, array: Option<ArrayId>, element: Element) -> Variable {
        let items = array.and_then(|array| self.machine.heap.arrays.get(array)).map(|array| array.items.clone());
        let Some(items) = items.filter(|items| !items.is_empty()) else { return Variable::Array(element, None) };
        let items = items.iter().map(|item| self.cast(item, element.into())).collect();
        Variable::Array(element, Some(self.machine.heap.arrays.insert(Array { element, items })))
    }

    /// Whether a value is of the type with this name.
    pub(super) fn is_type(&mut self, value: &Variable, name: Name) -> bool {
        let Some(kind) = self.find_type(name) else {
            self.complain(Problem::UnknownType(name));
            return false;
        };
        self.is(value, kind)
    }

    /// The type with this name. A class can be linked only now, as nothing else may have named it.
    fn find_type(&mut self, name: Name) -> Option<Type> {
        let (element, is_array) = element_name(&name);
        if let Some(kind) = plain_type(element, is_array) {
            return Some(kind);
        }
        let found = if let Some(class) = class_of_struct(element) {
            // A struct can be used also if its class cannot.
            self.machine.find_class(self.engine, Name::new(class));
            let id = self.machine.classes.find_struct(Name::new(element))?;
            self.machine.classes.is_struct_linked(id).then_some(Element::Struct(id))?
        } else {
            Element::Object(self.machine.find_class(self.engine, Name::new(element))?)
        };
        Some(if is_array { Type::Array(found) } else { found.into() })
    }

    fn is(&mut self, value: &Variable, kind: Type) -> bool {
        if value.kind() == kind {
            return true;
        }
        match (value, kind) {
            (Variable::Any(inner), _) => self.is(inner.as_deref().unwrap_or(&Variable::None), kind),
            (&Variable::Array(_, array), Type::Array(element)) => {
                let array = array.and_then(|array| self.machine.heap.arrays.get(array));
                let items = array.map(|array| array.items.clone()).unwrap_or_default();
                !items.is_empty() && items.iter().all(|item| self.is(item, element.into()))
            }
            (Variable::None, Type::Object(_) | Type::Struct(_)) => true,
            (&Variable::Object(_, Some(object)), Type::Object(class)) => self.can_cast(object, class),
            // Without an object, it could still be one.
            (&Variable::Object(own, None), Type::Object(class)) => {
                let classes = &self.machine.classes;
                classes.extends(own, class) || classes.extends(class, own)
            }
            _ => false,
        }
    }

    /// Whether a cast of an object to a class gives something.
    fn can_cast(&self, id: ObjectId, class: ClassId) -> bool {
        let Some(object) = self.machine.heap.objects.get(id) else { return false };
        let is_on = |handle| {
            self.machine.attached(handle, class, true).is_some()
                || self.engine.is_kind(handle, self.machine.classes.class(class).name) == Some(true)
        };
        self.machine.classes.extends(object.class, class) || object.handle.is_some_and(is_on)
    }
}

/// A number without what comes after the point. What does not fit, and no number at all, becomes the lowest one, as
/// processors do it.
fn truncated(number: f32) -> i32 {
    /// The lowest number that is too high, which is exact here.
    const TOO_HIGH: f32 = 2_147_483_648.0;
    if (-TOO_HIGH..TOO_HIGH).contains(&number) { number as i32 } else { i32::MIN }
}

#[cfg(test)]
mod tests {
    use super::truncated;

    #[test]
    fn numbers_that_do_not_fit_become_the_lowest() {
        let cases = [
            (2.9, 2),
            (-2.9, -2),
            (2_147_483_500.0, 2_147_483_520),
            (-2_147_483_648.0, i32::MIN),
            (2_147_483_648.0, i32::MIN),
            (-3e9, i32::MIN),
            (f32::INFINITY, i32::MIN),
            (f32::NAN, i32::MIN),
        ];
        for (number, whole) in cases {
            assert_eq!(truncated(number), whole, "{number}");
        }
    }
}
