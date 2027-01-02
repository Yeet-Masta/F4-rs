//! What somebody has, and what is in containers.
//!
//! An [`Inventory`] is a list of kinds of things, and each kind has [stacks](Stack) of things that are alike. The
//! order of both is that of the original, since menus show it and scripts go through it.
//!
//! - [`stack`] says what makes things alike.
//! - [`filling`] puts into an inventory what the record says, also from leveled lists, and fills it again later.
//! - [`moving`] gives things to somebody else or takes them away, and tells others of it.
//! - [`worth`] says what things weigh and cost, and counts them by label.
//! - [`trade`] has what merchants offer and when.
//!
//! Wearing something is only a mark here. Whoever puts clothes on people sets it.

pub mod extra;
pub mod filling;
#[cfg(test)]
pub(crate) mod made_up;
pub mod moving;
pub mod stack;
pub mod trade;
pub mod worth;

pub use stack::{Marks, Particulars, Stack};

use f4_forms::{
    Any, FormId, Forms, Link,
    magic::{Enchantment, Ingestible},
};
use f4_world::ownership::{Owner, Who};

/// What somebody or something has in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inventory {
    held: Vec<Held>,
}

/// All things of one kind in an inventory.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    object: FormId,
    /// Never empty.
    stacks: Vec<Stack>,
}

/// How a stack grew.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grown {
    /// How many were in it before. None, if it is a new one.
    pub before: u32,
    /// How many are in it now.
    pub after: u32,
}

/// What is done with the stacks after something changed in one of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    /// Those that are alike now join. The places of stacks can change.
    Join,
    /// All stay where they are, since more changes follow.
    Wait,
}

impl Held {
    /// What they are.
    pub fn object(&self) -> FormId {
        self.object
    }

    /// The stacks. There is at least one.
    pub fn stacks(&self) -> &[Stack] {
        &self.stacks
    }

    /// How many there are in all stacks.
    pub fn count(&self) -> u32 {
        self.stacks.iter().fold(0, |count, stack| count.saturating_add(stack.count))
    }

    /// How many slots they are in, also if it is the same one for several stacks.
    pub fn used_slots(&self) -> u32 {
        self.stacks.iter().map(|stack| stack.marks.intersection(Marks::WORN).bits().count_ones()).sum()
    }

    /// The key for using them at once, or -1 for a favorite without one. The first stack that has one counts.
    pub fn favorite_key(&self) -> Option<i8> {
        self.stacks.iter().find_map(|stack| stack.particulars.item.favorite_key)
    }

    /// Changes one thing, which gets a stack of its own. Gives nothing if there is no such stack.
    fn change_one<R>(&mut self, place: usize, forms: &Forms, change: impl FnOnce(&mut Stack) -> R) -> Option<R> {
        self.stacks.get(place)?;
        let place = stack::split_one(&mut self.stacks, place);
        let result = change(self.stacks.get_mut(place)?);
        stack::join(&mut self.stacks, forms);
        Some(result)
    }

    /// Takes so many out of a stack, and gives how many there were to take.
    fn take(&mut self, place: usize, count: u32, then: Then, forms: &Forms) -> u32 {
        let Some(stack) = self.stacks.get_mut(place) else { return 0 };
        let taken = count.min(stack.count);
        stack.count -= taken;
        if then == Then::Join {
            stack::join(&mut self.stacks, forms);
        }
        taken
    }

    /// Whether the only stack is an empty one.
    fn is_used_up(&self) -> bool {
        matches!(self.stacks[..], [Stack { count: 0, .. }])
    }
}

impl Inventory {
    /// All that is in it.
    pub fn held(&self) -> &[Held] {
        &self.held
    }

    /// Whether nothing is in it.
    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    /// Takes all out of it.
    pub fn clear(&mut self) {
        self.held.clear();
    }

    /// The things of a kind. If the record of a container names a kind twice, the first ones.
    pub fn get(&self, object: FormId) -> Option<&Held> {
        self.held.iter().find(|held| held.object == object)
    }

    fn get_mut(&mut self, object: FormId) -> Option<&mut Held> {
        self.held.iter_mut().find(|held| held.object == object)
    }

    /// How many things of a kind there are. One has a key if this is not 0 for it.
    pub fn count(&self, object: FormId) -> u32 {
        self.get(object).map_or(0, Held::count)
    }

    /// How many of them a quest needs.
    pub fn count_needed_by_quests(&self, object: FormId, forms: &Forms) -> u32 {
        let stacks = self.get(object).map_or(&[][..], Held::stacks).iter();
        let needed = stacks.filter(|stack| stack.particulars.is_needed_by_quest(forms));
        needed.fold(0, |count, stack| count.saturating_add(stack.count))
    }

    /// Whether a quest needs anything in it.
    pub fn has_needed_by_quests(&self, forms: &Forms) -> bool {
        self.held.iter().flat_map(Held::stacks).any(|stack| stack.particulars.is_needed_by_quest(forms))
    }

    /// Puts things into the first stack that they fit to, or behind it as a new one.
    ///
    /// A new stack becomes a favorite, with the same key, if one is that looks the same.
    pub fn add(&mut self, object: FormId, new: Stack, forms: &Forms) -> Grown {
        let after = new.count;
        let Some(held) = self.get_mut(object) else {
            self.append(object, new);
            return Grown { before: 0, after };
        };
        if let Some(stack) = held.stacks.iter_mut().find(|stack| stack.can_join(&new, forms)) {
            let before = stack.count;
            stack.count = before.saturating_add(new.count);
            return Grown { before, after: stack.count };
        }
        let mut new = new;
        let alike = held.stacks.iter().filter(|stack| stack.particulars.looks_like(&new.particulars, forms));
        if let Some(key) = alike.into_iter().find_map(|stack| stack.particulars.item.favorite_key) {
            new.particulars.item.favorite_key = Some(key);
        }
        held.stacks.push(new);
        Grown { before: 0, after }
    }

    /// Puts things behind all others as a kind of their own, even if there are some of their kind.
    pub(crate) fn append(&mut self, object: FormId, stack: Stack) {
        self.held.push(Held { object, stacks: vec![stack] });
    }

    /// Puts all stacks of a kind behind all others, as a save has them. Those that are alike stay apart until the next
    /// change.
    pub(crate) fn append_kind(&mut self, object: FormId, stacks: Vec<Stack>) {
        if !stacks.is_empty() {
            self.held.push(Held { object, stacks });
        }
    }

    /// Changes one thing of a stack, which gets a stack of its own. Gives nothing if there is no such stack.
    pub(crate) fn change_one<R>(
        &mut self,
        object: FormId,
        stack: usize,
        forms: &Forms,
        change: impl FnOnce(&mut Stack) -> R,
    ) -> Option<R> {
        self.get_mut(object)?.change_one(stack, forms, change)
    }

    /// Notes that nothing of a kind is worn or held any more.
    pub(crate) fn unmark(&mut self, object: FormId, forms: &Forms) {
        let Some(held) = self.get_mut(object) else { return };
        for stack in held.stacks.iter_mut().filter(|stack| stack.is_worn()) {
            stack.marks.remove(Marks::WORN | Marks::IS_FIXED);
        }
        stack::join(&mut held.stacks, forms);
    }

    /// Joins the stacks of a kind that are alike by now, and gives how many there are then.
    pub(crate) fn join(&mut self, object: FormId, forms: &Forms) -> usize {
        self.get_mut(object).map_or(0, |held| {
            stack::join(&mut held.stacks, forms);
            held.stacks.len()
        })
    }

    /// Takes so many things out of one stack of a kind, and gives how many there were to take.
    ///
    /// The last kind takes the place of one that is used up. If a kind is there twice, this is done to both, as in the
    /// original.
    pub fn remove(&mut self, object: FormId, stack: usize, count: u32, then: Then, forms: &Forms) -> u32 {
        let mut taken: u32 = 0;
        let mut place = 0;
        while let Some(held) = self.held.get_mut(place) {
            if held.object == object {
                taken = taken.saturating_add(held.take(stack, count, then, forms));
                if held.is_used_up() {
                    self.held.swap_remove(place);
                }
            }
            place += 1;
        }
        taken
    }

    /// Removes all stacks that a condition names. The last kind takes the place of one that is gone.
    pub fn remove_where(&mut self, is_unwanted: impl Fn(&Stack) -> bool, forms: &Forms) {
        let mut place = 0;
        while let Some(held) = self.held.get_mut(place) {
            if stack::remove_where(&mut held.stacks, &is_unwanted, forms) {
                place += 1;
            } else {
                self.held.swap_remove(place);
            }
        }
    }
}

/// How something is put on or taken off.
#[derive(Clone, Copy, Debug)]
pub struct Wearing<'a> {
    /// Which stack it is from: the first one in which such things can lie, or the first of all.
    pub like: Option<&'a Particulars>,
    /// The slot, as [`Marks::of_slot`] gives it.
    pub slot: Marks,
    /// Whether whoever wears it cannot take it off from now on.
    pub is_fixed: bool,
    /// Whether this also changes what cannot be taken off.
    pub is_forced: bool,
}

impl Inventory {
    /// Notes that so many things of a stack are worn or held. If there are more in it, the others stay behind as a
    /// stack of their own, but join again if nothing else is different.
    pub fn put_on(&mut self, object: FormId, count: u32, wearing: Wearing<'_>, forms: &Forms) {
        let Some(held) = self.get_mut(object) else { return };
        let Some(stack) = held.stack_to_wear(wearing, forms) else { return };
        let others = Stack { count: stack.count.saturating_sub(count), ..stack.clone() };
        stack.count -= others.count;
        stack.marks.insert(wearing.slot);
        stack.marks.set(Marks::IS_FIXED, wearing.is_fixed);
        if others.count != 0 {
            held.stacks.push(others);
        }
        stack::join(&mut held.stacks, forms);
    }

    /// Notes that a stack is not worn or held any more.
    pub fn take_off(&mut self, object: FormId, wearing: Wearing<'_>, forms: &Forms) {
        let Some(held) = self.get_mut(object) else { return };
        let Some(stack) = held.stack_to_wear(wearing, forms) else { return };
        stack.marks.remove(wearing.slot);
        stack.marks.set(Marks::IS_FIXED, wearing.is_fixed);
        stack::join(&mut held.stacks, forms);
    }

    /// Notes that nothing is worn or held any more.
    pub fn take_all_off(&mut self, forms: &Forms) {
        for held in &mut self.held {
            for stack in held.stacks.iter_mut().filter(|stack| stack.is_worn()) {
                stack.marks.remove(Marks::WORN | Marks::IS_FIXED);
            }
            stack::join(&mut held.stacks, forms);
        }
    }

    /// Notes that what is worn of some kinds is only taken off for now, and has to be put on again later.
    pub(crate) fn mark_to_wear_again(&mut self, is_meant: impl Fn(FormId) -> bool, forms: &Forms) {
        for held in self.held.iter_mut().filter(|held| is_meant(held.object)) {
            if let Some(worn) = held.stacks.iter_mut().find(|stack| stack.is_worn()) {
                worn.marks.insert(Marks::WEAR_AGAIN);
            }
            stack::join(&mut held.stacks, forms);
        }
    }

    /// Notes whether what is worn of a kind cannot be taken off. If there are several in the stack, only one of them
    /// changes, and is a stack of its own then.
    pub fn set_fixed(&mut self, object: FormId, is_fixed: bool, forms: &Forms) {
        let Some(held) = self.get_mut(object) else { return };
        if let Some(worn) = held.stacks.iter().position(Stack::is_worn) {
            held.change_one(worn, forms, |stack| stack.marks.set(Marks::IS_FIXED, is_fixed));
        }
    }

    /// Gives the places of kinds, and of their stacks, that were taken off only for now and have to be put on again.
    /// That is not noted any more then.
    pub fn take_to_wear_again(&mut self) -> Vec<(usize, usize)> {
        let mut again = Vec::new();
        for (kind, held) in self.held.iter_mut().enumerate() {
            for (place, stack) in held.stacks.iter_mut().enumerate() {
                if stack.marks.contains(Marks::WEAR_AGAIN) {
                    stack.marks.remove(Marks::WEAR_AGAIN);
                    if !stack.is_worn() {
                        again.push((kind, place));
                    }
                }
            }
        }
        again
    }

    /// Makes one stack of a kind a favorite, or all of them if none is named, or takes that away again.
    pub fn set_favorite(&mut self, object: FormId, stack: Option<usize>, key: Option<i8>, forms: &Forms) {
        let Some(held) = self.get_mut(object) else { return };
        let stacks = match stack {
            None => &mut held.stacks[..],
            Some(place) => match held.stacks.get_mut(place..=place) {
                Some(stack) => stack,
                None => return,
            },
        };
        for stack in stacks {
            stack.particulars.item.favorite_key = key;
        }
        stack::join(&mut held.stacks, forms);
    }

    /// Notes whose the things of the first stack of a kind are. Without an owner, they are of whoever has them.
    pub(crate) fn set_owner(&mut self, object: FormId, owner: Option<Link<Any>>, forms: &Forms) {
        if let Some(held) = self.get_mut(object) {
            let owner = owner.map(|owner| Owner { who: Who::Base(owner), is_no_crime: false });
            held.change_one(0, forms, |stack| stack.particulars.ownership.owner = owner);
        }
    }

    /// Poisons one thing of the first stack of a kind for so many hits, but for one at least.
    pub fn poison(&mut self, object: FormId, poison: Link<Ingestible>, hits: u32, forms: &Forms) {
        if let Some(held) = self.get_mut(object) {
            held.change_one(0, forms, |stack| stack.particulars.item.poison = Some((poison, hits.max(1))));
        }
    }

    /// Enchants one thing of the first stack of a kind, or takes the enchantment off. It has no charge.
    pub fn enchant(&mut self, object: FormId, enchantment: Option<Link<Enchantment>>, forms: &Forms) {
        if let Some(held) = self.get_mut(object) {
            let enchantment = enchantment.map(|enchantment| (enchantment, 0));
            held.change_one(0, forms, |stack| stack.particulars.item.enchantment = enchantment);
        }
    }

    /// The torch that somebody holds.
    fn torch_mut(&mut self, forms: &Forms) -> Option<&mut Held> {
        let is_held = |held: &&mut Held| forms.lights.get(held.object).is_some() && held.stacks[0].is_worn();
        self.held.iter_mut().find(is_held)
    }

    /// Notes for how many more seconds the torch burns that somebody holds.
    pub fn set_torch_time(&mut self, seconds: f32, forms: &Forms) {
        if let Some(torch) = self.torch_mut(forms) {
            torch.change_one(0, forms, |stack| stack.particulars.item.time_left = Some(seconds));
        }
    }

    /// Lets the torch that somebody holds burn for so many seconds more, or less if it is below 0. Gives how many are
    /// left, or nothing if there is no torch that burns down.
    pub fn change_torch_time(&mut self, seconds: f32, forms: &Forms) -> Option<f32> {
        let torch = self.torch_mut(forms)?;
        let burns_down = |stack: &Stack| stack.particulars.item.time_left.is_some();
        let place = torch.stacks.iter().position(burns_down)?;
        torch.change_one(place, forms, |stack| {
            let time_left = stack.particulars.item.time_left.get_or_insert(0.0);
            *time_left = positive(*time_left + seconds);
            *time_left
        })
    }
}

/// A number, or 0 if it is less or none.
fn positive(number: f32) -> f32 {
    if number >= 0.0 { number } else { 0.0 }
}

impl Held {
    /// The stack that [`Wearing`] means, if it may change.
    fn stack_to_wear(&mut self, wearing: Wearing<'_>, forms: &Forms) -> Option<&mut Stack> {
        let is_meant = |stack: &&mut Stack| wearing.like.is_none_or(|like| like.can_join(&stack.particulars, forms));
        let stack = self.stacks.iter_mut().find(is_meant)?;
        (wearing.is_forced || !stack.marks.contains(Marks::IS_FIXED)).then_some(stack)
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::{Forms, Link};

    use super::{
        Inventory, Marks, Particulars, Stack, Then, Wearing,
        made_up::{JUNK, POTION},
    };

    fn counts(inventory: &Inventory) -> Vec<u32> {
        inventory.held().iter().flat_map(|held| held.stacks().iter().map(|stack| stack.count)).collect()
    }

    #[test]
    fn only_one_is_poisoned() {
        let forms = Forms::default();
        let mut inventory = Inventory::default();
        inventory.add(JUNK, Stack::new(3, Particulars::default()), &forms);
        inventory.poison(JUNK, Link::new(POTION), 0, &forms);
        assert_eq!(counts(&inventory), [2, 1]);
        let single = &inventory.get(JUNK).unwrap().stacks()[1];
        assert_eq!(single.particulars.item.poison, Some((Link::new(POTION), 1)));
    }

    #[test]
    fn the_last_kind_takes_the_place_of_one_that_is_used_up() {
        let forms = Forms::default();
        let mut inventory = Inventory::default();
        let kinds = [1, 2, 3].map(f4_forms::FormId);
        for kind in kinds {
            inventory.add(kind, Stack::new(2, Particulars::default()), &forms);
        }
        assert_eq!(inventory.remove(kinds[0], 0, 5, Then::Join, &forms), 2);
        let left: Vec<_> = inventory.held().iter().map(super::Held::object).collect();
        assert_eq!(left, [kinds[2], kinds[1]]);
    }

    /// In the original, both halves of a stack share their particulars then. A test against the game shows that.
    #[test]
    fn halves_of_a_stack_are_changed_apart() {
        let forms = Forms::default();
        let mut inventory = Inventory::default();
        inventory.add(JUNK, Stack::new(3, Particulars::default()), &forms);
        let wearing = Wearing { like: None, slot: Marks::FIRST_SLOT, is_fixed: true, is_forced: false };
        inventory.put_on(JUNK, 1, wearing, &forms);
        inventory.set_favorite(JUNK, Some(0), Some(4), &forms);
        let keys = inventory.get(JUNK).unwrap().stacks().iter().map(|stack| stack.particulars.item.favorite_key);
        assert_eq!(keys.collect::<Vec<_>>(), [Some(4), None]);
        assert_eq!(counts(&inventory), [1, 2]);
    }
}
