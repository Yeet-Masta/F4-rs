//! Functions of `MiscObject`: junk, loose parts and caps.

use f4_script::{Call, Natives, Object, native::Severity};

use super::{
    Basics,
    classes::{Component, MiscObject},
    number,
};

/// Adds the functions of this class.
pub fn add_to<W: Basics>(natives: &mut Natives<W>) {
    natives.class::<MiscObject>().method("GetObjectComponentCount", component_count);
}

/// `int Function GetObjectComponentCount(Component akComponent) native`: how much of it one gets from taking this apart.
fn component_count<W: Basics>(
    call: &mut Call<'_>,
    world: &mut W,
    thing: Object<MiscObject>,
    component: Option<Object<Component>>,
) -> u32 {
    let Some(component) = component else {
        call.complain(Severity::Error, "Cannot check for a None component");
        return 0;
    };
    let thing = number(thing).and_then(|thing| world.forms().misc_items.get(thing));
    let components = thing.map_or(&[][..], |thing| &thing.data.components);
    // If it is there twice, the last one counts.
    components.iter().rev().find(|(other, _)| Some(other.id) == number(component)).map_or(0, |&(_, count)| count)
}
