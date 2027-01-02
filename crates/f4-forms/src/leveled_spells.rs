//! Spells that people have from leveled lists.

use std::collections::HashSet;

use crate::{
    FormId, FormType, Forms, Link,
    added::AddedEntries,
    draw::entries,
    leveled::{Leveled, LeveledSpell},
    magic::Spell,
};

/// The spells that somebody has from a leveled list, each once.
///
/// Only lists that give [all](Leveled::ALL) have any, and they give those of all levels, but none of lists in them. For
/// all others, the original only takes spells of the school that it looks for, and no spell has a school any more.
pub fn leveled_spells(forms: &Forms, added: &AddedEntries, list: Link<LeveledSpell>) -> Vec<Link<Spell>> {
    let Some(list) = forms.get(list).filter(|list| list.data.list.flags & Leveled::ALL != 0) else {
        return Vec::new();
    };
    let is_spell = |id: &FormId| forms.type_of(*id) == Some(Spell::TAG);
    let all: Vec<_> = entries(forms, added, list.id, &list.data.list).map(|(id, _)| id).filter(is_spell).collect();
    let mut seen = HashSet::new();
    // Of spells that are there twice, the last one counts for the order.
    let mut spells: Vec<_> = all.into_iter().rev().filter(|id| seen.insert(*id)).map(Link::new).collect();
    spells.reverse();
    spells
}

#[cfg(test)]
mod tests {
    use super::leveled_spells;
    use crate::{
        FormId, FormType, Link,
        added::AddedEntries,
        item::MiscItem,
        leveled::{Leveled, LeveledSpell},
        made_up::{forms, numbers, record},
        magic::Spell,
    };

    #[test]
    fn only_lists_that_give_all_have_spells() {
        const SPELLS: [u32; 2] = [0x900, 0x901];
        const ITEM: u32 = 0x902;
        const ONE: u32 = 0x800;
        const ALL: u32 = 0x801;

        let list = |id, flags, entries: &[u32]| {
            let entries = entries.iter().map(|&form| (b"LVLO", numbers(&[9, form, 1])));
            record(LeveledSpell::TAG, id, &[(b"LVLF", vec![flags])].into_iter().chain(entries).collect::<Vec<_>>())
        };
        let forms = forms(&[
            SPELLS.map(|id| record(Spell::TAG, id, &[])).concat(),
            record(MiscItem::TAG, ITEM, &[]),
            list(ONE, 0, &SPELLS),
            list(ALL, Leveled::ALL, &[SPELLS[0], SPELLS[1], ITEM, SPELLS[0], ONE]),
        ]);
        let spells = |id| {
            let spells = leveled_spells(&forms, &AddedEntries::new(), Link::new(FormId(id)));
            spells.into_iter().map(|spell| spell.id.0).collect::<Vec<_>>()
        };
        assert!(spells(ONE).is_empty());
        assert_eq!(spells(ALL), [SPELLS[1], SPELLS[0]]);
    }
}
