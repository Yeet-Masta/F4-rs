//! What variables of scripts have, and the objects, arrays and structs that they share.

use std::sync::Arc;

use f4_core::name::Name;
use slotmap::{SecondaryMap, SlotMap, new_key_type};

use crate::{
    Handle,
    class::{ClassId, Classes, Element, Operand, StructId, Type},
};

new_key_type! {
    /// A script on something, in a [`Machine`](crate::Machine).
    pub struct ObjectId;

    /// An array.
    pub(crate) struct ArrayId;

    /// A struct with its values.
    pub(crate) struct RecordId;
}

/// What a variable has. It always knows its type, also if there is nothing in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Variable {
    #[default]
    None,
    /// The class is what the variable is for. That of the object can extend it.
    Object(ClassId, Option<ObjectId>),
    Text(Arc<str>),
    Integer(i32),
    Number(f32),
    Bool(bool),
    /// Anything but an array. It is never another one of these.
    Any(Option<Box<Self>>),
    Struct(StructId, Option<RecordId>),
    Array(Element, Option<ArrayId>),
}

impl Variable {
    /// What a variable of a type has at the start.
    pub fn empty(kind: Type) -> Self {
        match kind {
            Type::None => Self::None,
            Type::Object(class) => Self::Object(class, None),
            Type::Text => Self::Text(Arc::default()),
            Type::Integer => Self::Integer(0),
            Type::Number => Self::Number(0.0),
            Type::Bool => Self::Bool(false),
            Type::Any => Self::Any(None),
            Type::Struct(id) => Self::Struct(id, None),
            Type::Array(element) => Self::Array(element, None),
        }
    }

    /// What a variable of a class or struct has at the start.
    pub fn start(kind: Type, start: Option<&Operand>) -> Self {
        match start {
            Some(Operand::Text(text)) => Self::Text(Arc::clone(text)),
            Some(&Operand::Integer(number)) => Self::Integer(number),
            Some(&Operand::Number(number)) => Self::Number(number),
            Some(&Operand::Bool(yes)) => Self::Bool(yes),
            Some(Operand::None | Operand::Variable(_)) | None => Self::empty(kind),
        }
    }

    /// Its type.
    pub fn kind(&self) -> Type {
        match *self {
            Self::None => Type::None,
            Self::Object(class, _) => Type::Object(class),
            Self::Text(_) => Type::Text,
            Self::Integer(_) => Type::Integer,
            Self::Number(_) => Type::Number,
            Self::Bool(_) => Type::Bool,
            Self::Any(_) => Type::Any,
            Self::Struct(id, _) => Type::Struct(id),
            Self::Array(element, _) => Type::Array(element),
        }
    }

    /// Whether there is nothing in it. Text and numbers always have something.
    pub fn is_none(&self) -> bool {
        match self {
            Self::None | Self::Object(_, None) | Self::Any(None) | Self::Struct(_, None) | Self::Array(_, None) => true,
            Self::Object(..)
            | Self::Any(_)
            | Self::Struct(..)
            | Self::Array(..)
            | Self::Text(_)
            | Self::Integer(_)
            | Self::Number(_)
            | Self::Bool(_) => false,
        }
    }

    /// A variable that can have anything, with a copy of this.
    pub fn into_any(self) -> Self {
        match self {
            Self::Any(_) => self,
            Self::None => Self::Any(None),
            value => Self::Any(Some(Box::new(value))),
        }
    }
}

/// An object: a script on something.
#[derive(Debug)]
pub(crate) struct Object {
    pub class: ClassId,
    /// What it is on.
    pub handle: Option<Handle>,
    pub state: Name,
    /// Those of parents come first.
    pub variables: Vec<Variable>,
    /// Whether its class and all that it extends can be used. Otherwise it cannot do anything.
    pub is_valid: bool,
}

/// The items of an array. All have the same type at first, but a cast can leave nothing in the place of one.
#[derive(Debug)]
pub(crate) struct Array {
    pub element: Element,
    pub items: Vec<Variable>,
}

/// A variable that a step can change.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Location {
    /// One of a function that runs.
    Local(usize),
    /// One of an object.
    Member(ObjectId, usize),
    /// An item of an array.
    Item(ArrayId, usize),
    /// A member of a struct.
    Field(RecordId, usize),
}

/// All objects, arrays and structs.
///
/// Scripts share arrays and structs, and nobody says when the last one is done with them. So [`sweep`](Self::sweep)
/// frees what cannot be reached any more.
#[derive(Debug)]
pub(crate) struct Heap {
    pub objects: SlotMap<ObjectId, Object>,
    pub arrays: SlotMap<ArrayId, Array>,
    pub records: SlotMap<RecordId, Vec<Variable>>,
    /// With more arrays and structs than this, it is worth looking for some to free.
    enough: usize,
}

/// With fewer arrays and structs than this, looking for some to free takes longer than it is worth.
const FEW: usize = 4096;

impl Default for Heap {
    fn default() -> Self {
        Self { objects: SlotMap::default(), arrays: SlotMap::default(), records: SlotMap::default(), enough: FEW }
    }
}

impl Heap {
    /// A new struct, whose members have what they begin with.
    pub fn add_record(&mut self, classes: &Classes, id: StructId) -> RecordId {
        let members = &classes.structure(id).members;
        self.records.insert(members.iter().map(|member| Variable::start(member.kind, member.start.as_ref())).collect())
    }

    /// Whether it is time to [free](Self::sweep) some.
    pub fn is_crowded(&self) -> bool {
        self.arrays.len() + self.records.len() > self.enough
    }

    /// Frees all arrays and structs that neither objects nor these variables lead to.
    pub fn sweep<'a>(&mut self, variables: impl IntoIterator<Item = &'a Variable>) {
        let mut reached = Reached::default();
        variables.into_iter().for_each(|variable| reached.add(variable));
        self.objects.values().flat_map(|object| &object.variables).for_each(|variable| reached.add(variable));
        while let Some(next) = reached.open.pop() {
            let inside = match next {
                Shared::Array(id) => self.arrays.get(id).map(|array| &array.items),
                Shared::Record(id) => self.records.get(id),
            };
            inside.into_iter().flatten().for_each(|variable| reached.add(variable));
        }
        self.arrays.retain(|id, _| reached.arrays.contains_key(id));
        self.records.retain(|id, _| reached.records.contains_key(id));
        self.enough = FEW.max(2 * (self.arrays.len() + self.records.len()));
    }
}

/// What can still be used.
#[derive(Default)]
struct Reached {
    arrays: SecondaryMap<ArrayId, ()>,
    records: SecondaryMap<RecordId, ()>,
    /// Those whose variables have not been looked at.
    open: Vec<Shared>,
}

/// Something that several variables can have.
enum Shared {
    Array(ArrayId),
    Record(RecordId),
}

impl Reached {
    fn add(&mut self, variable: &Variable) {
        match variable {
            &Variable::Array(_, Some(id)) => {
                if self.arrays.insert(id, ()).is_none() {
                    self.open.push(Shared::Array(id));
                }
            }
            &Variable::Struct(_, Some(id)) => {
                if self.records.insert(id, ()).is_none() {
                    self.open.push(Shared::Record(id));
                }
            }
            Variable::Any(Some(value)) => self.add(value),
            // Objects stay for as long as the machine.
            Variable::None
            | Variable::Object(..)
            | Variable::Text(_)
            | Variable::Integer(_)
            | Variable::Number(_)
            | Variable::Bool(_)
            | Variable::Any(None)
            | Variable::Struct(_, None)
            | Variable::Array(_, None) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Array, Heap, Variable};
    use crate::class::Element;

    #[test]
    fn what_cannot_be_reached_goes_away() {
        let mut heap = Heap::default();
        let mut add = |items| heap.arrays.insert(Array { element: Element::Any, items });
        let inner = add(vec![Variable::Integer(1)]);
        let inner = Variable::Array(Element::Any, Some(inner));
        let outer = add(vec![Variable::None, inner.clone().into_any()]);
        add(vec![inner]);
        let circle = add(Vec::new());
        let in_itself = Variable::Array(Element::Any, Some(circle));
        heap.arrays[circle].items.push(in_itself);
        assert_eq!(heap.arrays.len(), 4);

        let variable = Variable::Array(Element::Any, Some(outer));
        heap.sweep([&variable]);
        assert_eq!(heap.arrays.len(), 2);
        assert!(heap.arrays.contains_key(outer));
        heap.sweep([]);
        assert!(heap.arrays.is_empty());
    }
}
