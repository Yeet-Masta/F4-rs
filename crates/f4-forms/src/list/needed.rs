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

#[cfg(test)]
mod tests {
    use crate::{
        FormId, FormType, Link,
        keyword::Keyword,
        list::DefaultObjects,
        made_up::{forms, record},
    };

    #[test]
    fn objects_that_are_missing_are_not_given() {
        let entries = [(b"TKAM", 1_u32), (b"TKAR", 9)].map(|(letters, id)| [*letters, id.to_le_bytes()].concat());
        let forms =
            forms(&[record(Keyword::TAG, 1, &[]), record(DefaultObjects::TAG, 2, &[(b"DNAM", entries.concat())])]);
        let needed = |letters: &[u8; 4]| forms.needed::<Keyword>(*letters);
        assert_eq!(needed(b"TKAM"), Some(Link::new(FormId(1))));
        // No form has the number 9, and nothing has the third letters.
        assert_eq!([needed(b"TKAR"), needed(b"TKBK")], [None, None]);
    }
}
