//! The two functions of scripts that bring ragdolls into the world and out of it.

use f4_script::{Call, Handle, Natives, Object, Waiting};
use f4_world::ReferenceKey;

use crate::scripts::reference::{ObjectReference, Things};

/// What a script wants of the ragdoll of something.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Force {
    /// It takes part in the world: [`LimpBodies::show`](super::LimpBodies::show). In a cell without a world of physics, it
    /// goes instead, as in the original.
    Show,
    /// It does not: [`LimpBodies::hide`](super::LimpBodies::hide).
    Hide,
}

/// What the functions need of the game.
pub trait Ragdolls: Things {
    /// Notes down that something is done with the ragdoll of a thing [later](crate::scripts::later) in the frame, among the
    /// [changes](crate::scripts::later::Line::Changes). The script goes on after that. There is `None` if it has no room.
    fn put_off_ragdoll(&mut self, waiting: Waiting<()>, thing: ReferenceKey, force: Force) -> Option<Waiting<()>>;
}

/// Adds the functions of this file.
pub fn add_to<W: Ragdolls>(natives: &mut Natives<W>) {
    natives
        .class::<ObjectReference>()
        .method("ForceAddRagdollToWorld", force_add_ragdoll_to_world)
        .method("ForceRemoveRagdollFromWorld", force_remove_ragdoll_from_world);
}

/// `Function ForceAddRagdollToWorld() native`
fn force_add_ragdoll_to_world(
    call: &mut Call<'_>,
    world: &mut impl Ragdolls,
    thing: Object<ObjectReference>,
) -> Option<Waiting<()>> {
    put_off(call, world, thing, Force::Show)
}

/// `Function ForceRemoveRagdollFromWorld() native`
fn force_remove_ragdoll_from_world(
    call: &mut Call<'_>,
    world: &mut impl Ragdolls,
    thing: Object<ObjectReference>,
) -> Option<Waiting<()>> {
    put_off(call, world, thing, Force::Hide)
}

fn put_off(
    call: &mut Call<'_>,
    world: &mut impl Ragdolls,
    thing: Object<ObjectReference>,
    force: Force,
) -> Option<Waiting<()>> {
    let key = match thing.handle {
        Handle::Form(form) => world.references().key(form),
        Handle::Alias { .. } | Handle::Item { .. } | Handle::Effect { .. } | Handle::InputLayer(_) => None,
    };
    match key {
        Some(key) => world.put_off_ragdoll(call.waiting(), key, force),
        None => {
            let text = "Object Reference cannot be found, cannot add/remove ragdoll to world";
            call.complain(f4_script::native::Severity::Error, text.to_owned());
            Some(call.done(()))
        }
    }
}
