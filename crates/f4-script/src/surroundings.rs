//! What the machine has to ask of whoever runs it.

use f4_core::name::Name;
use f4_formats::script::Script;

use crate::Handle;

/// The world around scripts: where they come from, and what the things are that they are on.
///
/// The part of the game that functions work on has this too, so that the machine gets all with one borrow.
pub trait Surroundings {
    /// The compiled script of a class, or nothing if there is none. It is asked for once for each class.
    fn script(&mut self, class: Name) -> Option<Script>;

    /// What scripts see between the angle brackets when something that they are on becomes text.
    fn describe(&self, handle: Option<Handle>) -> String;

    /// Whether something is a `class`, such as an actor an `ObjectReference`. Nothing means that this is no class of the
    /// game, but one of a script. Then only the scripts that are on the thing count.
    fn is_kind(&self, handle: Handle, class: Name) -> Option<bool>;

    /// The class of the game that says most about a thing, such as `Actor`. Nobody can listen to the events of a thing
    /// whose class is not known.
    fn kind(&self, _handle: Handle) -> Option<Name> {
        None
    }
}
