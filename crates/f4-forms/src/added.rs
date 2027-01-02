//! What scripts add to leveled lists while the game runs.

use std::collections::BTreeMap;

use f4_formats::plugin::Tag;

use crate::{
    Any, FormId, FormType, Forms, Link,
    leveled::{LeveledCharacter, LeveledEntry, LeveledItem, LeveledSpell},
    person::Person,
};

/// The entries that scripts added to leveled lists, which are saved with the game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AddedEntries(BTreeMap<FormId, Vec<LeveledEntry>>);

/// Why something cannot be added to a leveled list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AddError {
    /// The form is not a leveled list.
    #[error("{0} is not a leveled list")]
    NoList(FormId),
    /// The form does not exist, or lists of this type cannot have it.
    #[error("{form} cannot be in the leveled list {list}")]
    WrongType {
        /// The list.
        list: FormId,
        /// What was to be added.
        form: FormId,
    },
}

impl AddedEntries {
    /// No list has more than what plugins say.
    pub const fn new() -> Self {
        Self(BTreeMap::new())
    }

    /// Adds something to a leveled list, behind the other entries of its level.
    ///
    /// # Errors
    ///
    /// Fails if there is no such list, or if it cannot have a form of this type.
    pub fn add(&mut self, forms: &Forms, list: FormId, form: FormId, level: u16, count: u16) -> Result<(), AddError> {
        let list_type = forms.type_of(list).filter(|tag| is_leveled_list(*tag)).ok_or(AddError::NoList(list))?;
        if !forms.type_of(form).is_some_and(|tag| can_be_in(tag, list_type)) {
            return Err(AddError::WrongType { list, form });
        }
        let entries = self.0.entry(list).or_default();
        let place = entries.partition_point(|entry| entry.level <= level);
        let form: Option<Link<Any>> = Some(Link::new(form));
        entries.insert(place, LeveledEntry { form, level, count, ..LeveledEntry::default() });
        Ok(())
    }

    /// Takes everything out of a list that scripts added to it.
    pub fn clear(&mut self, list: FormId) {
        self.0.remove(&list);
    }

    /// What was added to a list, by level. For the same level, what was added first comes first.
    pub fn of(&self, list: FormId) -> &[LeveledEntry] {
        self.0.get(&list).map_or(&[], Vec::as_slice)
    }
}

fn is_leveled_list(tag: Tag) -> bool {
    [LeveledItem::TAG, LeveledCharacter::TAG, LeveledSpell::TAG].contains(&tag)
}

/// Whether leveled lists of a type can have forms of another one. Plugins can say otherwise, and nothing checks them.
pub fn can_be_in(form: Tag, list: Tag) -> bool {
    match list {
        LeveledItem::TAG => matches!(
            &form.0,
            b"ALCH"
                | b"AMMO"
                | b"ARMO"
                | b"BOOK"
                | b"CMPO"
                | b"COBJ"
                | b"INGR"
                | b"KEYM"
                | b"LIGH"
                | b"LVLI"
                | b"MISC"
                | b"NOTE"
                | b"SCRL"
                | b"SLGM"
                | b"WEAP"
        ),
        LeveledCharacter::TAG => [Person::TAG, LeveledCharacter::TAG].contains(&form),
        LeveledSpell::TAG => [Tag(*b"SPEL"), LeveledSpell::TAG].contains(&form),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{AddError, AddedEntries};
    use crate::{
        FormId, FormType,
        item::MiscItem,
        leveled::{LeveledCharacter, LeveledItem},
        made_up::{forms, record},
        person::Person,
    };

    const ITEMS: FormId = FormId(1);
    const PEOPLE: FormId = FormId(2);
    const SCREW: FormId = FormId(3);
    const SETTLER: FormId = FormId(4);

    #[test]
    fn entries_are_in_the_order_of_their_levels() {
        let forms = forms(&[
            record(LeveledItem::TAG, ITEMS.0, &[]),
            record(LeveledCharacter::TAG, PEOPLE.0, &[]),
            record(MiscItem::TAG, SCREW.0, &[]),
            record(Person::TAG, SETTLER.0, &[]),
        ]);
        let mut added = AddedEntries::new();
        for (level, count) in [(5, 1), (2, 2), (5, 3), (9, 4)] {
            assert_eq!(added.add(&forms, ITEMS, SCREW, level, count), Ok(()));
        }
        let counts = |added: &AddedEntries| added.of(ITEMS).iter().map(|entry| entry.count).collect::<Vec<_>>();
        assert_eq!(counts(&added), [2, 1, 3, 4]);

        assert_eq!(added.add(&forms, PEOPLE, SETTLER, 1, 1), Ok(()));
        let wrong = AddError::WrongType { list: ITEMS, form: SETTLER };
        assert_eq!(added.add(&forms, ITEMS, SETTLER, 1, 1), Err(wrong));
        assert_eq!(added.add(&forms, SCREW, SCREW, 1, 1), Err(AddError::NoList(SCREW)));

        added.clear(ITEMS);
        assert_eq!((counts(&added).len(), added.of(PEOPLE).len()), (0, 1));
    }
}
