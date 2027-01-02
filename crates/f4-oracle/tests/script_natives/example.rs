//! Functions of `RefCollectionAlias`, as an example of a file for a class: they work on one list in the made-up world.
//!
//! Each function has its line from the script above it. What scripts see follows from the types in Rust, and
//! `a_class_fits_the_game` compares it with the executable.

use f4_forms::FormId;
use f4_script::{Call, Class, Handle, Natives, Object};

use super::world::World;

/// `Scriptname RefCollectionAlias extends Alias Native Hidden`
pub enum RefCollectionAlias {}

impl Class for RefCollectionAlias {
    const NAME: &'static str = "RefCollectionAlias";
}

/// `Scriptname ObjectReference extends Form Native Hidden`
pub enum ObjectReference {}

impl Class for ObjectReference {
    const NAME: &'static str = "ObjectReference";
}

type Collection = Object<RefCollectionAlias>;
type Reference = Object<ObjectReference>;

/// Adds the functions of this class.
pub fn add_to(natives: &mut Natives<World>) {
    natives
        .class::<RefCollectionAlias>()
        .method("AddRef", add)
        .method("Find", find)
        .method("GetAt", get_at)
        .method("GetCount", count)
        .method("RemoveAll", remove_all)
        .method("RemoveRef", remove)
        .immediate(&["AddRef", "Find", "GetAt", "GetCount", "RemoveAll", "RemoveRef"]);
}

fn form(reference: Option<Reference>) -> Option<FormId> {
    match reference?.handle {
        Handle::Form(form) => Some(form),
        Handle::Alias { .. } | Handle::Item { .. } | Handle::Effect { .. } | Handle::InputLayer(_) => None,
    }
}

/// `Function AddRef(ObjectReference akNewRef) native`
fn add(_: &mut Call<'_>, world: &mut World, _: Collection, reference: Option<Reference>) {
    world.collection.extend(form(reference));
}

/// `int Function Find(ObjectReference akFindRef) native`, which gives -1 if it is not in there.
fn find(_: &mut Call<'_>, world: &mut World, _: Collection, reference: Option<Reference>) -> i32 {
    let place = world.collection.iter().position(|&other| Some(other) == form(reference));
    place.and_then(|place| i32::try_from(place).ok()).unwrap_or(-1)
}

/// `ObjectReference Function GetAt(int aiIndex) native`
fn get_at(_: &mut Call<'_>, world: &mut World, _: Collection, index: u32) -> Option<Reference> {
    world.collection.get(index as usize).map(|&reference| Object::new(Handle::Form(reference)))
}

/// `int Function GetCount() native`
fn count(_: &mut Call<'_>, world: &mut World, _: Collection) -> u32 {
    u32::try_from(world.collection.len()).unwrap_or(u32::MAX)
}

/// `Function RemoveAll() native`
fn remove_all(_: &mut Call<'_>, world: &mut World, _: Collection) {
    world.collection.clear();
}

/// `Function RemoveRef(ObjectReference akRemoveRef) native`
fn remove(_: &mut Call<'_>, world: &mut World, _: Collection, reference: Option<Reference>) {
    world.collection.retain(|&other| Some(other) != form(reference));
}
