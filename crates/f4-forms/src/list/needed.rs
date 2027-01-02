//! Forms that the game's own code asks for by four letters.

use crate::{Forms, Link, store::Stored};

impl Forms {
    /// The form that is meant by four letters of the [default objects](super::DefaultObjects), such as `PUSG` for the usual
    /// sound of taking something. There is none if plugins name no form, or one of another type.
    pub fn needed<T: Stored>(&self, letters: [u8; 4]) -> Option<Link<T>> {
        let objects = self.default_object_lists.iter().next_back()?;
        let link = Link::new((*objects.data.forms.get(&letters)?)?.id);
        self.get(link).map(|_| link)
    }
}
