//! Numbers for the forms that the game makes while it runs.

use std::collections::BTreeSet;

use crate::FormId;

/// Gives numbers to the forms that the game makes, such as thrown grenades and weapons with other parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MadeNumbers {
    /// The number to try next.
    pub next: FormId,
    /// Numbers of forms that are gone, of which the last one is given out first.
    pub released: Vec<FormId>,
    /// Numbers of forms that exist, but are not loaded. Saves have a list of them.
    pub reserved: BTreeSet<FormId>,
}

impl Default for MadeNumbers {
    fn default() -> Self {
        Self { next: Self::FIRST, released: Vec::new(), reserved: BTreeSet::new() }
    }
}

impl MadeNumbers {
    /// The first number that is given out. The ones before would be those of forms that are built in.
    pub const FIRST: FormId = FormId(0xFF00_0800);
    /// How many numbers there are in all. What is behind them belongs to scripts.
    const END: u32 = 0x3F_FFFF;

    /// A number for a new form, or nothing if all are taken, which the original does not survive.
    ///
    /// `is_used` says whether there is a form with a number, or whether a save has something about one.
    pub fn take(&mut self, is_used: impl Fn(FormId) -> bool) -> Option<FormId> {
        let Self { next, released, reserved } = self;
        let is_free = |id: FormId| !is_used(id) && !reserved.contains(&id);
        while let Some(id) = released.pop() {
            if is_free(id) {
                return Some(id);
            }
        }
        (0..Self::END).find_map(|_| {
            let id = *next;
            *next = Self::after(id);
            is_free(id).then_some(id)
        })
    }

    fn after(id: FormId) -> FormId {
        let next = id.0.wrapping_add(1);
        if next & FormId::IN_PLUGIN < Self::END {
            FormId(next)
        } else {
            FormId((next & !FormId::IN_PLUGIN) + FormId::FIRST_OF_PLUGIN)
        }
    }

    /// Lets others have the number of a form that is gone. Nothing happens for numbers that were never given out.
    pub fn release(&mut self, id: FormId) {
        if id.is_made() && id < self.next && id.in_plugin() >= FormId::FIRST_OF_PLUGIN {
            self.released.push(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::MadeNumbers;
    use crate::FormId;

    #[test]
    fn numbers_of_what_is_gone_come_back() {
        let mut numbers = MadeNumbers::default();
        let take = |numbers: &mut MadeNumbers| numbers.take(|id| id.0 == 0xFF00_0801).unwrap().0;
        assert_eq!([(); 2].map(|()| take(&mut numbers)), [0xFF00_0800, 0xFF00_0802]);
        // The last three were never given out.
        for id in [0xFF00_0800, 0xFF00_0802, 0xFF00_0803, 0x0100_0800, 0xFF00_07FF] {
            numbers.release(FormId(id));
        }
        numbers.reserved.insert(FormId(0xFF00_0802));
        assert_eq!([(); 2].map(|()| take(&mut numbers)), [0xFF00_0800, 0xFF00_0803]);
    }

    #[test]
    fn numbers_begin_again() {
        let mut numbers = MadeNumbers { next: FormId(0xFF3F_FFFE), ..MadeNumbers::default() };
        assert_eq!(numbers.take(|_| false), Some(FormId(0xFF3F_FFFE)));
        assert_eq!(numbers.take(|_| false), Some(MadeNumbers::FIRST));
        assert_eq!(numbers.take(|_| true), None);
    }
}
