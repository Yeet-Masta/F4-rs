//! Stacks of things that are alike, and when things are alike.

use bitflags::bitflags;
use f4_forms::{
    Form, FormId, Forms, Link,
    alias::Alias,
    instance::{Assembly, Attached},
    keyword::Keyword,
    part::Part,
    quest::Quest,
};
use f4_world::{
    Scale,
    item::{GivenName, Item, NameSource},
    ownership::Ownership,
};

/// Things of one kind that are alike in all that counts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stack {
    /// How many there are.
    pub count: u32,
    /// Where they are worn, and the like.
    pub marks: Marks,
    /// What makes them differ from others of their kind.
    pub particulars: Particulars,
}

bitflags! {
    /// What is noted about a stack. The bits are those of saves, and those without a name are kept.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Marks: u16 {
        /// Worn or held in the first slot that its kind has. Most have only this one.
        const FIRST_SLOT = 1 << 0;
        /// Worn or held in the second slot.
        const SECOND_SLOT = 1 << 1;
        /// Worn or held in the third slot.
        const THIRD_SLOT = 1 << 2;
        /// Whoever wears it cannot take it off by themselves.
        const IS_FIXED = 1 << 3;
        /// It was taken off only for now.
        const WEAR_AGAIN = 1 << 4;
        /// It only is there as long as a menu is open.
        const IS_TEMPORARY = 1 << 5;

        /// Worn or held at all.
        const WORN = Self::FIRST_SLOT.bits() | Self::SECOND_SLOT.bits() | Self::THIRD_SLOT.bits();

        const _ = !0;
    }
}

impl Marks {
    /// The marks that do not keep two stacks apart.
    const JOINING: Self = Self::WORN.union(Self::WEAR_AGAIN);

    /// The mark for a slot, by its place among those that the kind of thing has. Where the place is not known, it is
    /// the first one.
    pub fn of_slot(place: usize) -> Self {
        [Self::FIRST_SLOT, Self::SECOND_SLOT, Self::THIRD_SLOT].get(place).copied().unwrap_or(Self::FIRST_SLOT)
    }

    /// Whether stacks with these marks can be alike.
    fn fit(self, other: Self) -> bool {
        self.difference(Self::JOINING) == other.difference(Self::JOINING)
    }
}

/// What makes things differ from others of their kind.
///
/// The number of things in [`item`](Self::item) means nothing here: [`Stack::count`] has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Particulars {
    /// Health, name, poison and the like.
    pub item: Item,
    /// Whose they are.
    pub ownership: Ownership,
    /// Their parts.
    pub assembly: Option<Assembly>,
    /// How good a loose part is.
    pub part_rank: Option<u32>,
    /// How large they are in the world.
    pub scale: Option<Scale>,
    /// The reference of the single thing in the world that this was. It is kept for it.
    pub origin: Option<FormId>,
    /// From whom a merchant has it who shows the things of several.
    pub lent_by: Option<FormId>,
    /// The number by which scripts know a single thing in a container.
    pub unique: Option<UniqueNumber>,
    /// Names in quests that stand for it.
    pub aliases: Vec<QuestAlias>,
    /// The name in a quest for somebody who got this because of it.
    pub given_for: Option<QuestAlias>,
    /// Whether the player already was told about it.
    pub is_known: bool,
}

/// The number of a single thing in a container.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UniqueNumber {
    /// The number, which no other thing in the same container has.
    pub number: u16,
    /// The container that gave it.
    pub container: FormId,
}

/// A name in a quest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuestAlias {
    /// The quest.
    pub quest: Link<Quest>,
    /// The number of the name.
    pub alias: u32,
}

impl QuestAlias {
    /// Whether the quest needs what this stands for, so that it cannot be dropped or sold and weighs nothing.
    pub fn is_needed(self, forms: &Forms) -> bool {
        /// The flag of such a name.
        const IS_NEEDED: u32 = 1 << 2;
        self.find(forms).is_some_and(|alias| alias.flags & IS_NEEDED != 0)
    }

    /// Whether what this stands for has a label because of it.
    pub fn gives_label(self, label: Link<Keyword>, forms: &Forms) -> bool {
        self.find(forms).is_some_and(|alias| alias.gifts.keywords.0.contains(&label))
    }

    fn find(self, forms: &Forms) -> Option<&Alias> {
        forms.get(self.quest)?.data.aliases.iter().find(|alias| alias.number == self.alias)
    }
}

/// Which differences count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Comparison {
    /// All but the favorite, as for things that lie in one stack.
    InContainer,
    /// Those that one can see.
    InMenus,
}

impl Particulars {
    /// Whether a quest needs this.
    pub fn is_needed_by_quest(&self, forms: &Forms) -> bool {
        self.aliases.iter().any(|alias| alias.is_needed(forms))
    }

    /// Whether things like this can lie in one stack. Only being a favorite does not matter.
    ///
    /// As in the original, things from different leveled lists, outfits or quests join. What came first counts then.
    pub fn can_join(&self, other: &Self, forms: &Forms) -> bool {
        self.is_alike(other, Comparison::InContainer, forms)
            && self.ownership == other.ownership
            && self.scale == other.scale
            && self.origin == other.origin
            && self.lent_by == other.lent_by
            && self.unique == other.unique
            && self.aliases.is_empty() == other.aliases.is_empty()
            && self.given_for.is_some() == other.given_for.is_some()
            && self.is_known == other.is_known
            && self.item.time_left == other.item.time_left
            && self.item.rounds == other.item.rounds
            && self.item.leveled_list.is_some() == other.item.leveled_list.is_some()
            && self.item.outfit.is_some() == other.item.outfit.is_some()
            && self.item.is_to_wear == other.item.is_to_wear
    }

    /// Whether menus show things like this as the same.
    pub fn looks_like(&self, other: &Self, forms: &Forms) -> bool {
        self.is_alike(other, Comparison::InMenus, forms)
    }

    /// What counts in both comparisons.
    fn is_alike(&self, other: &Self, comparison: Comparison, forms: &Forms) -> bool {
        let (ours, theirs) = (&self.item, &other.item);
        ours.health() == theirs.health()
            && ours.charge == theirs.charge
            && ours.poison == theirs.poison
            && ours.enchantment == theirs.enchantment
            && ours.is_not_to_wear == theirs.is_not_to_wear
            && has_same_name(ours.name.as_ref(), theirs.name.as_ref())
            && self.part_rank == other.part_rank
            && match (&self.assembly, &other.assembly) {
                (Some(ours), Some(theirs)) => has_same_parts(ours, theirs, comparison, forms),
                (ours, theirs) => ours.is_none() && theirs.is_none(),
            }
    }
}

/// Whether things are called the same. It does not matter whether somebody wrote the name or it comes from their parts.
fn has_same_name(ours: Option<&GivenName>, theirs: Option<&GivenName>) -> bool {
    use NameSource::{OfParts, Written};
    match (ours.map(|name| &name.source), theirs.map(|name| &name.source)) {
        (Some(Written(ours) | OfParts(ours)), Some(Written(theirs) | OfParts(theirs))) => ours == theirs,
        _ => ours == theirs,
    }
}

/// Whether things are put together in the same way, in whatever order.
///
/// The template does not count in menus, but something without any parts and template is never like something with them.
/// As in the original, a part that is off for now counts as one, but not as the same one.
fn has_same_parts(ours: &Assembly, theirs: &Assembly, comparison: Comparison, forms: &Forms) -> bool {
    /// The flag of the record of a part that only stands for others.
    const IS_COLLECTION: u32 = 1 << 7;
    let is_real = |attached: &&Attached| {
        forms.get(attached.part).is_some_and(|part: &Form<Part>| part.flags & IS_COLLECTION == 0)
    };
    let parts = |assembly: &'_ Assembly| assembly.parts.iter().filter(is_real).count();
    let has_all_of = |some: &Assembly, others: &Assembly| {
        let mut others = others.parts.iter().filter(is_real).filter(|part| !part.is_disabled);
        others.all(|part| some.parts.contains(part))
    };
    let is_plain = |assembly: &Assembly| assembly.template.is_none() && assembly.parts.is_empty();
    (comparison == Comparison::InMenus || ours.template == theirs.template)
        && is_plain(ours) == is_plain(theirs)
        && parts(ours) == parts(theirs)
        && has_all_of(ours, theirs)
        && has_all_of(theirs, ours)
}

impl Stack {
    /// So many things, which nobody wears.
    pub fn new(count: u32, particulars: Particulars) -> Self {
        Self { count, marks: Marks::empty(), particulars }
    }

    /// Whether somebody wears or holds them.
    pub fn is_worn(&self) -> bool {
        self.marks.intersects(Marks::WORN)
    }

    /// Whether they are a favorite of the player, with a key or without.
    pub fn is_favorite(&self) -> bool {
        self.particulars.item.favorite_key.is_some()
    }

    /// Whether another stack can lie in this one.
    pub fn can_join(&self, other: &Self, forms: &Forms) -> bool {
        self.marks.fit(other.marks) && self.particulars.can_join(&other.particulars, forms)
    }

    /// Whether menus show another stack and this one as the same.
    pub fn looks_like(&self, other: &Self, forms: &Forms) -> bool {
        self.marks.fit(other.marks) && self.particulars.looks_like(&other.particulars, forms)
    }
}

/// Takes a stack out of those of one kind, and gives it. If it was worn or a favorite, those that look the same are it
/// from now on.
pub(super) fn take_out(stacks: &mut Vec<Stack>, place: usize, forms: &Forms) -> Stack {
    let gone = stacks.remove(place);
    if gone.is_worn() || gone.is_favorite() {
        for heir in stacks.iter_mut().filter(|stack| gone.looks_like(stack, forms)) {
            if gone.is_worn() {
                heir.marks = heir.marks.difference(Marks::WORN) | gone.marks.intersection(Marks::WORN);
            }
            if gone.is_favorite() {
                heir.particulars.item.favorite_key = gone.particulars.item.favorite_key;
            }
        }
    }
    gone
}

/// Joins stacks of one kind that can lie in one, removes empty ones, and puts one that is worn in front.
///
/// The last one is not removed, even if it is empty.
pub(super) fn join(stacks: &mut Vec<Stack>, forms: &Forms) {
    let mut place = 0;
    while let Some(stack) = stacks.get(place) {
        if stack.count == 0 && stacks.len() > 1 {
            take_out(stacks, place, forms);
            // What took its place, or its favorite, can fit to an earlier one now.
            place = 0;
            continue;
        }
        let can_join = |other: &Stack| stack.count != 0 && stack.can_join(other, forms);
        let Some(other) = (place + 1..stacks.len()).find(|&other| can_join(&stacks[other])) else {
            place += 1;
            continue;
        };
        let Stack { count, marks, particulars } = &stacks[other];
        let (count, marks, key) = (*count, *marks, particulars.item.favorite_key);
        let stack = &mut stacks[place];
        stack.count = stack.count.saturating_add(count);
        stack.marks |= marks;
        if key.is_some() {
            stack.particulars.item.favorite_key = key;
        }
        take_out(stacks, other, forms);
        place = 0;
    }
    if let Some(worn) = stacks.iter().rposition(|stack| stack.count != 0 && stack.is_worn()) {
        stacks[..=worn].rotate_right(1);
    }
}

/// Takes one thing off a stack of several, and puts it behind as a stack of its own. Gives its place.
pub(super) fn split_one(stacks: &mut Vec<Stack>, place: usize) -> usize {
    let Some(stack) = stacks.get_mut(place).filter(|stack| stack.count > 1) else { return place };
    stack.count -= 1;
    let single = Stack { count: 1, ..stack.clone() };
    stacks.insert(place + 1, single);
    place + 1
}

/// Removes the stacks that a condition names, and says whether any is left.
///
/// Like in the original, a worn one that goes leaves that to those that look the same. That is not done if all go.
pub(super) fn remove_where(stacks: &mut Vec<Stack>, is_unwanted: impl Fn(&Stack) -> bool, forms: &Forms) -> bool {
    let unwanted: Vec<_> = (0..stacks.len()).filter(|&place| is_unwanted(&stacks[place])).collect();
    if unwanted.len() == stacks.len() {
        return false;
    }
    for (gone, place) in unwanted.into_iter().enumerate() {
        take_out(stacks, place - gone, forms);
    }
    true
}

#[cfg(test)]
mod tests {
    use f4_forms::{Forms, Link};

    use super::{Marks, Particulars, Stack, join};
    use crate::inventory::made_up::POTION;

    /// So many things that are poisoned for so many hits.
    fn poisoned(count: u32, hits: u32) -> Stack {
        let mut particulars = Particulars::default();
        particulars.item.poison = (hits > 0).then(|| (Link::new(POTION), hits));
        Stack::new(count, particulars)
    }

    #[test]
    fn stacks_that_are_alike_join_and_the_worn_one_comes_first() {
        let worn = Stack { marks: Marks::FIRST_SLOT, ..poisoned(1, 2) };
        let mut stacks = vec![poisoned(3, 0), worn, poisoned(4, 0), poisoned(5, 2)];
        join(&mut stacks, &Forms::default());
        let worn = Stack { marks: Marks::FIRST_SLOT, ..poisoned(6, 2) };
        assert_eq!(stacks, [worn, poisoned(7, 0)]);
    }

    #[test]
    fn what_cannot_be_taken_off_stays_apart() {
        let fixed = Stack { marks: Marks::FIRST_SLOT | Marks::IS_FIXED, ..poisoned(1, 0) };
        let mut stacks = vec![fixed.clone(), poisoned(3, 0)];
        join(&mut stacks, &Forms::default());
        assert_eq!(stacks, [fixed, poisoned(3, 0)]);
    }

    #[test]
    fn a_favorite_that_is_used_up_leaves_its_key_to_the_same_look() {
        let mut gone = poisoned(0, 0);
        gone.particulars.item.favorite_key = Some(3);
        let mut owned = poisoned(2, 0);
        owned.particulars.item.time_left = Some(5.0);
        let mut stacks = vec![gone, owned.clone(), poisoned(1, 1)];
        join(&mut stacks, &Forms::default());
        owned.particulars.item.favorite_key = Some(3);
        assert_eq!(stacks, [owned, poisoned(1, 1)]);
    }
}
