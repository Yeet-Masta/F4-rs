//! Things of the game, as functions get them from scripts and give them back.
//!
//! Scripts keep a [`Handle`] of a thing for as long as they like. Before a function gets it, the world is asked whether
//! it is still there and of the right kind. If not, the function gets nothing, as if the script had given `None`.

use std::{fmt, marker::PhantomData};

use f4_core::name::Name;
use f4_forms::FormId;

use super::{Answer, Argument, Class, Reading, Value, ValueType};
use crate::{Handle, Surroundings};

/// The class of everything that has a place in the world.
const REFERENCE: &str = "ObjectReference";
/// The class of everything that plugins have.
const FORM: &str = "Form";
/// The class that all others extend.
const SCRIPT: &str = "ScriptObject";

/// Something that has a script of class `K`, or of one that extends it.
pub struct Object<K> {
    /// What it is.
    pub handle: Handle,
    class: PhantomData<fn() -> K>,
}

impl<K> Object<K> {
    /// The thing with this handle. Nobody checks whether it is a `K`.
    pub fn new(handle: Handle) -> Self {
        Self { handle, class: PhantomData }
    }
}

impl<K: Class> Object<K> {
    /// The thing with this handle, if it is a `K` and still there. An item in an inventory counts as the reference that
    /// it was before somebody took it, if the game still has that.
    fn find(handle: Handle, world: &dyn Surroundings) -> Option<Self> {
        if world.is_kind(handle, Name::new(K::NAME)) == Some(false) {
            return None;
        }
        let handle = match Carried::from_handle(handle) {
            Some(item) => Handle::Form(world.reference_of(item)?),
            None => handle,
        };
        world.is_there(handle).then(|| Self::new(handle))
    }
}

// Derived ones would need `K` to have the same trait.
impl<K> Clone for Object<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K> Copy for Object<K> {}

impl<K> PartialEq for Object<K> {
    fn eq(&self, other: &Self) -> bool {
        self.handle == other.handle
    }
}

impl<K> Eq for Object<K> {}

impl<K> fmt::Debug for Object<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.handle.fmt(f)
    }
}

/// An item that somebody carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Carried {
    /// Who carries it.
    pub owner: FormId,
    /// The number that the item has there. They begin at 1.
    pub item: u16,
}

impl Carried {
    /// What scripts call it.
    pub fn handle(self) -> Handle {
        Handle::Item { owner: self.owner, item: self.item }
    }

    fn from_handle(handle: Handle) -> Option<Self> {
        match handle {
            Handle::Item { owner, item } => Some(Self { owner, item }),
            Handle::Form(_) | Handle::Alias { .. } | Handle::Effect { .. } | Handle::InputLayer(_) => None,
        }
    }

    /// Whether there is somebody who can carry it. Nobody looks for the item.
    fn has_owner(self, world: &dyn Surroundings) -> bool {
        is_reference(Handle::Form(self.owner), world)
    }
}

fn is_reference(handle: Handle, world: &dyn Surroundings) -> bool {
    world.is_kind(handle, Name::new(REFERENCE)) == Some(true) && world.is_there(handle)
}

/// A reference in the world or an item in an inventory. Scripts call both an `ObjectReference`.
///
/// Only some functions of that class can be called on an item. For all others, take an [`Object`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReferenceOrItem {
    /// It has a place in the world.
    Reference(FormId),
    /// Somebody carries it.
    Item {
        /// The item.
        item: Carried,
        /// The reference that it was before somebody took it, if the game still has that.
        reference: Option<FormId>,
    },
}

impl ReferenceOrItem {
    fn find(handle: Handle, world: &dyn Surroundings) -> Option<Self> {
        if let Some(item) = Carried::from_handle(handle) {
            if !item.has_owner(world) {
                return None;
            }
            return Some(Self::Item { item, reference: world.reference_of(item) });
        }
        let Handle::Form(reference) = handle else { return None };
        is_reference(handle, world).then(|| match world.item_of(reference) {
            Some(item) => Self::Item { item, reference: Some(reference) },
            None => Self::Reference(reference),
        })
    }
}

/// A form, or an item in an inventory. Scripts call both a `Form`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FormOrItem {
    /// A form, which can be a reference in the world.
    Form(FormId),
    /// Somebody carries it.
    Item(Carried),
}

impl FormOrItem {
    fn find(handle: Handle, world: &dyn Surroundings) -> Option<Self> {
        if let Some(item) = Carried::from_handle(handle) {
            return item.has_owner(world).then_some(Self::Item(item));
        }
        let Handle::Form(form) = handle else { return None };
        world.is_there(handle).then(|| world.item_of(form).map_or(Self::Form(form), Self::Item))
    }
}

/// A script itself. Functions of `ScriptObject` need to know which one of those on a thing it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Scripted {
    /// What the script is on, or nothing if it is on nothing. Nobody checks whether that is still there.
    pub handle: Option<Handle>,
    /// The class of the script.
    pub class: Name,
}

/// What a method of class `K` can be called on. If there is no such thing any more, it is not called at all.
pub trait Receiver<K>: Sized {
    /// How the script is read.
    const READING: Reading;

    /// What the method gets.
    fn from_script(script: Scripted, world: &dyn Surroundings) -> Option<Self>;
}

impl<K: Class> Receiver<K> for Object<K> {
    const READING: Reading = Reading::Plain;

    fn from_script(script: Scripted, world: &dyn Surroundings) -> Option<Self> {
        Self::find(script.handle?, world)
    }
}

impl<K> Receiver<K> for ReferenceOrItem {
    const READING: Reading = Reading::MaybeCarried;

    fn from_script(script: Scripted, world: &dyn Surroundings) -> Option<Self> {
        Self::find(script.handle?, world)
    }
}

impl<K> Receiver<K> for Scripted {
    const READING: Reading = Reading::Script;

    fn from_script(script: Scripted, _: &dyn Surroundings) -> Option<Self> {
        Some(script)
    }
}

/// The handle of an object, or nothing for `None`. Anything else has the wrong type.
fn handle_of(value: &Value) -> Option<Option<Handle>> {
    match value {
        Value::None => Some(None),
        Value::Object { handle, .. } => Some(Some(*handle)),
        _ => None,
    }
}

fn object_value(handle: Option<Handle>, class: &str) -> Value {
    handle.map_or(Value::None, |handle| Value::Object { handle, class: Name::new(class) })
}

/// Scripts can always give nothing in the place of an object, so a function must be ready for it.
impl<K: Class> Argument for Option<Object<K>> {
    fn value_type() -> ValueType {
        ValueType::Object(Name::new(K::NAME))
    }

    fn from_value(value: Value, world: &dyn Surroundings) -> Option<Self> {
        handle_of(&value).map(|handle| handle.and_then(|handle| Object::find(handle, world)))
    }
}

impl<K: Class> Answer for Option<Object<K>> {
    fn value_type() -> ValueType {
        ValueType::Object(Name::new(K::NAME))
    }

    fn into_value(self) -> Value {
        object_value(self.map(|object| object.handle), K::NAME)
    }
}

impl Argument for Option<ReferenceOrItem> {
    const READING: Reading = Reading::MaybeCarried;

    fn value_type() -> ValueType {
        ValueType::Object(Name::new(REFERENCE))
    }

    fn from_value(value: Value, world: &dyn Surroundings) -> Option<Self> {
        handle_of(&value).map(|handle| handle.and_then(|handle| ReferenceOrItem::find(handle, world)))
    }
}

impl Answer for Option<ReferenceOrItem> {
    fn value_type() -> ValueType {
        ValueType::Object(Name::new(REFERENCE))
    }

    fn into_value(self) -> Value {
        let handle = self.map(|thing| match thing {
            ReferenceOrItem::Reference(reference) => Handle::Form(reference),
            ReferenceOrItem::Item { item, .. } => item.handle(),
        });
        object_value(handle, REFERENCE)
    }
}

impl Argument for Option<FormOrItem> {
    const READING: Reading = Reading::MaybeCarried;

    fn value_type() -> ValueType {
        ValueType::Object(Name::new(FORM))
    }

    fn from_value(value: Value, world: &dyn Surroundings) -> Option<Self> {
        handle_of(&value).map(|handle| handle.and_then(|handle| FormOrItem::find(handle, world)))
    }
}

impl Answer for Option<FormOrItem> {
    fn value_type() -> ValueType {
        ValueType::Object(Name::new(FORM))
    }

    fn into_value(self) -> Value {
        let handle = self.map(|thing| match thing {
            FormOrItem::Form(form) => Handle::Form(form),
            FormOrItem::Item(item) => item.handle(),
        });
        object_value(handle, FORM)
    }
}

/// A script that is on nothing cannot be given: it counts as nothing.
impl Argument for Option<Scripted> {
    const READING: Reading = Reading::Script;

    fn value_type() -> ValueType {
        ValueType::Object(Name::new(SCRIPT))
    }

    fn from_value(value: Value, _: &dyn Surroundings) -> Option<Self> {
        match value {
            Value::None => Some(None),
            Value::Object { handle, class } => Some(Some(Scripted { handle: Some(handle), class })),
            _ => None,
        }
    }
}

impl Answer for Option<Scripted> {
    fn value_type() -> ValueType {
        ValueType::Object(Name::new(SCRIPT))
    }

    fn into_value(self) -> Value {
        let script = self.and_then(|script| Some((script.handle?, script.class)));
        script.map_or(Value::None, |(handle, class)| Value::Object { handle, class })
    }
}
