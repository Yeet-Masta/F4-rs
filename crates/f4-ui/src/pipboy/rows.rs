//! Lists in the movie that are made from lists in the tree.

use f4_core::name::Name;

use super::data::{self, Entry, Tree};
use crate::{
    movie::{Movie, Object, Value},
    objects,
};

/// What a member of an object in the tree is for the movie. What is not there is nothing.
pub fn shown(tree: &Tree, object: Entry, name: &str) -> Value {
    value(tree, object, name).map_or(Value::Undefined, Value::from)
}

/// The value of a member of an object in the tree.
pub fn value<'a>(tree: &'a Tree, object: Entry, name: &str) -> Option<&'a data::Value> {
    tree.value(tree.member(object, Name::new(name))?)
}

/// The items of a list that an object in the tree has.
pub fn items<'a>(tree: &'a Tree, object: Entry, name: &str) -> &'a [Entry] {
    tree.member(object, Name::new(name)).map_or(&[], |list| tree.items(list))
}

/// Changes a member of an object in the tree, if it has one with that name.
pub fn set(tree: &mut Tree, object: Entry, name: &str, value: impl Into<data::Value>) {
    if let Some(member) = tree.member(object, Name::new(name)) {
        tree.set(member, value);
    }
}

/// Makes an object of the movie with these members.
pub fn create(movie: &mut dyn Movie, members: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    let created = movie.create_object(None);
    if let Value::Object(object) = &created {
        for (name, value) in members {
            movie.set_member(object, name, value);
        }
    }
    created
}

/// The list that `info` has by this name, with nothing in it. It stays the same object, as the movie keeps it.
pub fn emptied(movie: &mut dyn Movie, info: &Object, name: &str) -> Option<Object> {
    let list = movie.member(info, name).object()?.clone();
    objects::clear(movie, &list);
    Some(list)
}
