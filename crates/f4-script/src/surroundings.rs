//! What the machine has to ask of whoever runs it.

use f4_core::name::Name;
use f4_formats::script::Script;
use f4_forms::FormId;

use crate::{Handle, class::FileProblem, value::Carried};

/// Why there is no script for a class.
#[derive(Debug, thiserror::Error)]
pub enum NoScript {
    /// There is no file.
    #[error("missing file")]
    Missing,
    /// The file is no compiled script.
    #[error(transparent)]
    Broken(#[from] FileProblem),
}

/// The world around scripts: where they come from, and what the things are that they are on.
///
/// The part of the game that functions work on has this too, so that the machine gets all with one borrow.
pub trait Surroundings {
    /// The compiled script of a class. It is asked for once for each class.
    ///
    /// # Errors
    ///
    /// If there is none, or if its [file](crate::class::read_script) is no script. The log then says which.
    fn script(&mut self, class: Name) -> Result<Script, NoScript>;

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

    /// Whether something is still there. Functions of the game get nothing in the place of what is gone. It is only asked
    /// about things of the right [kind](Self::is_kind), and never about an item in an inventory.
    fn is_there(&self, _handle: Handle) -> bool {
        true
    }

    /// The reference that an item was before somebody took it, if the game still has it. Most items have none.
    fn reference_of(&self, _item: Carried) -> Option<FormId> {
        None
    }

    /// The item that a reference is now, if somebody carries it. Scripts then know it as that item.
    fn item_of(&self, _reference: FormId) -> Option<Carried> {
        None
    }
}
