//! What the player learns from books.

use f4_forms::{
    FormId, FormType, Forms, Link,
    actor_value::ActorValue,
    item::{Book, Teaches},
    magic::Spell,
    perk::Perk,
};

/// What somebody learns from a book. They read it only once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lesson {
    /// Nothing.
    Nothing,
    /// An actor value becomes higher for good, by 1 before [perks](Self::VALUE_PERK_PLACE) change that.
    Value(Link<ActorValue>),
    /// A spell. The screen says whether the player learned it or knew it already.
    Spell(Link<Spell>),
    /// The next rank of a perk, as in magazines.
    Perk(Link<Perk>),
}

/// What happens when the player reads a book for the first time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    /// What they learn.
    pub lesson: Lesson,
    /// The book's flags afterwards, which have to be saved.
    pub flags: u8,
}

/// Somebody read a book, which statistics count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BookRead {
    /// Which one.
    pub book: FormId,
    /// Whether it gave a rank of a perk.
    pub gave_perk: bool,
}

impl Lesson {
    /// How much an actor value rises, before perks.
    pub const VALUE_BONUS: f32 = 1.0;
    /// The place of the game at which perks change [`Self::VALUE_BONUS`].
    pub const VALUE_PERK_PLACE: u8 = 5;
}

impl Reading {
    /// Reads a book that has these flags now. Gives nothing if it was read before.
    ///
    /// The original takes the spell of a book with the flags of both a value and a spell for a value. Here it teaches
    /// the spell.
    pub fn new(book: &Book, flags: u8, forms: &Forms) -> Option<Self> {
        if flags & Book::HAS_BEEN_READ != 0 {
            return None;
        }
        let has = |flag| flags & flag != 0;
        let lesson = match book.teaches {
            Teaches::Value(value) if has(Book::TEACHES_VALUE) => existing(value, forms).map(Lesson::Value),
            Teaches::Spell(spell) if has(Book::TEACHES_SPELL) => existing(spell, forms).map(Lesson::Spell),
            Teaches::Perk(perk) if has(Book::TEACHES_PERK) => existing(perk, forms).map(Lesson::Perk),
            Teaches::Nothing | Teaches::Value(_) | Teaches::Spell(_) | Teaches::Perk(_) => None,
        };
        let lesson = lesson.unwrap_or(Lesson::Nothing);
        // One that raised a value does not teach anything any more.
        let kept = match lesson {
            Lesson::Value(_) => !(Book::TEACHES_VALUE | Book::TEACHES_SPELL | Book::TEACHES_PERK),
            Lesson::Nothing | Lesson::Spell(_) | Lesson::Perk(_) => u8::MAX,
        };
        Some(Self { lesson, flags: flags & kept | Book::HAS_BEEN_READ })
    }

    /// What others are told. `has_learned` says whether the player gained something: a spell that they did not know, or
    /// a rank of the perk that they could still get.
    ///
    /// A book with the flags of both a spell and a perk teaches the spell, and counts as one that gave a perk.
    /// The original means to tell of values that rose as well, but has forgotten by then that the book taught one.
    pub fn told(&self, book: FormId, has_learned: bool) -> BookRead {
        BookRead { book, gave_perk: has_learned && self.flags & Book::TEACHES_PERK != 0 }
    }
}

/// The link as one to a `T`, if there is such a form.
fn existing<L, T: FormType>(link: Option<Link<L>>, forms: &Forms) -> Option<Link<T>> {
    let id = link?.id;
    (forms.type_of(id) == Some(T::TAG)).then(|| Link::new(id))
}

#[cfg(test)]
mod tests {
    use f4_forms::{
        FormId, Forms, Link,
        item::{Book, Teaches},
    };

    use super::{Lesson, Reading};
    use crate::progress::Attribute;

    #[test]
    fn a_book_teaches_only_once() {
        let value = Attribute::Luck.value();
        let book = Book { teaches: Teaches::Value(Some(value)), ..Book::default() };
        let forms = Forms::default();
        let reading = Reading::new(&book, Book::TEACHES_VALUE, &forms);
        assert_eq!(reading, Some(Reading { lesson: Lesson::Value(value), flags: Book::HAS_BEEN_READ }));
        assert_eq!(Reading::new(&book, Book::HAS_BEEN_READ, &forms), None);
    }

    #[test]
    fn a_book_about_something_that_is_not_there_teaches_nothing() {
        let book = Book { teaches: Teaches::Perk(Some(Link::new(FormId(5)))), ..Book::default() };
        let reading = Reading::new(&book, Book::TEACHES_PERK, &Forms::default());
        assert_eq!(reading.map(|reading| reading.lesson), Some(Lesson::Nothing));
    }
}
