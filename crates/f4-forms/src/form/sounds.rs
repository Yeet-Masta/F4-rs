//! What is heard when somebody takes something or puts it down.

use f4_formats::plugin::Tag;

use crate::{
    FormId, FormType, Forms, Link,
    equipment::{Armor, Weapon},
    item::Book,
    magic::Ingredient,
    sound::Sound,
};

impl Forms {
    /// What is heard when somebody takes something: its own sound, or the usual one for its type.
    pub fn pick_up_sound(&self, id: FormId) -> Option<Link<Sound>> {
        let own = self.parts(id)?.sounds.and_then(|sounds| sounds.pick_up);
        own.or_else(|| self.usual_sound(*b"PUS", self.type_of(id)?))
    }

    /// What is heard when somebody puts something down: its own sound, or the usual one for its type.
    pub fn put_down_sound(&self, id: FormId) -> Option<Link<Sound>> {
        let own = self.parts(id)?.sounds.and_then(|sounds| sounds.put_down);
        own.or_else(|| self.usual_sound(*b"PDS", self.type_of(id)?))
    }

    fn usual_sound(&self, [a, b, c]: [u8; 3], tag: Tag) -> Option<Link<Sound>> {
        let kind = match tag {
            Armor::TAG => b'A',
            Book::TAG => b'B',
            Ingredient::TAG => b'I',
            Weapon::TAG => b'W',
            _ => b'G',
        };
        self.needed([a, b, c, kind])
    }
}
