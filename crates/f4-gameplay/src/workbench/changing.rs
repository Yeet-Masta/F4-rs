//! Changing the parts of something that somebody carries, as scripts want it.

use f4_forms::{
    FormId, Forms, Link,
    instance::{Assembly, Attached, Buildable},
    part::Part,
};

use crate::inventory::{Inventory, Marks, Particulars, Stack};

/// What scripts do with the parts of a thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartChange {
    /// A part is put on, at one of several places with the same label. Without one, the thing only gets a list of parts.
    Attach(Option<Link<Part>>, u8),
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
    /// Whether its first stack is worn or held. Whoever has it has to take it off and put it on again to show it.
    ///
    /// As in the original, that stack need not be the one that changed.
    pub is_worn: bool,
    /// Whether the one that changed is one that cannot be taken off. That must not keep it from being shown.
    pub is_fixed: bool,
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
                // As in the original, something without places for parts has a list of them from now on, which is empty
                // unless the part is a collection of others.
                let buildable = Buildable::find(forms, object).unwrap_or(Buildable::NOTHING);
                let assembly = self.assembly.get_or_insert_default();
                part.is_none_or(|part| {
                    assembly.attach(Attached { part, index, rank: RANK, is_disabled: false }, buildable, forms)
                })
            }
            PartChange::Detach(part) => {
                let Some(assembly) = &mut self.assembly else { return true };
                let is_done = assembly.detach(part, Assembly::ANY_PLACE);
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
        let (is_done, is_fixed) = self.change_one(object, stack, forms, |stack| {
            (stack.particulars.change_parts(object, change, forms), stack.marks.contains(Marks::IS_FIXED))
        })?;
        let is_worn = self.get(object).and_then(|held| held.stacks().first()).is_some_and(Stack::is_worn);
        Some(Changed { object, is_done, is_worn, is_fixed })
    }

    /// The kind and the stack of the single thing that scripts know by this number.
    pub fn find_unique(&self, number: u16) -> Option<(FormId, usize)> {
        let has_number = |stack: &Stack| stack.particulars.unique.is_some_and(|unique| unique.number == number);
        self.held().iter().find_map(|held| Some((held.object(), held.stacks().iter().position(has_number)?)))
    }
}
