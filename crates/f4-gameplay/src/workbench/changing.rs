//! Changing the parts of something that somebody carries, as scripts want it.

use f4_forms::{
    FormId, Forms, Link,
    instance::{Attached, Buildable},
    part::Part,
};

use crate::inventory::{Inventory, Marks, Particulars, Stack};

/// What scripts do with the parts of a thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartChange {
    /// A part is put on, at one of several places with the same label.
    Attach(Link<Part>, u8),
    /// A part is taken off, wherever it is.
    Detach(Link<Part>),
    /// All parts are taken off.
    DetachAll,
}

/// What came of changing something that somebody carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Changed {
    /// What it is.
    pub object: FormId,
    /// Whether it is as it should be now.
    pub is_done: bool,
    /// What the first stack of its kind is worn or held as, if it is. Whoever has it has to take it off and put it on
    /// again to show it, also if they cannot do so themselves: [`Marks::IS_FIXED`] says that.
    ///
    /// As in the original, that stack need not be the one that changed.
    pub worn: Option<Marks>,
}

impl Particulars {
    /// Changes the parts of a thing, and says whether it is as it should be now.
    ///
    /// Without its last part, it is like one that never had any. As in the original, one without any parts counts as
    /// done whatever was to be taken off, and if all parts go at once, or the last one, it keeps its name.
    pub fn change_parts(&mut self, object: FormId, change: PartChange, forms: &Forms) -> bool {
        /// How good parts are that come from scripts.
        const RANK: u8 = 1;

        let is_done = match change {
            PartChange::Attach(part, index) => {
                let Some(buildable) = Buildable::find(forms, object) else { return false };
                let part = Attached { part, index, rank: RANK, is_disabled: false };
                self.assembly.get_or_insert_default().attach(part, buildable, forms)
            }
            PartChange::Detach(part) => {
                let Some(assembly) = &mut self.assembly else { return true };
                let is_done = assembly.detach_anywhere(part);
                if is_done && assembly.parts.is_empty() {
                    self.assembly = None;
                }
                is_done
            }
            PartChange::DetachAll => {
                self.assembly = None;
                true
            }
        };
        if let Some(assembly) = &self.assembly {
            self.item.name_after_parts(object, assembly, forms);
        }
        is_done
    }
}

impl Inventory {
    /// Changes the parts of one thing of a stack. Gives nothing if there is no such stack.
    pub fn change_parts(&mut self, object: FormId, stack: usize, change: PartChange, forms: &Forms) -> Option<Changed> {
        let is_done =
            self.change_one(object, stack, forms, |stack| stack.particulars.change_parts(object, change, forms))?;
        let first = self.get(object).and_then(|held| held.stacks().first()).filter(|stack| stack.is_worn());
        Some(Changed { object, is_done, worn: first.map(|stack: &Stack| stack.marks) })
    }

    /// The kind and the stack of the single thing that scripts know by this number.
    pub fn find_unique(&self, number: u16) -> Option<(FormId, usize)> {
        let has_number = |stack: &Stack| stack.particulars.unique.is_some_and(|unique| unique.number == number);
        self.held().iter().find_map(|held| Some((held.object(), held.stacks().iter().position(has_number)?)))
    }
}
