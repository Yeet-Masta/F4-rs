//! How much room the parts of an object need in a save.

use super::Modifications;
use crate::{Forms, Link, part::Part};

impl Modifications {
    /// How many bytes they need with all parts of parts. The original counts so, but writes something else.
    pub fn saved_size(&self, forms: &Forms) -> usize {
        self.size_within(forms, &mut Vec::new())
    }

    /// `outer` are the parts around these. One that is within itself counts once, where the original would never end.
    fn size_within(&self, forms: &Forms, outer: &mut Vec<Link<Part>>) -> usize {
        const COUNTS: usize = 8;
        const CHANGE: usize = 24;
        let mut size = COUNTS + self.changes.len() * CHANGE;
        for part in self.attachments.iter().filter_map(|attachment| attachment.part) {
            if let Some(form) = forms.get(part).filter(|_| !outer.contains(&part)) {
                outer.push(part);
                size += form.data.size_within(forms, outer);
                outer.pop();
            }
        }
        size
    }
}

impl Part {
    /// How many bytes it needs with all parts of its own.
    pub fn saved_size(&self, forms: &Forms) -> usize {
        self.size_within(forms, &mut Vec::new())
    }

    fn size_within(&self, forms: &Forms, outer: &mut Vec<Link<Part>>) -> usize {
        /// Its type, priority, rank and flags.
        const OWN: usize = 8;
        OWN + self.modifications.size_within(forms, outer)
    }
}
