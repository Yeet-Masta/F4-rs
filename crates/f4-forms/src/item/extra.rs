//! Changing what somebody gains who reads a book.

use super::{Book, Teaches};
use crate::{Any, FormId, Link, actor_value::ActorValue, magic::Spell, perk::Perk};

impl Book {
    /// Lets it make an actor value higher, and teach nothing else. Without a value, it does not do that any more.
    pub fn set_value(&mut self, value: Option<Link<ActorValue>>) {
        self.set(Self::TEACHES_VALUE, value.map(|value| value.id));
    }

    /// Lets it teach a spell, and nothing else. Without one, it does not do that any more.
    pub fn set_spell(&mut self, spell: Option<Link<Spell>>) {
        self.set(Self::TEACHES_SPELL, spell.map(|spell| spell.id));
    }

    /// Lets it give a perk, and nothing else. Without one, it does not do that any more.
    pub fn set_perk(&mut self, perk: Option<Link<Perk>>) {
        self.set(Self::TEACHES_PERK, perk.map(|perk| perk.id));
    }

    /// Says whether it makes an actor value higher. What it taught before then counts as the value, so
    /// [`set_value`](Self::set_value) has to follow.
    pub fn set_teaches_value(&mut self, teaches: bool) {
        self.set_kind(Self::TEACHES_VALUE, teaches);
    }

    /// Says whether it teaches a spell. What it taught before then counts as the spell, so
    /// [`set_spell`](Self::set_spell) has to follow.
    pub fn set_teaches_spell(&mut self, teaches: bool) {
        self.set_kind(Self::TEACHES_SPELL, teaches);
    }

    /// Says whether it gives a perk. What it taught before then counts as the perk, so
    /// [`set_perk`](Self::set_perk) has to follow.
    pub fn set_teaches_perk(&mut self, teaches: bool) {
        self.set_kind(Self::TEACHES_PERK, teaches);
    }

    fn set(&mut self, kind: u8, form: Option<FormId>) {
        if form.is_some() {
            self.choose(kind);
        } else if self.flags & kind != 0 {
            self.flags &= !kind;
        } else {
            return;
        }
        self.teach(form.and_then(FormId::link));
    }

    fn set_kind(&mut self, kind: u8, teaches: bool) {
        if teaches {
            self.choose(kind);
        } else {
            self.flags &= !kind;
        }
        let form = match self.teaches {
            Teaches::Nothing => None,
            Teaches::Value(value) => value.and_then(|value| value.id.link()),
            Teaches::Spell(form) | Teaches::Perk(form) => form,
        };
        self.teach(form);
    }

    /// Sets the flag of what it teaches, and no other of them.
    fn choose(&mut self, kind: u8) {
        self.flags &= !(Self::TEACHES_VALUE | Self::TEACHES_SPELL | Self::TEACHES_PERK);
        self.flags |= kind;
    }

    /// Takes a form for what the flags say.
    fn teach(&mut self, form: Option<Link<Any>>) {
        self.teaches = if self.flags & Self::TEACHES_SPELL != 0 {
            Teaches::Spell(form)
        } else if self.flags & Self::TEACHES_VALUE != 0 {
            Teaches::Value(form.and_then(|form| form.id.link()))
        } else if self.flags & Self::TEACHES_PERK != 0 {
            Teaches::Perk(form)
        } else {
            Teaches::Nothing
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_book_teaches_one_thing() {
        let mut book = Book::default();
        book.set_perk(Some(Link::new(FormId(1))));
        assert_eq!(book.teaches, Teaches::Perk(Some(Link::new(FormId(1)))));
        book.set_spell(Some(Link::new(FormId(2))));
        assert_eq!(book.teaches, Teaches::Spell(Some(Link::new(FormId(2)))));
        // It gives no perk any more, so nothing changes.
        book.set_perk(None);
        assert_eq!(book.teaches, Teaches::Spell(Some(Link::new(FormId(2)))));
        book.set_teaches_spell(false);
        assert_eq!(book.teaches, Teaches::Nothing);
    }
}
