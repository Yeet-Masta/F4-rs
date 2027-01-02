//! Keywords that things have without saying so, and whether a form has one.

use f4_formats::plugin::Tag;

use crate::{
    FormId, FormType, Forms, Link,
    equipment::{Ammo, Armor, Weapon},
    item::{Book, Key, MiscItem},
    keyword::Keyword,
    magic::{Ingestible, Ingredient},
};

impl Forms {
    /// The keyword that all items of a type have although their records do not name it, such as the one for weapons.
    pub fn usual_keyword(&self, tag: Tag) -> Option<Link<Keyword>> {
        self.needed(match tag {
            Ammo::TAG => *b"TKAM",
            Armor::TAG => *b"TKAR",
            Book::TAG => *b"TKBK",
            Ingredient::TAG => *b"TKIG",
            Key::TAG => *b"TKKY",
            MiscItem::TAG => *b"TKMS",
            Weapon::TAG => *b"TKWP",
            Ingestible::TAG => *b"TKPT",
            _ => return None,
        })
    }

    /// All keywords of a form: first the [usual one](Self::usual_keyword), and then those of its record.
    ///
    /// What is made of parts can have others instead of those of its record: `instead` has them.
    pub fn keywords<'a>(
        &'a self,
        id: FormId,
        instead: Option<&'a [Link<Keyword>]>,
    ) -> impl Iterator<Item = Link<Keyword>> + use<'a> {
        let usual = self.type_of(id).and_then(|tag| self.usual_keyword(tag));
        let own = || self.parts(id)?.keywords;
        usual.into_iter().chain(instead.or_else(own).unwrap_or_default().iter().copied())
    }

    /// Whether a form has a keyword. `instead` is that of [`keywords`](Self::keywords).
    pub fn has_keyword(&self, id: FormId, keyword: Link<Keyword>, instead: Option<&[Link<Keyword>]>) -> bool {
        self.keywords(id, instead).any(|other| other == keyword)
    }
}
